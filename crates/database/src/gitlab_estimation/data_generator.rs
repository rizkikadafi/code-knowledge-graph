use crate::gitlab_estimation::schema::*;
use crate::schema::types::{ArrowBatchConverter, NodeFieldAccess, NodeTable, ToArrowBatch};
use arrow::record_batch::RecordBatch;
use arrow::{
    array::UInt32Array,
    datatypes::{DataType, Field, Schema},
};
use arrow_csv::WriterBuilder as CsvWriterBuilder;
use chrono::{DateTime, TimeZone, Utc};
use fake::Fake;
use fake::faker::chrono::en::*;
use fake::faker::company::en::*;
use fake::faker::internet::en::*;
use fake::faker::lorem::en::*;
use fake::faker::name::en::*;
use parquet::arrow::ArrowWriter;
// use std::collections::HashMap; // reserved for future mapping needs
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

// Parquet writer tuning constants
const PARQUET_IO_BUFFER_SIZE_BYTES: usize = 1024 * 1024 * 1024; // 1024 MiB
const PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES: usize = 128 * 1024 * 1024; // 128 MiB
const PARQUET_DICTIONARY_ENABLED: bool = true;
const PARQUET_COMPRESSION: parquet::basic::Compression = parquet::basic::Compression::SNAPPY;
// Arrow uses i32 offsets for string arrays, limiting to 2GB per batch
// Use 1.5GB to stay safely under the i32::MAX offset limit
const STREAMING_MAX_BATCH_BYTES: f64 = 1.5 * 1024.0 * 1024.0 * 1024.0; // cap per batch to ~1.5 GiB (Arrow i32 offset limit)

// Progress reporter printing at 10% increments with size and ETA estimates
struct ProgressPrinter {
    label: String,
    file_path: String,
    expected_total: usize,
    next_percent: u8,
    start: Instant,
    bytes_per_row_estimate: f64,
}

impl ProgressPrinter {
    fn new(
        label: impl Into<String>,
        file_path: &Path,
        expected_total: usize,
        bytes_per_row_estimate: f64,
    ) -> Self {
        Self {
            label: label.into(),
            file_path: file_path.display().to_string(),
            expected_total,
            next_percent: 10,
            start: Instant::now(),
            bytes_per_row_estimate,
        }
    }

    fn print_initial(&self) {
        let est_final = (self.expected_total as f64 * self.bytes_per_row_estimate) as u64;
        println!(
            "[{}] Writing to {} | rows: {} | est size: {}",
            self.label,
            self.file_path,
            GitLabDataGenerator::format_num(self.expected_total),
            GitLabDataGenerator::format_bytes(est_final),
        );
    }

    fn on_progress(&mut self, current_rows: usize) {
        if self.expected_total == 0 {
            return;
        }
        let percent = ((current_rows as f64 / self.expected_total as f64) * 100.0).floor() as u8;
        if percent < self.next_percent && percent < 100 {
            return;
        }
        let on_disk_bytes = match fs::metadata(&self.file_path) {
            Ok(m) => m.len(),
            Err(_) => 0,
        };
        let est_total_bytes = (self.expected_total as f64 * self.bytes_per_row_estimate) as u64;
        let est_written_bytes = (current_rows as f64 * self.bytes_per_row_estimate) as u64;
        let shown_written_bytes = if on_disk_bytes > 0 {
            on_disk_bytes
        } else {
            est_written_bytes.min(est_total_bytes)
        };
        let elapsed = self.start.elapsed();
        let rows_per_sec = if elapsed.as_secs_f64() > 0.0 {
            current_rows as f64 / elapsed.as_secs_f64()
        } else {
            0.0
        };
        let mbps = if elapsed.as_secs_f64() > 0.0 {
            (shown_written_bytes as f64 / (1024.0 * 1024.0)) / elapsed.as_secs_f64()
        } else {
            0.0
        };
        let eta = GitLabDataGenerator::format_eta(elapsed, current_rows, self.expected_total);

        println!(
            "[{}] {:>3}% {} / {} | {} of ~{} | {:.0} rows/s, {:.1} MB/s | ETA {}",
            self.label,
            percent,
            GitLabDataGenerator::format_num(current_rows),
            GitLabDataGenerator::format_num(self.expected_total),
            GitLabDataGenerator::format_bytes(shown_written_bytes),
            GitLabDataGenerator::format_bytes(est_total_bytes),
            rows_per_sec,
            mbps,
            eta,
        );

        while self.next_percent <= 100 && percent >= self.next_percent {
            self.next_percent = self.next_percent.saturating_add(10);
        }
    }

    fn finish(&mut self, current_rows: usize) {
        self.next_percent = 100;
        self.on_progress(current_rows);
    }
}

pub struct GitLabDataGenerator {
    pub users: Vec<GitLabUser>,
    pub groups: Vec<GitLabGroup>,
    pub projects: Vec<GitLabProject>,
    pub issues: Vec<GitLabIssue>,
    pub merge_requests: Vec<GitLabMergeRequest>,
    pub epics: Vec<GitLabEpic>,
    pub milestones: Vec<GitLabMilestone>,
    config: DatasetConfig,
}

impl GitLabDataGenerator {
    /// Human-friendly bytes formatter (e.g., 12.3 MB)
    fn format_bytes(bytes: u64) -> String {
        const UNITS: [&str; 7] = ["B", "KB", "MB", "GB", "TB", "PB", "EB"];
        if bytes == 0 {
            return "0 B".to_string();
        }
        let mut size = bytes as f64;
        let mut unit = 0usize;
        while size >= 1024.0 && unit < UNITS.len() - 1 {
            size /= 1024.0;
            unit += 1;
        }
        if size >= 100.0 {
            format!("{:.0} {}", size, UNITS[unit])
        } else {
            format!("{:.1} {}", size, UNITS[unit])
        }
    }

    /// Format integer with thousands separators
    fn format_num(n: usize) -> String {
        let s = n.to_string();
        let mut out = String::with_capacity(s.len() + s.len() / 3);
        let mut count = 0;
        for ch in s.chars().rev() {
            if count == 3 {
                out.push(',');
                count = 0;
            }
            out.push(ch);
            count += 1;
        }
        out.chars().rev().collect()
    }

    fn format_eta(elapsed: Duration, done: usize, total: usize) -> String {
        if done == 0 || total == 0 {
            return "--:--".to_string();
        }
        let elapsed_s = elapsed.as_secs_f64();
        let rate = (done as f64) / elapsed_s;
        if rate <= 0.0 {
            return "--:--".to_string();
        }
        let remaining = (total as f64 - done as f64) / rate;
        let mins = (remaining / 60.0).floor() as u64;
        let secs = (remaining % 60.0).round() as u64;
        format!("{:02}:{:02}", mins, secs)
    }

    fn estimate_bytes_per_row(config: &DatasetConfig, table: &NodeTable) -> f64 {
        // Heuristic per-column based on names and types; aims to estimate compressed size
        // reasonably instead of a large constant.
        let mut base: f64 = 0.0;
        for col in table.columns {
            match col.data_type {
                crate::schema::types::KuzuDataType::UInt32 => base += 4.0,
                crate::schema::types::KuzuDataType::UInt8 => base += 1.0,
                crate::schema::types::KuzuDataType::Int32 => base += 4.0,
                crate::schema::types::KuzuDataType::Int64 => base += 8.0,
                crate::schema::types::KuzuDataType::String => {
                    let n = col.name;
                    let avg = if n == "description" {
                        if config.long_description_ratio > 0.0
                            && config.long_description_size_bytes > 0
                        {
                            let long = config.long_description_ratio
                                * (config.long_description_size_bytes as f64);
                            // assume most rows short, some long
                            64.0 + long
                        } else {
                            64.0
                        }
                    } else if n == "labels" {
                        64.0
                    } else if n == "title" {
                        40.0
                    } else if n == "email" {
                        28.0
                    } else if n == "username" {
                        20.0
                    } else if n == "name" {
                        24.0
                    } else if n == "path" {
                        24.0
                    } else if n.ends_with("_at") || n.contains("date") {
                        24.0
                    } else if n.contains("branch") {
                        16.0
                    } else {
                        24.0
                    };
                    base += avg;
                }
                _ => {
                    // default small overhead
                    base += 8.0;
                }
            }
        }
        // add modest container/encoding overhead
        base * 1.25
    }

    /// Generate and export a dataset directly to Parquet without retaining all data in memory
    /// Uses chunked generation and streaming Parquet writers to keep memory bounded
    pub fn export_dataset_streaming(
        config: &DatasetConfig,
        output_dir: &str,
    ) -> anyhow::Result<()> {
        use parquet::{arrow::ArrowWriter, file::properties::WriterProperties};
        use std::fs::File;

        fs::create_dir_all(output_dir)?;
        let batch_rows = streaming_batch_rows(config);

        // Node writers
        struct NodeStreamWriter {
            writer: ArrowWriter<std::io::BufWriter<File>>,
            table: &'static NodeTable,
            file_path: String,
            total_rows: usize,
            progress: ProgressPrinter,
        }
        impl NodeStreamWriter {
            fn new(
                path: &Path,
                table: &'static NodeTable,
                row_group_size: usize,
                expected_total_rows: usize,
                bytes_per_row_estimate: f64,
            ) -> anyhow::Result<Self> {
                let file = File::create(path)?;
                // Use small row groups to avoid Arrow i32 offset overflow with large strings
                let props = WriterProperties::builder()
                    .set_max_row_group_size(row_group_size) // Small row groups for large string safety
                    .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
                    .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
                    .set_compression(PARQUET_COMPRESSION)
                    .build();
                let buf = std::io::BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
                let writer = ArrowWriter::try_new(buf, table.to_arrow_schema(), Some(props))?;
                let progress = ProgressPrinter::new(
                    table.name,
                    path,
                    expected_total_rows,
                    bytes_per_row_estimate,
                );
                progress.print_initial();
                Ok(Self {
                    writer,
                    table,
                    file_path: path.display().to_string(),
                    total_rows: 0,
                    progress,
                })
            }
            fn write_chunk<T: NodeFieldAccess, F: Fn(&T) -> u32 + Clone>(
                &mut self,
                chunk: &[T],
                id_cb: F,
            ) -> anyhow::Result<()> {
                if chunk.is_empty() {
                    return Ok(());
                }
                let batch = ArrowBatchConverter::to_record_batch(chunk, self.table, id_cb)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                self.writer.write(&batch)?;
                self.total_rows += chunk.len();
                // Calibrate estimate after first write by flushing and measuring
                if self.total_rows <= chunk.len() {
                    let _ = self.writer.flush();
                    if let Ok(meta) = fs::metadata(&self.file_path) {
                        if meta.len() > 0 && self.total_rows > 0 {
                            self.progress.bytes_per_row_estimate =
                                (meta.len() as f64) / (self.total_rows as f64);
                        }
                    }
                }
                self.progress.on_progress(self.total_rows);
                Ok(())
            }
            fn close(self) -> anyhow::Result<()> {
                self.writer.close()?;
                let mut progress = self.progress;
                progress.finish(self.total_rows);
                let size = fs::metadata(&self.file_path).map(|m| m.len()).unwrap_or(0);
                println!(
                    "[{}] Done. Wrote {} rows | file size {} | {}",
                    self.table.name,
                    GitLabDataGenerator::format_num(self.total_rows),
                    GitLabDataGenerator::format_bytes(size),
                    self.file_path
                );
                Ok(())
            }
        }

        // Precompute expected totals
        let expected_users = config.num_users;
        let expected_groups = config.num_groups;
        let expected_projects = config.num_projects;
        let expected_issues = config.num_projects * config.num_issues_per_project;
        let expected_mrs = config.num_projects * config.num_mrs_per_project;
        let expected_epics = config.num_groups * config.num_epics_per_group;
        let expected_milestones = config.num_projects * config.num_milestones_per_project;

        // Relationship writers are opened in a second pass to minimize memory

        // Helpers for deterministic mapping
        let pick_group_for_project = |project_id: u32, groups: usize| -> u32 {
            if groups == 0 {
                return 0;
            }
            ((project_id as usize) % groups + 1) as u32
        };

        // 1) Users (open writer only for this phase)
        let mut user_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_USER_TABLE.parquet_filename),
            &GITLAB_USER_TABLE,
            batch_rows,
            expected_users,
            Self::estimate_bytes_per_row(config, &GITLAB_USER_TABLE),
        )?;
        let mut buf_users: Vec<GitLabUser> = Vec::with_capacity(batch_rows);
        for i in 1..=config.num_users {
            let first_name: String = FirstName().fake();
            let last_name: String = LastName().fake();
            let username = format!("{}.{}", first_name.to_lowercase(), last_name.to_lowercase());
            buf_users.push(GitLabUser {
                id: i as u32,
                username: username.clone(),
                name: format!("{} {}", first_name, last_name),
                email: format!("{}@{}", username, DomainSuffix().fake::<String>()),
                created_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                is_admin: (0..100).fake::<u8>() < 5,
                is_bot: (0..100).fake::<u8>() < 10,
            });
            if buf_users.len() >= batch_rows {
                user_writer.write_chunk(&buf_users, |u| u.id)?;
                buf_users.clear();
            }
            // No relationship writes here (second pass handles relationships)
        }
        user_writer.write_chunk(&buf_users, |u| u.id)?;
        buf_users.clear();
        println!("[GitLabUser] Finalizing file...");
        user_writer.close()?;

        // 2) Groups
        let mut group_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_GROUP_TABLE.parquet_filename),
            &GITLAB_GROUP_TABLE,
            batch_rows,
            expected_groups,
            Self::estimate_bytes_per_row(config, &GITLAB_GROUP_TABLE),
        )?;
        let mut buf_groups: Vec<GitLabGroup> = Vec::with_capacity(batch_rows);
        for i in 1..=config.num_groups {
            let company_name: String = CompanyName().fake();
            let path = company_name
                .to_lowercase()
                .replace(" ", "-")
                .replace(".", "");
            buf_groups.push(GitLabGroup {
                id: i as u32,
                name: company_name.clone(),
                path,
                description: maybe_long_text(config, CatchPhrase().fake()),
                visibility: ["public", "internal", "private"][(0..3).fake::<usize>()].to_string(),
                created_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                updated_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                projects_count: 0,
                members_count: 0,
            });
            if buf_groups.len() >= batch_rows {
                group_writer.write_chunk(&buf_groups, |g| g.id)?;
                buf_groups.clear();
            }
        }
        group_writer.write_chunk(&buf_groups, |g| g.id)?;
        buf_groups.clear();
        println!("[GitLabGroup] Finalizing file...");
        group_writer.close()?;

        // 3) Projects (and related ownership/containment/membership rels)
        let mut project_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_PROJECT_TABLE.parquet_filename),
            &GITLAB_PROJECT_TABLE,
            batch_rows,
            expected_projects,
            Self::estimate_bytes_per_row(config, &GITLAB_PROJECT_TABLE),
        )?;
        let mut buf_projects: Vec<GitLabProject> = Vec::with_capacity(batch_rows);
        for i in 1..=config.num_projects {
            let project_name = format!(
                "{}-{}",
                Words(1..3).fake::<Vec<String>>().join("-"),
                ["api", "frontend", "backend", "service", "lib", "tool"][(0..6).fake::<usize>()]
            );
            buf_projects.push(GitLabProject {
                id: i as u32,
                name: project_name,
                description: maybe_long_text(config, Sentence(5..15).fake()),
                visibility: ["public", "internal", "private"][(0..3).fake::<usize>()].to_string(),
                created_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                updated_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                stars_count: (0..1000).fake(),
                forks_count: (0..100).fake(),
                issues_count: 0,
                merge_requests_count: 0,
            });
            if buf_projects.len() >= batch_rows {
                project_writer.write_chunk(&buf_projects, |p| p.id)?;
                buf_projects.clear();
            }

            // No relationship writes here (second pass handles relationships)
        }
        project_writer.write_chunk(&buf_projects, |p| p.id)?;
        buf_projects.clear();
        println!("[GitLabProject] Finalizing file...");
        project_writer.close()?;

        // Precompute id range helpers
        let milestone_start_for_project = |p: usize| -> u32 {
            (p.saturating_sub(1) * config.num_milestones_per_project + 1) as u32
        };
        let epic_start_for_group =
            |g: usize| -> u32 { (g.saturating_sub(1) * config.num_epics_per_group + 1) as u32 };
        let issue_start_for_project =
            |p: usize| -> u32 { (p.saturating_sub(1) * config.num_issues_per_project + 1) as u32 };
        let mr_start_for_project =
            |p: usize| -> u32 { (p.saturating_sub(1) * config.num_mrs_per_project + 1) as u32 };

        // 4) Milestones and BELONGS_TO_PROJECT
        let mut milestone_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_MILESTONE_TABLE.parquet_filename),
            &GITLAB_MILESTONE_TABLE,
            batch_rows,
            expected_milestones,
            Self::estimate_bytes_per_row(config, &GITLAB_MILESTONE_TABLE),
        )?;
        let mut buf_milestones: Vec<GitLabMilestone> = Vec::with_capacity(batch_rows);
        for p in 1..=config.num_projects {
            let mut next_id = milestone_start_for_project(p);
            for i in 1..=config.num_milestones_per_project {
                buf_milestones.push(GitLabMilestone {
                    id: next_id,
                    project_id: p as u32,
                    title: format!("v{}.{}.0", (1..5).fake::<u32>(), i),
                    description: maybe_long_text(config, Sentence(3..10).fake()),
                    state: ["active", "closed"][(0..2).fake::<usize>()].to_string(),
                    created_at: DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    updated_at: DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 6, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    due_date: None,
                    start_date: None,
                });
                // No relationship writes here
                if buf_milestones.len() >= batch_rows {
                    milestone_writer.write_chunk(&buf_milestones, |m| m.id)?;
                    buf_milestones.clear();
                }
                next_id += 1;
            }
        }
        milestone_writer.write_chunk(&buf_milestones, |m| m.id)?;
        buf_milestones.clear();
        println!("[GitLabMilestone] Finalizing file...");
        milestone_writer.close()?;

        // 5) Epics and BELONGS_TO_GROUP + AUTHORED_BY
        let mut epic_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_EPIC_TABLE.parquet_filename),
            &GITLAB_EPIC_TABLE,
            batch_rows,
            expected_epics,
            Self::estimate_bytes_per_row(config, &GITLAB_EPIC_TABLE),
        )?;
        let mut buf_epics: Vec<GitLabEpic> = Vec::with_capacity(batch_rows);
        for g in 1..=config.num_groups {
            let mut next_id = epic_start_for_group(g);
            for i in 1..=config.num_epics_per_group {
                let created_at = DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>();
                let author_id = ((next_id as usize) % config.num_users + 1) as u32;
                buf_epics.push(GitLabEpic {
                    id: next_id,
                    iid: i as u32,
                    group_id: g as u32,
                    author_id,
                    title: format!("Epic: {}", Sentence(3..8).fake::<String>()),
                    description: maybe_long_text(config, Paragraph(2..5).fake()),
                    state: ["opened", "closed"][(0..2).fake::<usize>()].to_string(),
                    created_at: created_at.to_string(),
                    updated_at: DateTimeBetween(
                        created_at,
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    closed_at: None,
                    start_date: None,
                    due_date: None,
                    labels: generate_labels(),
                });
                // No relationship writes here
                if buf_epics.len() >= batch_rows {
                    epic_writer.write_chunk(&buf_epics, |e| e.id)?;
                    buf_epics.clear();
                }
                next_id += 1;
            }
        }
        epic_writer.write_chunk(&buf_epics, |e| e.id)?;
        buf_epics.clear();
        println!("[GitLabEpic] Finalizing file...");
        epic_writer.close()?;

        // 6) Issues (+ rels)
        let mut issue_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_ISSUE_TABLE.parquet_filename),
            &GITLAB_ISSUE_TABLE,
            batch_rows,
            expected_issues,
            Self::estimate_bytes_per_row(config, &GITLAB_ISSUE_TABLE),
        )?;
        let mut buf_issues: Vec<GitLabIssue> = Vec::with_capacity(batch_rows);
        for p in 1..=config.num_projects {
            // issues
            let mut next_issue_id = issue_start_for_project(p);
            for i in 1..=config.num_issues_per_project {
                let created_at = DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>();
                let author_id = ((p + i) % config.num_users + 1) as u32;
                let assignee_id = if (0..3).fake::<u8>() == 1 {
                    Some(((p + i * 7) % config.num_users + 1) as u32)
                } else {
                    None
                };
                let milestone_base = milestone_start_for_project(p);
                let milestone_id =
                    if config.num_milestones_per_project > 0 && (0..4).fake::<u8>() == 1 {
                        Some(milestone_base + ((i - 1) % config.num_milestones_per_project) as u32)
                    } else {
                        None
                    };
                let group_id_for_project = pick_group_for_project(p as u32, config.num_groups);
                let epic_id = if config.num_epics_per_group > 0 && (0..5).fake::<u8>() == 1 {
                    let base = epic_start_for_group(group_id_for_project as usize);
                    Some(base + ((i - 1) % config.num_epics_per_group) as u32)
                } else {
                    None
                };
                buf_issues.push(GitLabIssue {
                    id: next_issue_id,
                    iid: i as u32,
                    project_id: p as u32,
                    author_id,
                    assignee_id,
                    title: generate_issue_title(),
                    description: maybe_long_text(config, Paragraph(1..4).fake()),
                    state: ["opened", "closed"][(0..2).fake::<usize>()].to_string(),
                    created_at: created_at.to_string(),
                    updated_at: DateTimeBetween(
                        created_at,
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    closed_at: None,
                    labels: generate_labels(),
                    weight: None,
                    milestone_id,
                    epic_id,
                });
                // No relationship writes here
                if buf_issues.len() >= batch_rows {
                    issue_writer.write_chunk(&buf_issues, |i| i.id)?;
                    buf_issues.clear();
                }
                next_issue_id += 1;
            }
        }
        issue_writer.write_chunk(&buf_issues, |i| i.id)?;
        buf_issues.clear();
        println!("[GitLabIssue] Finalizing file...");
        issue_writer.close()?;

        // 7) Merge Requests (+ rels)
        let mut mr_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_MERGE_REQUEST_TABLE.parquet_filename),
            &GITLAB_MERGE_REQUEST_TABLE,
            batch_rows,
            expected_mrs,
            Self::estimate_bytes_per_row(config, &GITLAB_MERGE_REQUEST_TABLE),
        )?;
        let mut buf_mrs: Vec<GitLabMergeRequest> = Vec::with_capacity(batch_rows);
        for p in 1..=config.num_projects {
            let mut next_mr_id = mr_start_for_project(p);
            for i in 1..=config.num_mrs_per_project {
                let created_at = DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>();
                let author_id = ((p + i * 3) % config.num_users + 1) as u32;
                let assignee_id = if (0..2).fake::<u8>() == 1 {
                    Some(((p + i * 11) % config.num_users + 1) as u32)
                } else {
                    None
                };
                let state = ["opened", "closed", "merged"][(0..3).fake::<usize>()].to_string();
                buf_mrs.push(GitLabMergeRequest {
                    id: next_mr_id,
                    iid: i as u32,
                    project_id: p as u32,
                    author_id,
                    assignee_id,
                    title: generate_mr_title(),
                    description: maybe_long_text(config, Paragraph(1..3).fake()),
                    state: state.clone(),
                    created_at: created_at.to_string(),
                    updated_at: DateTimeBetween(
                        created_at,
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    merged_at: if state == "merged" {
                        Some(
                            DateTimeBetween(
                                created_at,
                                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                            )
                            .fake::<DateTime<Utc>>()
                            .to_string(),
                        )
                    } else {
                        None
                    },
                    closed_at: if state == "closed" {
                        Some(
                            DateTimeBetween(
                                created_at,
                                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                            )
                            .fake::<DateTime<Utc>>()
                            .to_string(),
                        )
                    } else {
                        None
                    },
                    source_branch: generate_branch_name(),
                    target_branch: ["main", "master", "develop"][(0..3).fake::<usize>()]
                        .to_string(),
                    labels: generate_labels(),
                    draft: (0..10).fake::<u8>() < 2,
                    changes_count: (1..50).fake(),
                    additions: (1..1000).fake(),
                    deletions: (0..500).fake(),
                    commits_count: (1..20).fake(),
                });
                if buf_mrs.len() >= batch_rows {
                    mr_writer.write_chunk(&buf_mrs, |m| m.id)?;
                    buf_mrs.clear();
                }
                next_mr_id += 1;
            }
        }
        mr_writer.write_chunk(&buf_mrs, |m| m.id)?;
        buf_mrs.clear();
        println!("[GitLabMergeRequest] Finalizing file...");
        mr_writer.close()?;

        // Second pass: generate relationships by from/to pair with single writer at a time
        Self::generate_relationships_second_pass(config, output_dir)?;
        println!("Streaming export complete to {}", output_dir);
        Ok(())
    }

    fn generate_relationships_second_pass(
        config: &DatasetConfig,
        output_dir: &str,
    ) -> anyhow::Result<()> {
        use crate::gitlab_estimation::schema::GITLAB_RELATIONSHIP_TABLES;
        // helper closures matching earlier deterministic mapping
        let pick_user_for_project = |project_id: u32| -> u32 {
            if config.num_users == 0 {
                return 0;
            }
            ((project_id as usize) % config.num_users + 1) as u32
        };
        let pick_group_for_project = |project_id: u32| -> u32 {
            if config.num_groups == 0 {
                return 0;
            }
            ((project_id as usize) % config.num_groups + 1) as u32
        };
        let milestone_start_for_project = |p: usize| -> u32 {
            (p.saturating_sub(1) * config.num_milestones_per_project + 1) as u32
        };
        let epic_start_for_group =
            |g: usize| -> u32 { (g.saturating_sub(1) * config.num_epics_per_group + 1) as u32 };
        let issue_start_for_project =
            |p: usize| -> u32 { (p.saturating_sub(1) * config.num_issues_per_project + 1) as u32 };
        let mr_start_for_project =
            |p: usize| -> u32 { (p.saturating_sub(1) * config.num_mrs_per_project + 1) as u32 };

        let rel_batch = streaming_batch_rows(config);

        for &rel_table in GITLAB_RELATIONSHIP_TABLES {
            for (from, to, _rel_kind) in rel_table.from_to_pairs {
                let filename = from.relationship_filename(to);
                let path = Path::new(output_dir).join(&filename);
                let writer = {
                    // reuse RelStreamWriter with row_group_size ~ rel_batch
                    // Defined above; recreate here minimally
                    use parquet::{arrow::ArrowWriter, file::properties::WriterProperties};
                    use std::fs::File;
                    let file = File::create(&path)?;
                    let schema = std::sync::Arc::new(Schema::new(vec![
                        Field::new("FROM", DataType::UInt32, false),
                        Field::new("TO", DataType::UInt32, false),
                    ]));
                    // Use smaller row groups for safety
                    let props = WriterProperties::builder()
                        .set_max_row_group_size(500_000)
                        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
                        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
                        .set_compression(PARQUET_COMPRESSION)
                        .build();
                    let buf = std::io::BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
                    let aw = ArrowWriter::try_new(buf, schema.clone(), Some(props))?;
                    (schema, aw)
                };
                let (schema, mut aw) = writer;
                let mut from_buf: Vec<u32> = Vec::with_capacity(rel_batch);
                let mut to_buf: Vec<u32> = Vec::with_capacity(rel_batch);
                let mut written_rows: usize = 0;
                let mut progress = {
                    let expected_total = {
                        // Estimate total relationships per file based on the generation rules
                        match (from.name, to.name, rel_table.name) {
                            ("GitLabUser", "GitLabGroup", "MEMBER_OF_GROUP") => {
                                let mut base =
                                    config.num_users * usize::from(config.num_groups > 0);
                                if config.num_groups > 1 {
                                    base += config.num_users / 4;
                                }
                                base
                            }
                            ("GitLabUser", "GitLabProject", "OWNS_PROJECT") => {
                                config.num_projects * usize::from(config.num_users > 0)
                            }
                            ("GitLabUser", "GitLabProject", "MEMBER_OF_PROJECT") => {
                                if config.num_users == 0 {
                                    0
                                } else {
                                    config.num_projects * 2
                                }
                            }
                            ("GitLabGroup", "GitLabProject", "CONTAINS_PROJECT") => {
                                config.num_projects * usize::from(config.num_groups > 0)
                            }
                            ("GitLabIssue", "GitLabProject", "BELONGS_TO_PROJECT") => {
                                config.num_projects * config.num_issues_per_project
                            }
                            ("GitLabMergeRequest", "GitLabProject", "BELONGS_TO_PROJECT") => {
                                config.num_projects * config.num_mrs_per_project
                            }
                            ("GitLabMilestone", "GitLabProject", "BELONGS_TO_PROJECT") => {
                                config.num_projects * config.num_milestones_per_project
                            }
                            ("GitLabIssue", "GitLabUser", "AUTHORED_BY") => {
                                config.num_projects * config.num_issues_per_project
                            }
                            ("GitLabIssue", "GitLabUser", "ASSIGNED_TO") => {
                                if config.num_users == 0 {
                                    0
                                } else {
                                    config.num_projects * ((config.num_issues_per_project + 2) / 3)
                                }
                            }
                            ("GitLabMergeRequest", "GitLabUser", "AUTHORED_BY") => {
                                config.num_projects * config.num_mrs_per_project
                            }
                            ("GitLabMergeRequest", "GitLabUser", "ASSIGNED_TO") => {
                                if config.num_users == 0 {
                                    0
                                } else {
                                    config.num_projects * ((config.num_mrs_per_project + 1) / 2)
                                }
                            }
                            ("GitLabEpic", "GitLabUser", "AUTHORED_BY") => {
                                config.num_groups * config.num_epics_per_group
                            }
                            ("GitLabIssue", "GitLabMilestone", "IN_MILESTONE") => {
                                if config.num_milestones_per_project == 0 {
                                    0
                                } else {
                                    config.num_projects * ((config.num_issues_per_project + 3) / 4)
                                }
                            }
                            ("GitLabIssue", "GitLabEpic", "IN_EPIC") => {
                                if config.num_groups == 0 || config.num_epics_per_group == 0 {
                                    0
                                } else {
                                    config.num_projects * ((config.num_issues_per_project + 4) / 5)
                                }
                            }
                            ("GitLabMergeRequest", "GitLabIssue", "CLOSES_ISSUE") => {
                                config.num_projects
                                    * std::cmp::min(
                                        config.num_mrs_per_project,
                                        config.num_issues_per_project,
                                    )
                            }
                            ("GitLabIssue", "GitLabIssue", "RELATED_TO_ISSUE") => {
                                config.num_projects * config.num_issues_per_project
                            }
                            (
                                "GitLabMergeRequest",
                                "GitLabMergeRequest",
                                "RELATED_TO_MERGE_REQUEST",
                            ) => config.num_projects * config.num_mrs_per_project,
                            ("GitLabEpic", "GitLabGroup", "BELONGS_TO_GROUP") => {
                                config.num_groups * config.num_epics_per_group
                            }
                            _ => 0,
                        }
                    };
                    let pp = ProgressPrinter::new(
                        format!("{} ({} -> {})", rel_table.name, from.name, to.name),
                        &path,
                        expected_total,
                        128.0, // relationships are two u32 columns; estimate ~128 bytes/row with overhead
                    );
                    pp.print_initial();
                    pp
                };
                let flush = |aw: &mut ArrowWriter<std::io::BufWriter<std::fs::File>>,
                             schema: &std::sync::Arc<Schema>,
                             from_buf: &mut Vec<u32>,
                             to_buf: &mut Vec<u32>|
                 -> anyhow::Result<()> {
                    if from_buf.is_empty() {
                        return Ok(());
                    }
                    let fa = UInt32Array::from(std::mem::take(from_buf));
                    let ta = UInt32Array::from(std::mem::take(to_buf));
                    let batch = RecordBatch::try_new(
                        schema.clone(),
                        vec![
                            std::sync::Arc::new(fa) as std::sync::Arc<dyn arrow::array::Array>,
                            std::sync::Arc::new(ta) as std::sync::Arc<dyn arrow::array::Array>,
                        ],
                    )?;
                    aw.write(&batch)?;
                    Ok(())
                };
                let flush_and_report = |aw: &mut ArrowWriter<std::io::BufWriter<std::fs::File>>,
                                        schema: &std::sync::Arc<Schema>,
                                        from_buf: &mut Vec<u32>,
                                        to_buf: &mut Vec<u32>,
                                        progress: &mut ProgressPrinter,
                                        written_rows: &mut usize|
                 -> anyhow::Result<()> {
                    if from_buf.is_empty() {
                        return Ok(());
                    }
                    let to_write = from_buf.len();
                    flush(aw, schema, from_buf, to_buf)?;
                    *written_rows += to_write;
                    progress.on_progress(*written_rows);
                    Ok(())
                };

                match (from.name, to.name) {
                    ("GitLabUser", "GitLabGroup") if rel_table.name == "MEMBER_OF_GROUP" => {
                        for u in 1..=config.num_users {
                            if config.num_groups > 0 {
                                let g1 = ((u - 1) % config.num_groups + 1) as u32;
                                from_buf.push(u as u32);
                                to_buf.push(g1);
                                if from_buf.len() >= rel_batch {
                                    flush_and_report(
                                        &mut aw,
                                        &schema,
                                        &mut from_buf,
                                        &mut to_buf,
                                        &mut progress,
                                        &mut written_rows,
                                    )?;
                                }
                                if config.num_groups > 1 && (u % 4 == 0) {
                                    let g2 = ((u + 12) % config.num_groups + 1) as u32;
                                    from_buf.push(u as u32);
                                    to_buf.push(g2);
                                    if from_buf.len() >= rel_batch {
                                        flush_and_report(
                                            &mut aw,
                                            &schema,
                                            &mut from_buf,
                                            &mut to_buf,
                                            &mut progress,
                                            &mut written_rows,
                                        )?;
                                    }
                                }
                            }
                        }
                    }
                    ("GitLabUser", "GitLabProject")
                        if rel_table.name == "OWNS_PROJECT"
                            || rel_table.name == "MEMBER_OF_PROJECT" =>
                    {
                        for p in 1..=config.num_projects {
                            if rel_table.name == "OWNS_PROJECT" {
                                let uid = pick_user_for_project(p as u32);
                                if uid != 0 {
                                    from_buf.push(uid);
                                    to_buf.push(p as u32);
                                }
                            } else if config.num_users > 0 {
                                let u1 = ((p) % config.num_users + 1) as u32;
                                let u2 = (((p).wrapping_mul(7) + 3) % config.num_users + 1) as u32;
                                from_buf.push(u1);
                                to_buf.push(p as u32);
                                from_buf.push(u2);
                                to_buf.push(p as u32);
                            }
                            if from_buf.len() >= rel_batch {
                                flush_and_report(
                                    &mut aw,
                                    &schema,
                                    &mut from_buf,
                                    &mut to_buf,
                                    &mut progress,
                                    &mut written_rows,
                                )?;
                            }
                        }
                    }
                    ("GitLabGroup", "GitLabProject") if rel_table.name == "CONTAINS_PROJECT" => {
                        for p in 1..=config.num_projects {
                            let gid = pick_group_for_project(p as u32);
                            if gid != 0 {
                                from_buf.push(gid);
                                to_buf.push(p as u32);
                            }
                            if from_buf.len() >= rel_batch {
                                flush_and_report(
                                    &mut aw,
                                    &schema,
                                    &mut from_buf,
                                    &mut to_buf,
                                    &mut progress,
                                    &mut written_rows,
                                )?;
                            }
                        }
                    }
                    ("GitLabIssue", "GitLabProject") if rel_table.name == "BELONGS_TO_PROJECT" => {
                        for p in 1..=config.num_projects {
                            let start = issue_start_for_project(p);
                            for i in 0..config.num_issues_per_project as u32 {
                                from_buf.push(start + i);
                                to_buf.push(p as u32);
                                if from_buf.len() >= rel_batch {
                                    flush_and_report(
                                        &mut aw,
                                        &schema,
                                        &mut from_buf,
                                        &mut to_buf,
                                        &mut progress,
                                        &mut written_rows,
                                    )?;
                                }
                            }
                        }
                    }
                    ("GitLabMergeRequest", "GitLabProject")
                        if rel_table.name == "BELONGS_TO_PROJECT" =>
                    {
                        for p in 1..=config.num_projects {
                            let start = mr_start_for_project(p);
                            for i in 0..config.num_mrs_per_project as u32 {
                                from_buf.push(start + i);
                                to_buf.push(p as u32);
                                if from_buf.len() >= rel_batch {
                                    flush_and_report(
                                        &mut aw,
                                        &schema,
                                        &mut from_buf,
                                        &mut to_buf,
                                        &mut progress,
                                        &mut written_rows,
                                    )?;
                                }
                            }
                        }
                    }
                    ("GitLabMilestone", "GitLabProject")
                        if rel_table.name == "BELONGS_TO_PROJECT" =>
                    {
                        for p in 1..=config.num_projects {
                            let start = milestone_start_for_project(p);
                            for i in 0..config.num_milestones_per_project as u32 {
                                from_buf.push(start + i);
                                to_buf.push(p as u32);
                                if from_buf.len() >= rel_batch {
                                    flush_and_report(
                                        &mut aw,
                                        &schema,
                                        &mut from_buf,
                                        &mut to_buf,
                                        &mut progress,
                                        &mut written_rows,
                                    )?;
                                }
                            }
                        }
                    }
                    ("GitLabIssue", "GitLabUser")
                        if rel_table.name == "AUTHORED_BY" || rel_table.name == "ASSIGNED_TO" =>
                    {
                        for p in 1..=config.num_projects {
                            let start = issue_start_for_project(p);
                            for i in 0..config.num_issues_per_project as u32 {
                                let issue_id = start + i;
                                if rel_table.name == "AUTHORED_BY" {
                                    let author_id =
                                        ((issue_id as usize) % config.num_users + 1) as u32;
                                    from_buf.push(issue_id);
                                    to_buf.push(author_id);
                                } else if config.num_users > 0 && (i % 3 == 0) {
                                    let uid = (((issue_id as usize).wrapping_mul(11))
                                        % config.num_users
                                        + 1) as u32;
                                    from_buf.push(issue_id);
                                    to_buf.push(uid);
                                }
                                if from_buf.len() >= rel_batch {
                                    flush_and_report(
                                        &mut aw,
                                        &schema,
                                        &mut from_buf,
                                        &mut to_buf,
                                        &mut progress,
                                        &mut written_rows,
                                    )?;
                                }
                            }
                        }
                    }
                    ("GitLabMergeRequest", "GitLabUser")
                        if rel_table.name == "AUTHORED_BY" || rel_table.name == "ASSIGNED_TO" =>
                    {
                        for p in 1..=config.num_projects {
                            let start = mr_start_for_project(p);
                            for i in 0..config.num_mrs_per_project as u32 {
                                let mr_id = start + i;
                                if rel_table.name == "AUTHORED_BY" {
                                    let author_id =
                                        ((mr_id as usize * 3) % config.num_users + 1) as u32;
                                    from_buf.push(mr_id);
                                    to_buf.push(author_id);
                                } else if config.num_users > 0 && (i % 2 == 0) {
                                    let uid = (((mr_id as usize).wrapping_mul(7))
                                        % config.num_users
                                        + 1) as u32;
                                    from_buf.push(mr_id);
                                    to_buf.push(uid);
                                }
                                if from_buf.len() >= rel_batch {
                                    flush_and_report(
                                        &mut aw,
                                        &schema,
                                        &mut from_buf,
                                        &mut to_buf,
                                        &mut progress,
                                        &mut written_rows,
                                    )?;
                                }
                            }
                        }
                    }
                    ("GitLabEpic", "GitLabUser") if rel_table.name == "AUTHORED_BY" => {
                        for g in 1..=config.num_groups {
                            let start = epic_start_for_group(g);
                            for i in 0..config.num_epics_per_group as u32 {
                                let epic_id = start + i;
                                let author_id = ((epic_id as usize) % config.num_users + 1) as u32;
                                from_buf.push(epic_id);
                                to_buf.push(author_id);
                                if from_buf.len() >= rel_batch {
                                    flush_and_report(
                                        &mut aw,
                                        &schema,
                                        &mut from_buf,
                                        &mut to_buf,
                                        &mut progress,
                                        &mut written_rows,
                                    )?;
                                }
                            }
                        }
                    }
                    ("GitLabIssue", "GitLabMilestone") if rel_table.name == "IN_MILESTONE" => {
                        for p in 1..=config.num_projects {
                            let start_issue = issue_start_for_project(p);
                            let start_ms = milestone_start_for_project(p);
                            if config.num_milestones_per_project > 0 {
                                for i in 0..config.num_issues_per_project as u32 {
                                    if i % 4 == 0 {
                                        let mid = start_ms
                                            + (i % config.num_milestones_per_project as u32);
                                        from_buf.push(start_issue + i);
                                        to_buf.push(mid);
                                        if from_buf.len() >= rel_batch {
                                            flush_and_report(
                                                &mut aw,
                                                &schema,
                                                &mut from_buf,
                                                &mut to_buf,
                                                &mut progress,
                                                &mut written_rows,
                                            )?;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    ("GitLabIssue", "GitLabEpic") if rel_table.name == "IN_EPIC" => {
                        for p in 1..=config.num_projects {
                            let start_issue = issue_start_for_project(p);
                            let gid = pick_group_for_project(p as u32) as usize;
                            if gid > 0 && config.num_epics_per_group > 0 {
                                let epic_start = epic_start_for_group(gid);
                                for i in 0..config.num_issues_per_project as u32 {
                                    if i % 5 == 0 {
                                        let eid =
                                            epic_start + (i % config.num_epics_per_group as u32);
                                        from_buf.push(start_issue + i);
                                        to_buf.push(eid);
                                        if from_buf.len() >= rel_batch {
                                            flush_and_report(
                                                &mut aw,
                                                &schema,
                                                &mut from_buf,
                                                &mut to_buf,
                                                &mut progress,
                                                &mut written_rows,
                                            )?;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    ("GitLabMergeRequest", "GitLabIssue") if rel_table.name == "CLOSES_ISSUE" => {
                        for p in 1..=config.num_projects {
                            if config.num_issues_per_project > 0 {
                                let start_issue = issue_start_for_project(p);
                                let start_mr = mr_start_for_project(p);
                                let max = std::cmp::min(
                                    config.num_mrs_per_project,
                                    config.num_issues_per_project,
                                );
                                for i in 0..max as u32 {
                                    let mr_id = start_mr + i;
                                    let issue_id = start_issue + i;
                                    from_buf.push(mr_id);
                                    to_buf.push(issue_id);
                                    if from_buf.len() >= rel_batch {
                                        flush_and_report(
                                            &mut aw,
                                            &schema,
                                            &mut from_buf,
                                            &mut to_buf,
                                            &mut progress,
                                            &mut written_rows,
                                        )?;
                                    }
                                }
                            }
                        }
                    }
                    ("GitLabIssue", "GitLabIssue") if rel_table.name == "RELATED_TO_ISSUE" => {
                        for p in 1..=config.num_projects {
                            if config.num_issues_per_project > 1 {
                                let start = issue_start_for_project(p);
                                let n = config.num_issues_per_project as u32;
                                for i in 0..n {
                                    let from_id = start + i;
                                    let to_id = start + ((i + 1) % n);
                                    from_buf.push(from_id);
                                    to_buf.push(to_id);
                                    if from_buf.len() >= rel_batch {
                                        flush_and_report(
                                            &mut aw,
                                            &schema,
                                            &mut from_buf,
                                            &mut to_buf,
                                            &mut progress,
                                            &mut written_rows,
                                        )?;
                                    }
                                }
                            }
                        }
                    }
                    ("GitLabMergeRequest", "GitLabMergeRequest")
                        if rel_table.name == "RELATED_TO_MERGE_REQUEST" =>
                    {
                        for p in 1..=config.num_projects {
                            if config.num_mrs_per_project > 1 {
                                let start = mr_start_for_project(p);
                                let n = config.num_mrs_per_project as u32;
                                for i in 0..n {
                                    let from_id = start + i;
                                    let to_id = start + ((i + 1) % n);
                                    from_buf.push(from_id);
                                    to_buf.push(to_id);
                                    if from_buf.len() >= rel_batch {
                                        flush_and_report(
                                            &mut aw,
                                            &schema,
                                            &mut from_buf,
                                            &mut to_buf,
                                            &mut progress,
                                            &mut written_rows,
                                        )?;
                                    }
                                }
                            }
                        }
                    }
                    ("GitLabEpic", "GitLabGroup") if rel_table.name == "BELONGS_TO_GROUP" => {
                        for g in 1..=config.num_groups {
                            let start = epic_start_for_group(g);
                            for i in 0..config.num_epics_per_group as u32 {
                                from_buf.push(start + i);
                                to_buf.push(g as u32);
                                if from_buf.len() >= rel_batch {
                                    flush_and_report(
                                        &mut aw,
                                        &schema,
                                        &mut from_buf,
                                        &mut to_buf,
                                        &mut progress,
                                        &mut written_rows,
                                    )?;
                                }
                            }
                        }
                    }
                    _ => {}
                }

                // final flush and close
                flush_and_report(
                    &mut aw,
                    &schema,
                    &mut from_buf,
                    &mut to_buf,
                    &mut progress,
                    &mut written_rows,
                )?;
                aw.close()?;
                progress.finish(written_rows);
            }
        }
        Ok(())
    }
    pub fn new() -> Self {
        Self {
            users: Vec::new(),
            groups: Vec::new(),
            projects: Vec::new(),
            issues: Vec::new(),
            merge_requests: Vec::new(),
            epics: Vec::new(),
            milestones: Vec::new(),
            config: DatasetConfig::default(),
        }
    }

    /// Generate a complete GitLab dataset with realistic relationships
    pub fn generate_dataset(&mut self, config: &DatasetConfig) {
        // Store the config for later use during export
        self.config = config.clone();
        println!(
            "Generating GitLab dataset with {} users, {} groups, {} projects...",
            config.num_users, config.num_groups, config.num_projects
        );

        // Generate base entities first
        self.generate_users(config.num_users);
        self.generate_groups(config.num_groups, config);
        self.generate_projects(config.num_projects, config);
        self.generate_milestones(config.num_milestones_per_project, config);
        self.generate_epics(config.num_epics_per_group, config);

        // Generate work items that reference the base entities
        self.generate_issues(config.num_issues_per_project, config);
        self.generate_merge_requests(config.num_mrs_per_project, config);

        println!(
            "Generated dataset: {} users, {} groups, {} projects, {} issues, {} MRs, {} epics, {} milestones",
            self.users.len(),
            self.groups.len(),
            self.projects.len(),
            self.issues.len(),
            self.merge_requests.len(),
            self.epics.len(),
            self.milestones.len()
        );
    }

    fn generate_users(&mut self, count: usize) {
        for i in 1..=count {
            let first_name: String = FirstName().fake();
            let last_name: String = LastName().fake();
            let username = format!("{}.{}", first_name.to_lowercase(), last_name.to_lowercase());

            self.users.push(GitLabUser {
                id: i as u32,
                username: username.clone(),
                name: format!("{} {}", first_name, last_name),
                email: format!("{}@{}", username, DomainSuffix().fake::<String>()),
                created_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                is_admin: (0..100).fake::<u8>() < 5, // 5% admins
                is_bot: (0..100).fake::<u8>() < 10,  // 10% bots
            });
        }
    }

    fn generate_groups(&mut self, count: usize, config: &DatasetConfig) {
        for i in 1..=count {
            let company_name: String = CompanyName().fake();
            let path = company_name
                .to_lowercase()
                .replace(" ", "-")
                .replace(".", "");

            self.groups.push(GitLabGroup {
                id: i as u32,
                name: company_name.clone(),
                path,
                description: maybe_long_text(config, CatchPhrase().fake()),
                visibility: ["public", "internal", "private"][(0..3).fake::<usize>()].to_string(),
                created_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                updated_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                projects_count: (1..20).fake(),
                members_count: (5..100).fake(),
            });
        }
    }

    fn generate_projects(&mut self, count: usize, config: &DatasetConfig) {
        for i in 1..=count {
            let project_name = format!(
                "{}-{}",
                Words(1..3).fake::<Vec<String>>().join("-"),
                ["api", "frontend", "backend", "service", "lib", "tool"][(0..6).fake::<usize>()]
            );

            self.projects.push(GitLabProject {
                id: i as u32,
                name: project_name,
                description: maybe_long_text(config, Sentence(5..15).fake()),
                visibility: ["public", "internal", "private"][(0..3).fake::<usize>()].to_string(),
                created_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                updated_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string(),
                stars_count: (0..1000).fake(),
                forks_count: (0..100).fake(),
                issues_count: (0..500).fake(),
                merge_requests_count: (0..200).fake(),
            });
        }
    }

    fn generate_milestones(&mut self, per_project: usize, config: &DatasetConfig) {
        let mut milestone_id = 1;
        for project in &self.projects {
            for i in 1..=per_project {
                self.milestones.push(GitLabMilestone {
                    id: milestone_id,
                    project_id: project.id,
                    title: format!("v{}.{}.0", (1..5).fake::<u32>(), i),
                    description: maybe_long_text(config, Sentence(3..10).fake()),
                    state: ["active", "closed"][(0..2).fake::<usize>()].to_string(),
                    created_at: DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    updated_at: DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 6, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    due_date: if (0..2).fake::<u8>() == 1 {
                        Some(
                            DateTimeBetween(
                                Utc.with_ymd_and_hms(2024, 6, 1, 0, 0, 0).unwrap(),
                                Utc.with_ymd_and_hms(2025, 6, 1, 0, 0, 0).unwrap(),
                            )
                            .fake::<DateTime<Utc>>()
                            .to_string(),
                        )
                    } else {
                        None
                    },
                    start_date: if (0..2).fake::<u8>() == 1 {
                        Some(
                            DateTimeBetween(
                                Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                                Utc.with_ymd_and_hms(2024, 12, 31, 0, 0, 0).unwrap(),
                            )
                            .fake::<DateTime<Utc>>()
                            .to_string(),
                        )
                    } else {
                        None
                    },
                });
                milestone_id += 1;
            }
        }
    }

    fn generate_epics(&mut self, per_group: usize, config: &DatasetConfig) {
        let mut epic_id = 1;
        for group in &self.groups {
            for i in 1..=per_group {
                let state = ["opened", "closed"][(0..2).fake::<usize>()].to_string();
                let created_at = DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>();

                self.epics.push(GitLabEpic {
                    id: epic_id,
                    iid: i as u32,
                    group_id: group.id,
                    author_id: self.users[(0..self.users.len()).fake::<usize>()].id,
                    title: format!("Epic: {}", Sentence(3..8).fake::<String>()),
                    description: maybe_long_text(config, Paragraph(2..5).fake()),
                    state: state.clone(),
                    created_at: created_at.to_string(),
                    updated_at: DateTimeBetween(
                        created_at,
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    closed_at: if state == "closed" {
                        Some(
                            DateTimeBetween(
                                created_at,
                                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                            )
                            .fake::<DateTime<Utc>>()
                            .to_string(),
                        )
                    } else {
                        None
                    },
                    start_date: if (0..2).fake::<u8>() == 1 {
                        Some(created_at.to_string())
                    } else {
                        None
                    },
                    due_date: if (0..2).fake::<u8>() == 1 {
                        Some(
                            DateTimeBetween(
                                created_at,
                                Utc.with_ymd_and_hms(2025, 6, 1, 0, 0, 0).unwrap(),
                            )
                            .fake::<DateTime<Utc>>()
                            .to_string(),
                        )
                    } else {
                        None
                    },
                    labels: generate_labels(),
                });
                epic_id += 1;
            }
        }
    }

    fn generate_issues(&mut self, per_project: usize, config: &DatasetConfig) {
        let mut issue_id = 1;
        for project in &self.projects {
            for i in 1..=per_project {
                let state = ["opened", "closed"][(0..2).fake::<usize>()].to_string();
                let created_at = DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>();

                self.issues.push(GitLabIssue {
                    id: issue_id,
                    iid: i as u32,
                    project_id: project.id,
                    author_id: self.users[(0..self.users.len()).fake::<usize>()].id,
                    assignee_id: if (0..3).fake::<u8>() == 1 {
                        // 33% chance of assignment
                        Some(self.users[(0..self.users.len()).fake::<usize>()].id)
                    } else {
                        None
                    },
                    title: generate_issue_title(),
                    description: maybe_long_text(config, Paragraph(1..4).fake()),
                    state: state.clone(),
                    created_at: created_at.to_string(),
                    updated_at: DateTimeBetween(
                        created_at,
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    closed_at: if state == "closed" {
                        Some(
                            DateTimeBetween(
                                created_at,
                                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                            )
                            .fake::<DateTime<Utc>>()
                            .to_string(),
                        )
                    } else {
                        None
                    },
                    labels: generate_labels(),
                    weight: if (0..3).fake::<u8>() == 1 {
                        Some((1..10).fake())
                    } else {
                        None
                    },
                    milestone_id: if (0..4).fake::<u8>() == 1 && !self.milestones.is_empty() {
                        // Find milestones for this project
                        let project_milestones: Vec<_> = self
                            .milestones
                            .iter()
                            .filter(|m| m.project_id == project.id)
                            .collect();
                        if !project_milestones.is_empty() {
                            Some(
                                project_milestones[(0..project_milestones.len()).fake::<usize>()]
                                    .id,
                            )
                        } else {
                            None
                        }
                    } else {
                        None
                    },
                    epic_id: if (0..5).fake::<u8>() == 1 && !self.epics.is_empty() {
                        Some(self.epics[(0..self.epics.len()).fake::<usize>()].id)
                    } else {
                        None
                    },
                });
                issue_id += 1;
            }
        }
    }

    fn generate_merge_requests(&mut self, per_project: usize, config: &DatasetConfig) {
        let mut mr_id = 1;
        for project in &self.projects {
            for i in 1..=per_project {
                let state = ["opened", "closed", "merged"][(0..3).fake::<usize>()].to_string();
                let created_at = DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>();

                self.merge_requests.push(GitLabMergeRequest {
                    id: mr_id,
                    iid: i as u32,
                    project_id: project.id,
                    author_id: self.users[(0..self.users.len()).fake::<usize>()].id,
                    assignee_id: if (0..2).fake::<u8>() == 1 {
                        Some(self.users[(0..self.users.len()).fake::<usize>()].id)
                    } else {
                        None
                    },
                    title: generate_mr_title(),
                    description: maybe_long_text(config, Paragraph(1..3).fake()),
                    state: state.clone(),
                    created_at: created_at.to_string(),
                    updated_at: DateTimeBetween(
                        created_at,
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string(),
                    merged_at: if state == "merged" {
                        Some(
                            DateTimeBetween(
                                created_at,
                                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                            )
                            .fake::<DateTime<Utc>>()
                            .to_string(),
                        )
                    } else {
                        None
                    },
                    closed_at: if state == "closed" {
                        Some(
                            DateTimeBetween(
                                created_at,
                                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                            )
                            .fake::<DateTime<Utc>>()
                            .to_string(),
                        )
                    } else {
                        None
                    },
                    source_branch: generate_branch_name(),
                    target_branch: ["main", "master", "develop"][(0..3).fake::<usize>()]
                        .to_string(),
                    labels: generate_labels(),
                    draft: (0..10).fake::<u8>() < 2, // 20% draft
                    changes_count: (1..50).fake(),
                    additions: (1..1000).fake(),
                    deletions: (0..500).fake(),
                    commits_count: (1..20).fake(),
                });
                mr_id += 1;
            }
        }
    }

    /// Export all data to Parquet files for bulk import
    pub fn export_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        fs::create_dir_all(output_dir)?;

        println!("Exporting GitLab data to Parquet files in: {}", output_dir);

        // Export node tables
        self.export_users_to_parquet(output_dir)?;
        self.export_groups_to_parquet(output_dir)?;
        self.export_projects_to_parquet(output_dir)?;
        self.export_issues_to_parquet(output_dir)?;
        self.export_merge_requests_to_parquet(output_dir)?;
        self.export_epics_to_parquet(output_dir)?;
        self.export_milestones_to_parquet(output_dir)?;

        // Export relationships (separate relationship parquet files per from/to pair)
        self.export_relationships_to_parquet(output_dir)?;

        println!("Successfully exported all GitLab data to Parquet files");
        Ok(())
    }

    /// Export all data to CSV files for bulk import
    pub fn export_to_csv(&self, output_dir: &str) -> anyhow::Result<()> {
        fs::create_dir_all(output_dir)?;

        println!("Exporting GitLab data to CSV files in: {}", output_dir);

        // Export node tables
        self.export_users_to_csv(output_dir)?;
        self.export_groups_to_csv(output_dir)?;
        self.export_projects_to_csv(output_dir)?;
        self.export_issues_to_csv(output_dir)?;
        self.export_merge_requests_to_csv(output_dir)?;
        self.export_epics_to_csv(output_dir)?;
        self.export_milestones_to_csv(output_dir)?;

        // Export relationships (separate relationship CSV files per from/to pair)
        self.export_relationships_to_csv(output_dir)?;

        println!("Successfully exported all GitLab data to CSV files");
        Ok(())
    }

    fn export_users_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        let file_path = Path::new(output_dir).join(&GITLAB_USER_TABLE.parquet_filename);
        write_nodes_to_parquet_streaming(
            &self.users,
            &GITLAB_USER_TABLE,
            |u| u.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} users to {}",
            self.users.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_groups_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        let file_path = Path::new(output_dir).join(&GITLAB_GROUP_TABLE.parquet_filename);
        write_nodes_to_parquet_streaming(
            &self.groups,
            &GITLAB_GROUP_TABLE,
            |g| g.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} groups to {}",
            self.groups.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_projects_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        let file_path = Path::new(output_dir).join(&GITLAB_PROJECT_TABLE.parquet_filename);
        write_nodes_to_parquet_streaming(
            &self.projects,
            &GITLAB_PROJECT_TABLE,
            |p| p.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} projects to {}",
            self.projects.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_issues_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        let file_path = Path::new(output_dir).join(&GITLAB_ISSUE_TABLE.parquet_filename);
        write_nodes_to_parquet_streaming(
            &self.issues,
            &GITLAB_ISSUE_TABLE,
            |i| i.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} issues to {}",
            self.issues.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_merge_requests_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        let file_path = Path::new(output_dir).join(&GITLAB_MERGE_REQUEST_TABLE.parquet_filename);
        write_nodes_to_parquet_streaming(
            &self.merge_requests,
            &GITLAB_MERGE_REQUEST_TABLE,
            |m| m.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} merge requests to {}",
            self.merge_requests.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_epics_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        let file_path = Path::new(output_dir).join(&GITLAB_EPIC_TABLE.parquet_filename);
        write_nodes_to_parquet_streaming(
            &self.epics,
            &GITLAB_EPIC_TABLE,
            |e| e.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} epics to {}",
            self.epics.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_milestones_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        let file_path = Path::new(output_dir).join(&GITLAB_MILESTONE_TABLE.parquet_filename);
        write_nodes_to_parquet_streaming(
            &self.milestones,
            &GITLAB_MILESTONE_TABLE,
            |m| m.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} milestones to {}",
            self.milestones.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_users_to_csv(&self, output_dir: &str) -> anyhow::Result<()> {
        let filename = GITLAB_USER_TABLE.parquet_filename.replace(".parquet", ".csv");
        let file_path = Path::new(output_dir).join(&filename);
        write_nodes_to_csv_streaming(
            &self.users,
            &GITLAB_USER_TABLE,
            |u| u.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} users to {}",
            self.users.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_groups_to_csv(&self, output_dir: &str) -> anyhow::Result<()> {
        let filename = GITLAB_GROUP_TABLE.parquet_filename.replace(".parquet", ".csv");
        let file_path = Path::new(output_dir).join(&filename);
        write_nodes_to_csv_streaming(
            &self.groups,
            &GITLAB_GROUP_TABLE,
            |g| g.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} groups to {}",
            self.groups.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_projects_to_csv(&self, output_dir: &str) -> anyhow::Result<()> {
        let filename = GITLAB_PROJECT_TABLE.parquet_filename.replace(".parquet", ".csv");
        let file_path = Path::new(output_dir).join(&filename);
        write_nodes_to_csv_streaming(
            &self.projects,
            &GITLAB_PROJECT_TABLE,
            |p| p.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} projects to {}",
            self.projects.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_issues_to_csv(&self, output_dir: &str) -> anyhow::Result<()> {
        let filename = GITLAB_ISSUE_TABLE.parquet_filename.replace(".parquet", ".csv");
        let file_path = Path::new(output_dir).join(&filename);
        write_nodes_to_csv_streaming(
            &self.issues,
            &GITLAB_ISSUE_TABLE,
            |i| i.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} issues to {}",
            self.issues.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_merge_requests_to_csv(&self, output_dir: &str) -> anyhow::Result<()> {
        let filename = GITLAB_MERGE_REQUEST_TABLE.parquet_filename.replace(".parquet", ".csv");
        let file_path = Path::new(output_dir).join(&filename);
        write_nodes_to_csv_streaming(
            &self.merge_requests,
            &GITLAB_MERGE_REQUEST_TABLE,
            |m| m.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} merge requests to {}",
            self.merge_requests.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_epics_to_csv(&self, output_dir: &str) -> anyhow::Result<()> {
        let filename = GITLAB_EPIC_TABLE.parquet_filename.replace(".parquet", ".csv");
        let file_path = Path::new(output_dir).join(&filename);
        write_nodes_to_csv_streaming(
            &self.epics,
            &GITLAB_EPIC_TABLE,
            |e| e.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} epics to {}",
            self.epics.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_milestones_to_csv(&self, output_dir: &str) -> anyhow::Result<()> {
        let filename = GITLAB_MILESTONE_TABLE.parquet_filename.replace(".parquet", ".csv");
        let file_path = Path::new(output_dir).join(&filename);
        write_nodes_to_csv_streaming(
            &self.milestones,
            &GITLAB_MILESTONE_TABLE,
            |m| m.id,
            &file_path,
            streaming_batch_rows(&self.config),
        )?;
        println!(
            "Exported {} milestones to {}",
            self.milestones.len(),
            file_path.display()
        );
        Ok(())
    }

    fn export_relationships_to_csv(&self, output_dir: &str) -> anyhow::Result<()> {
        use crate::gitlab_estimation::schema::GITLAB_RELATIONSHIP_TABLES;
        use std::collections::HashSet;

        println!(
            "Exporting GitLab relationships to CSV files in: {}",
            output_dir
        );

        // Precompute quick lookup sets by id for optional relations
        let _issue_ids: HashSet<u32> = self.issues.iter().map(|i| i.id).collect();
        let _mr_ids: HashSet<u32> = self.merge_requests.iter().map(|m| m.id).collect();
        let project_ids: HashSet<u32> = self.projects.iter().map(|p| p.id).collect();
        let milestone_ids: HashSet<u32> = self.milestones.iter().map(|m| m.id).collect();
        let epic_ids: HashSet<u32> = self.epics.iter().map(|e| e.id).collect();
        let user_ids: HashSet<u32> = self.users.iter().map(|u| u.id).collect();
        let group_ids: HashSet<u32> = self.groups.iter().map(|g| g.id).collect();

        // Deterministic helper closures for synthetic assignments
        let pick_user_for_project = |project_id: u32| -> u32 {
            if self.users.is_empty() {
                return 0;
            }
            let idx = (project_id as usize) % self.users.len();
            self.users[idx].id
        };
        let pick_group_for_project = |project_id: u32| -> u32 {
            if self.groups.is_empty() {
                return 0;
            }
            let idx = (project_id as usize) % self.groups.len();
            self.groups[idx].id
        };

        for &table in GITLAB_RELATIONSHIP_TABLES {
            for (from, to, _rel_kind) in table.from_to_pairs {
                let filename = from.relationship_filename(to).replace(".parquet", ".csv");
                let file_path = Path::new(output_dir).join(filename);

                let mut from_ids_vec: Vec<u32> = Vec::new();
                let mut to_ids_vec: Vec<u32> = Vec::new();

                match table.name {
                    // Ownership and containment
                    "OWNS_PROJECT" => {
                        // One owner per project, deterministic assignment
                        for project in &self.projects {
                            let owner_id = pick_user_for_project(project.id);
                            if owner_id != 0 {
                                from_ids_vec.push(owner_id);
                                to_ids_vec.push(project.id);
                            }
                        }
                    }
                    "CONTAINS_PROJECT" => {
                        // One group per project, deterministic assignment
                        for project in &self.projects {
                            let gid = pick_group_for_project(project.id);
                            if gid != 0 {
                                from_ids_vec.push(gid);
                                to_ids_vec.push(project.id);
                            }
                        }
                    }

                    // Project membership
                    "MEMBER_OF_PROJECT" => {
                        if !self.users.is_empty() {
                            for (idx, project) in self.projects.iter().enumerate() {
                                // Assign 2 members per project deterministically
                                let u1 = self.users[idx % self.users.len()].id;
                                let u2 =
                                    self.users[(idx.wrapping_mul(7) + 3) % self.users.len()].id;
                                from_ids_vec.push(u1);
                                to_ids_vec.push(project.id);
                                from_ids_vec.push(u2);
                                to_ids_vec.push(project.id);
                            }
                        }
                    }

                    // Group membership
                    "MEMBER_OF_GROUP" => {
                        if !self.groups.is_empty() {
                            for (idx, user) in self.users.iter().enumerate() {
                                let g1 = self.groups[idx % self.groups.len()].id;
                                from_ids_vec.push(user.id);
                                to_ids_vec.push(g1);
                                if self.groups.len() > 1 && (idx % 4 == 0) {
                                    let g2 = self.groups[(idx + 13) % self.groups.len()].id;
                                    from_ids_vec.push(user.id);
                                    to_ids_vec.push(g2);
                                }
                            }
                        }
                    }

                    // Belongs to project (issues, MRs, milestones)
                    "BELONGS_TO_PROJECT" => match (from.name, to.name) {
                        ("GitLabIssue", "GitLabProject") => {
                            for issue in &self.issues {
                                if project_ids.contains(&issue.project_id) {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(issue.project_id);
                                }
                            }
                        }
                        ("GitLabMergeRequest", "GitLabProject") => {
                            for mr in &self.merge_requests {
                                if project_ids.contains(&mr.project_id) {
                                    from_ids_vec.push(mr.id);
                                    to_ids_vec.push(mr.project_id);
                                }
                            }
                        }
                        ("GitLabMilestone", "GitLabProject") => {
                            for m in &self.milestones {
                                if project_ids.contains(&m.project_id) {
                                    from_ids_vec.push(m.id);
                                    to_ids_vec.push(m.project_id);
                                }
                            }
                        }
                        _ => {}
                    },

                    // Authored by (issues, MRs, epics)
                    "AUTHORED_BY" => match (from.name, to.name) {
                        ("GitLabIssue", "GitLabUser") => {
                            for issue in &self.issues {
                                if user_ids.contains(&issue.author_id) {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(issue.author_id);
                                }
                            }
                        }
                        ("GitLabMergeRequest", "GitLabUser") => {
                            for mr in &self.merge_requests {
                                if user_ids.contains(&mr.author_id) {
                                    from_ids_vec.push(mr.id);
                                    to_ids_vec.push(mr.author_id);
                                }
                            }
                        }
                        ("GitLabEpic", "GitLabUser") => {
                            for e in &self.epics {
                                if user_ids.contains(&e.author_id) {
                                    from_ids_vec.push(e.id);
                                    to_ids_vec.push(e.author_id);
                                }
                            }
                        }
                        _ => {}
                    },

                    // Assigned to (issues, MRs)
                    // Only present when assignee_id is Some
                    "ASSIGNED_TO" => match (from.name, to.name) {
                        ("GitLabIssue", "GitLabUser") => {
                            for issue in &self.issues {
                                if let Some(uid) = issue.assignee_id
                                    && user_ids.contains(&uid)
                                {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(uid);
                                }
                            }
                        }
                        ("GitLabMergeRequest", "GitLabUser") => {
                            for mr in &self.merge_requests {
                                if let Some(uid) = mr.assignee_id
                                    && user_ids.contains(&uid)
                                {
                                    from_ids_vec.push(mr.id);
                                    to_ids_vec.push(uid);
                                }
                            }
                        }
                        _ => {}
                    },

                    // Issue in milestone
                    "IN_MILESTONE" => {
                        if let ("GitLabIssue", "GitLabMilestone") = (from.name, to.name) {
                            for issue in &self.issues {
                                if let Some(mid) = issue.milestone_id
                                    && milestone_ids.contains(&mid)
                                {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(mid);
                                }
                            }
                        }
                    }

                    // Issue in epic
                    "IN_EPIC" => {
                        if let ("GitLabIssue", "GitLabEpic") = (from.name, to.name) {
                            for issue in &self.issues {
                                if let Some(eid) = issue.epic_id
                                    && epic_ids.contains(&eid)
                                {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(eid);
                                }
                            }
                        }
                    }

                    // Close issues by merge requests (synthetic, project-scoped)
                    "CLOSES_ISSUE" => {
                        if let ("GitLabMergeRequest", "GitLabIssue") = (from.name, to.name) {
                            // For each MR in merged/closed state, link deterministically to up to 2 issues from same project if available
                            if !self.issues.is_empty() {
                                // Build project -> Vec<issue_id>
                                let mut issues_by_project: std::collections::HashMap<
                                    u32,
                                    Vec<u32>,
                                > = std::collections::HashMap::new();
                                for is in &self.issues {
                                    issues_by_project
                                        .entry(is.project_id)
                                        .or_default()
                                        .push(is.id);
                                }
                                for (idx, mr) in self.merge_requests.iter().enumerate() {
                                    if (mr.state == "merged" || mr.state == "closed")
                                        && let Some(pool) = issues_by_project.get(&mr.project_id)
                                        && !pool.is_empty()
                                    {
                                        let i1 = pool[idx % pool.len()];
                                        from_ids_vec.push(mr.id);
                                        to_ids_vec.push(i1);
                                        if pool.len() > 1 && (idx % 3 == 0) {
                                            let i2 = pool[(idx.wrapping_mul(5) + 7) % pool.len()];
                                            if i2 != i1 {
                                                from_ids_vec.push(mr.id);
                                                to_ids_vec.push(i2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Epic belongs to group
                    "BELONGS_TO_GROUP" => {
                        if let ("GitLabEpic", "GitLabGroup") = (from.name, to.name) {
                            for e in &self.epics {
                                if group_ids.contains(&e.group_id) {
                                    from_ids_vec.push(e.id);
                                    to_ids_vec.push(e.group_id);
                                }
                            }
                        }
                    }

                    // Related relationships (symmetric synthetic)
                    "RELATED_TO_ISSUE" => {
                        if let ("GitLabIssue", "GitLabIssue") = (from.name, to.name) {
                            for chunk in self.issues.chunks(2) {
                                if chunk.len() == 2 {
                                    from_ids_vec.push(chunk[0].id);
                                    to_ids_vec.push(chunk[1].id);
                                }
                            }
                        }
                    }
                    "RELATED_TO_MERGE_REQUEST" => {
                        if let ("GitLabMergeRequest", "GitLabMergeRequest") = (from.name, to.name) {
                            for chunk in self.merge_requests.chunks(2) {
                                if chunk.len() == 2 {
                                    from_ids_vec.push(chunk[0].id);
                                    to_ids_vec.push(chunk[1].id);
                                }
                            }
                        }
                    }

                    _ => {}
                }

                if !from_ids_vec.is_empty() {
                    write_relationships_csv_streaming(
                        &from_ids_vec,
                        &to_ids_vec,
                        &file_path,
                        streaming_batch_rows(&self.config),
                    )?;
                    println!(
                        "Exported {} relationships ({} -> {}) to {}",
                        from_ids_vec.len(),
                        from.name,
                        to.name,
                        file_path.display()
                    );
                }
            }
        }

        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct DatasetConfig {
    pub dir_name: String,
    pub num_users: usize,
    pub num_groups: usize,
    pub num_projects: usize,
    pub num_issues_per_project: usize,
    pub num_mrs_per_project: usize,
    pub num_epics_per_group: usize,
    pub num_milestones_per_project: usize,
    /// Fraction [0.0, 1.0] of rows that should get long descriptions
    pub long_description_ratio: f64,
    /// Approximate size in bytes for long description fields
    pub long_description_size_bytes: usize,
}

impl Default for DatasetConfig {
    fn default() -> Self {
        Self {
            dir_name: "gitlab_estimation".to_string(),
            num_users: 100,
            num_groups: 10,
            num_projects: 50,
            num_issues_per_project: 20,
            num_mrs_per_project: 10,
            num_epics_per_group: 5,
            num_milestones_per_project: 3,
            long_description_ratio: 0.0,
            long_description_size_bytes: 0,
        }
    }
}

impl DatasetConfig {
    pub fn small() -> Self {
        Self {
            dir_name: "gitlab_estimation_small".to_string(),
            num_users: 50,
            num_groups: 5,
            num_projects: 20,
            num_issues_per_project: 10,
            num_mrs_per_project: 5,
            num_epics_per_group: 2,
            num_milestones_per_project: 2,
            long_description_ratio: 0.0,
            long_description_size_bytes: 0,
        }
    }

    pub fn large() -> Self {
        Self {
            dir_name: "gitlab_estimation_large".to_string(),
            num_users: 1000,
            num_groups: 50,
            num_projects: 500,
            num_issues_per_project: 100,
            num_mrs_per_project: 50,
            num_epics_per_group: 20,
            num_milestones_per_project: 10,
            long_description_ratio: 0.0,
            long_description_size_bytes: 0,
        }
    }

    pub fn huge() -> Self {
        Self {
            dir_name: "gitlab_estimation_huge".to_string(),
            num_users: 10000,
            num_groups: 200,
            num_projects: 6000,
            num_issues_per_project: 20,
            num_mrs_per_project: 100,
            num_epics_per_group: 10,
            num_milestones_per_project: 4,
            long_description_ratio: 0.025,
            long_description_size_bytes: 1 * 384 * 1024,
        }
    }

    pub fn giant() -> Self {
        Self {
            dir_name: "gitlab_estimation_giant".to_string(),
            num_users: 100_000,
            num_groups: 2_000,
            num_projects: 60_000,
            num_issues_per_project: 200,
            num_mrs_per_project: 1000,
            num_epics_per_group: 100,
            num_milestones_per_project: 4,
            long_description_ratio: 0.05,
            long_description_size_bytes: 1 * 512 * 1024,
        }
    }

    pub fn estimate_total_records(&self) -> usize {
        self.num_users
            + self.num_groups
            + self.num_projects
            + (self.num_projects * self.num_issues_per_project)
            + (self.num_projects * self.num_mrs_per_project)
            + (self.num_groups * self.num_epics_per_group)
            + (self.num_projects * self.num_milestones_per_project)
    }
}

// Helper functions for generating realistic data
// Static labels array to avoid repeated allocations
static ALL_LABELS: &[&str] = &[
    "bug", "feature", "enhancement", "documentation",
    "help wanted", "good first issue", "priority::high",
    "priority::medium", "priority::low", "status::in-progress",
    "status::blocked", "frontend", "backend", "api",
    "security", "performance", "refactor", "testing", "ci/cd",
];

fn generate_labels() -> String {
    let num_labels = (0..4).fake::<usize>();
    if num_labels == 0 {
        return "[]".to_string();
    }
    
    // Generate labels directly into JSON string format
    let mut result = String::with_capacity(64);
    result.push('[');
    for i in 0..num_labels {
        if i > 0 {
            result.push(',');
        }
        result.push('"');
        result.push_str(ALL_LABELS[(0..ALL_LABELS.len()).fake::<usize>()]);
        result.push('"');
    }
    result.push(']');
    result
}

static ISSUE_PREFIXES: &[&str] = &[
    "Fix", "Add", "Update", "Remove", "Improve", "Refactor", "Implement",
];
static ISSUE_SUBJECTS: &[&str] = &[
    "authentication", "user interface", "database connection",
    "API endpoint", "error handling", "performance",
    "security", "documentation", "tests",
];

fn generate_issue_title() -> String {
    let prefix = ISSUE_PREFIXES[(0..ISSUE_PREFIXES.len()).fake::<usize>()];
    let subject = ISSUE_SUBJECTS[(0..ISSUE_SUBJECTS.len()).fake::<usize>()];
    let mut result = String::with_capacity(prefix.len() + subject.len() + 1);
    result.push_str(prefix);
    result.push(' ');
    result.push_str(subject);
    result
}

static MR_PREFIXES: &[&str] = &["feat:", "fix:", "docs:", "style:", "refactor:", "test:", "chore:"];
static MR_ACTIONS: &[&str] = &["add", "update", "fix", "remove", "improve", "implement"];
static MR_SUBJECTS: &[&str] = &[
    "user authentication", "API endpoints", "database queries",
    "UI components", "error handling", "test coverage",
    "documentation", "performance",
];

fn generate_mr_title() -> String {
    let prefix = MR_PREFIXES[(0..MR_PREFIXES.len()).fake::<usize>()];
    let action = MR_ACTIONS[(0..MR_ACTIONS.len()).fake::<usize>()];
    let subject = MR_SUBJECTS[(0..MR_SUBJECTS.len()).fake::<usize>()];
    let mut result = String::with_capacity(prefix.len() + action.len() + subject.len() + 2);
    result.push_str(prefix);
    result.push(' ');
    result.push_str(action);
    result.push(' ');
    result.push_str(subject);
    result
}

static BRANCH_TYPES: &[&str] = &["feature", "bugfix", "hotfix", "chore"];
static BRANCH_SUBJECTS: &[&str] = &["auth", "ui", "api", "db", "tests", "docs", "perf", "security"];

fn generate_branch_name() -> String {
    let btype = BRANCH_TYPES[(0..BRANCH_TYPES.len()).fake::<usize>()];
    let subject = BRANCH_SUBJECTS[(0..BRANCH_SUBJECTS.len()).fake::<usize>()];
    let num: u32 = (1000..9999).fake();
    let mut result = String::with_capacity(btype.len() + subject.len() + 6);
    result.push_str(btype);
    result.push('/');
    result.push_str(subject);
    result.push('-');
    result.push_str(&num.to_string());
    result
}

fn write_relationships_parquet_streaming(
    from_ids: &[u32],
    to_ids: &[u32],
    file_path: &Path,
    batch_size: usize,
) -> anyhow::Result<()> {
    use parquet::arrow::ArrowWriter;
    use parquet::file::properties::WriterProperties;
    use std::fs::File;

    assert_eq!(from_ids.len(), to_ids.len());

    let schema = Schema::new(vec![
        Field::new("FROM", DataType::UInt32, false),
        Field::new("TO", DataType::UInt32, false),
    ]);

    let file = File::create(file_path)?;
    let props = WriterProperties::builder().build();
    let mut writer = ArrowWriter::try_new(file, std::sync::Arc::new(schema.clone()), Some(props))?;

    let total = from_ids.len();
    let mut start = 0;
    while start < total {
        let end = std::cmp::min(start + batch_size, total);
        let from_array = UInt32Array::from(from_ids[start..end].to_vec());
        let to_array = UInt32Array::from(to_ids[start..end].to_vec());
        let batch = RecordBatch::try_new(
            std::sync::Arc::new(schema.clone()),
            vec![
                std::sync::Arc::new(from_array) as std::sync::Arc<dyn arrow::array::Array>,
                std::sync::Arc::new(to_array) as std::sync::Arc<dyn arrow::array::Array>,
            ],
        )?;
        writer.write(&batch)?;
        start = end;
    }

    writer.close()?;
    Ok(())
}

fn write_nodes_to_parquet_streaming<T, F>(
    nodes: &[T],
    table: &crate::schema::types::NodeTable,
    id_callback: F,
    file_path: &Path,
    batch_size: usize,
) -> anyhow::Result<()>
where
    T: crate::schema::types::NodeFieldAccess,
    F: Fn(&T) -> u32 + Clone,
{
    use parquet::arrow::ArrowWriter;
    use parquet::file::properties::WriterProperties;
    use std::fs::File;

    let file = File::create(file_path)?;
    let schema = table.to_arrow_schema();
    let props = WriterProperties::builder()
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = std::io::BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, schema.clone(), Some(props))?;

    let mut progress = ProgressPrinter::new(table.name, file_path, nodes.len(), 256.0);
    progress.print_initial();

    let mut start = 0;
    while start < nodes.len() {
        let end = std::cmp::min(start + batch_size, nodes.len());
        let chunk = &nodes[start..end];
        let batch = ArrowBatchConverter::to_record_batch(chunk, table, |n| id_callback(n))
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
        progress.on_progress(end);
        start = end;
    }

    writer.close()?;
    progress.finish(nodes.len());
    Ok(())
}

fn write_nodes_to_csv_streaming<T, F>(
    nodes: &[T],
    table: &crate::schema::types::NodeTable,
    id_callback: F,
    file_path: &Path,
    batch_size: usize,
) -> anyhow::Result<()>
where
    T: crate::schema::types::NodeFieldAccess,
    F: Fn(&T) -> u32 + Clone,
{
    use std::fs::File;

    let file = File::create(file_path)?;
    let buf = std::io::BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = CsvWriterBuilder::new()
        .with_header(true)
        .build(buf);

    let mut progress = ProgressPrinter::new(table.name, file_path, nodes.len(), 256.0);
    progress.print_initial();

    let mut start = 0;
    while start < nodes.len() {
        let end = std::cmp::min(start + batch_size, nodes.len());
        let chunk = &nodes[start..end];
        let batch = ArrowBatchConverter::to_record_batch(chunk, table, |n| id_callback(n))
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
        progress.on_progress(end);
        start = end;
    }

    progress.finish(nodes.len());
    Ok(())
}

fn write_relationships_csv_streaming(
    from_ids: &[u32],
    to_ids: &[u32],
    file_path: &Path,
    batch_size: usize,
) -> anyhow::Result<()> {
    use std::fs::File;

    assert_eq!(from_ids.len(), to_ids.len());

    let schema = Schema::new(vec![
        Field::new("FROM", DataType::UInt32, false),
        Field::new("TO", DataType::UInt32, false),
    ]);

    let file = File::create(file_path)?;
    let buf = std::io::BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = CsvWriterBuilder::new()
        .with_header(true)
        .build(buf);

    let total = from_ids.len();
    let mut start = 0;
    while start < total {
        let end = std::cmp::min(start + batch_size, total);
        let from_array = UInt32Array::from(from_ids[start..end].to_vec());
        let to_array = UInt32Array::from(to_ids[start..end].to_vec());
        let batch = RecordBatch::try_new(
            std::sync::Arc::new(schema.clone()),
            vec![
                std::sync::Arc::new(from_array) as std::sync::Arc<dyn arrow::array::Array>,
                std::sync::Arc::new(to_array) as std::sync::Arc<dyn arrow::array::Array>,
            ],
        )?;
        writer.write(&batch)?;
        start = end;
    }

    Ok(())
}

fn streaming_batch_rows(config: &DatasetConfig) -> usize {
    // Adaptive batch sizing to avoid Arrow string offset overflow and reduce peak memory.
    // Estimate bytes per row: a small fixed overhead + expected description bytes.
    let expected_desc_bytes =
        (config.long_description_size_bytes as f64) * config.long_description_ratio;
    let bytes_per_row = 256.0 + expected_desc_bytes.max(0.0);
    // Keep each batch under configured cap.
    let max_batch_bytes = STREAMING_MAX_BATCH_BYTES;
    let mut rows = if bytes_per_row > 0.0 {
        (max_batch_bytes / bytes_per_row).floor().max(1.0) as usize
    } else {
        2_000_000
    };
    // Hard caps for safety (increased for 64GB RAM systems).
    if rows > 2_000_000 {
        rows = 2_000_000;
    }
    if rows == 0 {
        rows = 1;
    }
    rows
}

impl GitLabDataGenerator {
    fn export_relationships_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        use crate::gitlab_estimation::schema::GITLAB_RELATIONSHIP_TABLES;
        use std::collections::HashSet;

        println!(
            "Exporting GitLab relationships to Parquet files in: {}",
            output_dir
        );

        // Precompute quick lookup sets by id for optional relations
        let _issue_ids: HashSet<u32> = self.issues.iter().map(|i| i.id).collect();
        let _mr_ids: HashSet<u32> = self.merge_requests.iter().map(|m| m.id).collect();
        let project_ids: HashSet<u32> = self.projects.iter().map(|p| p.id).collect();
        let milestone_ids: HashSet<u32> = self.milestones.iter().map(|m| m.id).collect();
        let epic_ids: HashSet<u32> = self.epics.iter().map(|e| e.id).collect();
        let user_ids: HashSet<u32> = self.users.iter().map(|u| u.id).collect();
        let group_ids: HashSet<u32> = self.groups.iter().map(|g| g.id).collect();

        // Deterministic helper closures for synthetic assignments
        let pick_user_for_project = |project_id: u32| -> u32 {
            if self.users.is_empty() {
                return 0;
            }
            let idx = (project_id as usize) % self.users.len();
            self.users[idx].id
        };
        let pick_group_for_project = |project_id: u32| -> u32 {
            if self.groups.is_empty() {
                return 0;
            }
            let idx = (project_id as usize) % self.groups.len();
            self.groups[idx].id
        };

        for &table in GITLAB_RELATIONSHIP_TABLES {
            for (from, to, _rel_kind) in table.from_to_pairs {
                let filename = from.relationship_filename(to);
                let file_path = Path::new(output_dir).join(filename);

                let mut from_ids_vec: Vec<u32> = Vec::new();
                let mut to_ids_vec: Vec<u32> = Vec::new();

                match table.name {
                    // Ownership and containment
                    "OWNS_PROJECT" => {
                        // One owner per project, deterministic assignment
                        for project in &self.projects {
                            let owner_id = pick_user_for_project(project.id);
                            if owner_id != 0 {
                                from_ids_vec.push(owner_id);
                                to_ids_vec.push(project.id);
                            }
                        }
                    }
                    "CONTAINS_PROJECT" => {
                        // One group per project, deterministic assignment
                        for project in &self.projects {
                            let gid = pick_group_for_project(project.id);
                            if gid != 0 {
                                from_ids_vec.push(gid);
                                to_ids_vec.push(project.id);
                            }
                        }
                    }

                    // Project membership
                    "MEMBER_OF_PROJECT" => {
                        if !self.users.is_empty() {
                            for (idx, project) in self.projects.iter().enumerate() {
                                // Assign 2 members per project deterministically
                                let u1 = self.users[idx % self.users.len()].id;
                                let u2 =
                                    self.users[(idx.wrapping_mul(7) + 3) % self.users.len()].id;
                                from_ids_vec.push(u1);
                                to_ids_vec.push(project.id);
                                from_ids_vec.push(u2);
                                to_ids_vec.push(project.id);
                            }
                        }
                    }

                    // Group membership
                    "MEMBER_OF_GROUP" => {
                        if !self.groups.is_empty() {
                            for (idx, user) in self.users.iter().enumerate() {
                                let g1 = self.groups[idx % self.groups.len()].id;
                                from_ids_vec.push(user.id);
                                to_ids_vec.push(g1);
                                if self.groups.len() > 1 && (idx % 4 == 0) {
                                    let g2 = self.groups[(idx + 13) % self.groups.len()].id;
                                    from_ids_vec.push(user.id);
                                    to_ids_vec.push(g2);
                                }
                            }
                        }
                    }

                    // Belongs to project (issues, MRs, milestones)
                    "BELONGS_TO_PROJECT" => match (from.name, to.name) {
                        ("GitLabIssue", "GitLabProject") => {
                            for issue in &self.issues {
                                if project_ids.contains(&issue.project_id) {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(issue.project_id);
                                }
                            }
                        }
                        ("GitLabMergeRequest", "GitLabProject") => {
                            for mr in &self.merge_requests {
                                if project_ids.contains(&mr.project_id) {
                                    from_ids_vec.push(mr.id);
                                    to_ids_vec.push(mr.project_id);
                                }
                            }
                        }
                        ("GitLabMilestone", "GitLabProject") => {
                            for m in &self.milestones {
                                if project_ids.contains(&m.project_id) {
                                    from_ids_vec.push(m.id);
                                    to_ids_vec.push(m.project_id);
                                }
                            }
                        }
                        _ => {}
                    },

                    // Authored by (issues, MRs, epics)
                    "AUTHORED_BY" => match (from.name, to.name) {
                        ("GitLabIssue", "GitLabUser") => {
                            for issue in &self.issues {
                                if user_ids.contains(&issue.author_id) {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(issue.author_id);
                                }
                            }
                        }
                        ("GitLabMergeRequest", "GitLabUser") => {
                            for mr in &self.merge_requests {
                                if user_ids.contains(&mr.author_id) {
                                    from_ids_vec.push(mr.id);
                                    to_ids_vec.push(mr.author_id);
                                }
                            }
                        }
                        ("GitLabEpic", "GitLabUser") => {
                            for e in &self.epics {
                                if user_ids.contains(&e.author_id) {
                                    from_ids_vec.push(e.id);
                                    to_ids_vec.push(e.author_id);
                                }
                            }
                        }
                        _ => {}
                    },

                    // Assigned to (issues, MRs)
                    // Only present when assignee_id is Some
                    "ASSIGNED_TO" => match (from.name, to.name) {
                        ("GitLabIssue", "GitLabUser") => {
                            for issue in &self.issues {
                                if let Some(uid) = issue.assignee_id
                                    && user_ids.contains(&uid)
                                {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(uid);
                                }
                            }
                        }
                        ("GitLabMergeRequest", "GitLabUser") => {
                            for mr in &self.merge_requests {
                                if let Some(uid) = mr.assignee_id
                                    && user_ids.contains(&uid)
                                {
                                    from_ids_vec.push(mr.id);
                                    to_ids_vec.push(uid);
                                }
                            }
                        }
                        _ => {}
                    },

                    // Issue in milestone
                    "IN_MILESTONE" => {
                        if let ("GitLabIssue", "GitLabMilestone") = (from.name, to.name) {
                            for issue in &self.issues {
                                if let Some(mid) = issue.milestone_id
                                    && milestone_ids.contains(&mid)
                                {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(mid);
                                }
                            }
                        }
                    }

                    // Issue in epic
                    "IN_EPIC" => {
                        if let ("GitLabIssue", "GitLabEpic") = (from.name, to.name) {
                            for issue in &self.issues {
                                if let Some(eid) = issue.epic_id
                                    && epic_ids.contains(&eid)
                                {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(eid);
                                }
                            }
                        }
                    }

                    // Close issues by merge requests (synthetic, project-scoped)
                    "CLOSES_ISSUE" => {
                        if let ("GitLabMergeRequest", "GitLabIssue") = (from.name, to.name) {
                            // For each MR in merged/closed state, link deterministically to up to 2 issues from same project if available
                            if !self.issues.is_empty() {
                                // Build project -> Vec<issue_id>
                                let mut issues_by_project: std::collections::HashMap<
                                    u32,
                                    Vec<u32>,
                                > = std::collections::HashMap::new();
                                for is in &self.issues {
                                    issues_by_project
                                        .entry(is.project_id)
                                        .or_default()
                                        .push(is.id);
                                }
                                for (idx, mr) in self.merge_requests.iter().enumerate() {
                                    if (mr.state == "merged" || mr.state == "closed")
                                        && let Some(pool) = issues_by_project.get(&mr.project_id)
                                        && !pool.is_empty()
                                    {
                                        let i1 = pool[idx % pool.len()];
                                        from_ids_vec.push(mr.id);
                                        to_ids_vec.push(i1);
                                        if pool.len() > 1 && (idx % 3 == 0) {
                                            let i2 = pool[(idx.wrapping_mul(5) + 7) % pool.len()];
                                            if i2 != i1 {
                                                from_ids_vec.push(mr.id);
                                                to_ids_vec.push(i2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Epic belongs to group
                    "BELONGS_TO_GROUP" => {
                        if let ("GitLabEpic", "GitLabGroup") = (from.name, to.name) {
                            for e in &self.epics {
                                if group_ids.contains(&e.group_id) {
                                    from_ids_vec.push(e.id);
                                    to_ids_vec.push(e.group_id);
                                }
                            }
                        }
                    }

                    // Related relationships (symmetric synthetic)
                    "RELATED_TO_ISSUE" => {
                        if let ("GitLabIssue", "GitLabIssue") = (from.name, to.name) {
                            for chunk in self.issues.chunks(2) {
                                if chunk.len() == 2 {
                                    from_ids_vec.push(chunk[0].id);
                                    to_ids_vec.push(chunk[1].id);
                                }
                            }
                        }
                    }
                    "RELATED_TO_MERGE_REQUEST" => {
                        if let ("GitLabMergeRequest", "GitLabMergeRequest") = (from.name, to.name) {
                            for chunk in self.merge_requests.chunks(2) {
                                if chunk.len() == 2 {
                                    from_ids_vec.push(chunk[0].id);
                                    to_ids_vec.push(chunk[1].id);
                                }
                            }
                        }
                    }

                    _ => {}
                }

                if !from_ids_vec.is_empty() {
                    write_relationships_parquet_streaming(
                        &from_ids_vec,
                        &to_ids_vec,
                        &file_path,
                        streaming_batch_rows(&self.config),
                    )?;
                    println!(
                        "Exported {} relationships ({} -> {}) to {}",
                        from_ids_vec.len(),
                        from.name,
                        to.name,
                        file_path.display()
                    );
                }
            }
        }

        Ok(())
    }
}

fn maybe_long_text(config: &DatasetConfig, default_text: String) -> String {
    if config.long_description_ratio <= 0.0 || config.long_description_size_bytes == 0 {
        return default_text;
    }
    let threshold = (config.long_description_ratio * 1_000_000.0).clamp(0.0, 1_000_000.0) as u32;
    let roll: u32 = (0..1_000_000u32).fake();
    if roll < threshold {
        // Generate a deterministic large string of requested size
        // Use ASCII 'x' chars to avoid heavy allocations from lorem generation
        let size = config.long_description_size_bytes;
        let bytes = vec![b'x'; size];
        match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => default_text,
        }
    } else {
        default_text
    }
}
