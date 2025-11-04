use crate::gitlab_estimation::schema::*;
use crate::schema::types::{ArrowBatchConverter, NodeFieldAccess, NodeTable, ToArrowBatch};
use arrow::record_batch::RecordBatch;
use arrow::{
    array::UInt32Array,
    datatypes::{DataType, Field, Schema},
};
use chrono::{DateTime, TimeZone, Utc};
use fake::Fake;
use fake::faker::chrono::en::*;
use fake::faker::company::en::*;
use fake::faker::internet::en::*;
use fake::faker::lorem::en::*;
use fake::faker::name::en::*;
use parquet::arrow::ArrowWriter;
use rayon::prelude::*;
// use std::collections::HashMap; // reserved for future mapping needs
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

// Parquet writer tuning constants
const PARQUET_IO_BUFFER_SIZE_BYTES: usize = 32 * 1024 * 1024; // 32 MiB
const PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES: usize = 8 * 1024 * 1024; // 8 MiB
const PARQUET_DICTIONARY_ENABLED: bool = false;
const PARQUET_COMPRESSION: parquet::basic::Compression = parquet::basic::Compression::SNAPPY;
const STREAMING_MAX_BATCH_BYTES: f64 = 256.0 * 1024.0 * 1024.0; // cap per batch to ~256 MiB (increased for better throughput)
const PARALLEL_CHUNK_SIZE: usize = 10_000; // Generate chunks of this size in parallel

// Progress reporter printing at 10% increments with size and ETA estimates
pub struct ProgressPrinter {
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
        for col in table.columns.iter() {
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

        println!("\n=== Pre-generating String and Date Pools ===\n");
        println!("Using {} CPU threads for parallel processing", rayon::current_num_threads());
        const POOL_SIZE: usize = 10_000;
        
        println!("Generating name pools...");
        let (first_names, last_names) = rayon::join(
            || (0..POOL_SIZE).into_par_iter().map(|_| FirstName().fake()).collect::<Vec<String>>(),
            || (0..POOL_SIZE).into_par_iter().map(|_| LastName().fake()).collect::<Vec<String>>(),
        );
        
        println!("Generating company and domain pools...");
        let (company_names, domain_suffixes) = rayon::join(
            || (0..POOL_SIZE.min(config.num_groups.max(1000))).into_par_iter().map(|_| CompanyName().fake()).collect::<Vec<String>>(),
            || (0..100).into_par_iter().map(|_| DomainSuffix().fake()).collect::<Vec<String>>(),
        );
        
        println!("Generating sentence pools...");
        let (sentences, catch_phrases) = rayon::join(
            || (0..POOL_SIZE).into_par_iter().map(|_| Sentence(5..15).fake()).collect::<Vec<String>>(),
            || (0..POOL_SIZE.min(config.num_groups.max(1000))).into_par_iter().map(|_| CatchPhrase().fake()).collect::<Vec<String>>(),
        );
        
        println!("Generating title pools...");
        let (issue_titles, mr_titles) = rayon::join(
            || (0..POOL_SIZE).into_par_iter().map(|_| generate_issue_title()).collect::<Vec<String>>(),
            || (0..POOL_SIZE).into_par_iter().map(|_| {
                format!("Merge Request: {}", Sentence(3..8).fake::<String>())
            }).collect::<Vec<String>>(),
        );
        
        println!("Generating project name components...");
        let project_words: Vec<String> = (0..POOL_SIZE).into_par_iter().map(|_| Words(1..3).fake::<Vec<String>>().join("-")).collect();
        let project_types = ["api", "frontend", "backend", "service", "lib", "tool"];
        
        println!("Generating date pools...");
        let (date_pool, date_pool_2024) = rayon::join(
            || (0..1000).into_par_iter().map(|_| {
                DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()
            }).collect::<Vec<String>>(),
            || (0..1000).into_par_iter().map(|_| {
                DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()
            }).collect::<Vec<String>>(),
        );
        
        println!("Pool generation complete. Starting data generation...\n");

        println!("[1/6] Generating users...");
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
                let props = WriterProperties::builder()
                    .set_max_row_group_size(row_group_size)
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

        // 1) Users (generate in parallel chunks, write sequentially)
        let mut user_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_USER_TABLE.parquet_filename),
            &GITLAB_USER_TABLE,
            batch_rows,
            expected_users,
            Self::estimate_bytes_per_row(config, &GITLAB_USER_TABLE),
        )?;
        
        let first_names_ref = &first_names;
        let last_names_ref = &last_names;
        let domain_suffixes_ref = &domain_suffixes;
        let date_pool_ref = &date_pool;
        
        let user_chunks: Vec<Vec<GitLabUser>> = (1..=config.num_users)
            .collect::<Vec<_>>()
            .par_chunks(PARALLEL_CHUNK_SIZE)
            .map(|chunk| {
                chunk.iter().map(|&i| {
                    let idx = (i - 1) % POOL_SIZE;
                    let first_name = &first_names_ref[idx];
                    let last_name = &last_names_ref[idx];
                    let username = format!("{}.{}", first_name.to_lowercase(), last_name.to_lowercase());
                    GitLabUser {
                        state: None,
                        updated_at: None,
                        id: i as u32,
                        username: Some(username.clone()),
                        name: Some(format!("{} {}", first_name, last_name)),
                        email: Some(format!("{}@{}", username, &domain_suffixes_ref[idx % domain_suffixes_ref.len()])),
                        created_at: Some(date_pool_ref[idx % date_pool_ref.len()].clone()),
                    }
                }).collect()
            })
            .collect();
        
        let mut buf_users: Vec<GitLabUser> = Vec::with_capacity(batch_rows);
        for chunk in user_chunks {
            for user in chunk {
                buf_users.push(user);
                if buf_users.len() >= batch_rows {
                    user_writer.write_chunk(&buf_users, |u| u.id)?;
                    buf_users.clear();
                }
            }
        }
        user_writer.write_chunk(&buf_users, |u| u.id)?;
        println!("[GitLabUser] Finalizing file...");
        user_writer.close()?;
        println!("[1/6] Users complete.\n");

        println!("[2/6] Generating groups...");
        // 2) Groups (generate in parallel chunks)
        let mut group_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_GROUP_TABLE.parquet_filename),
            &GITLAB_GROUP_TABLE,
            batch_rows,
            expected_groups,
            Self::estimate_bytes_per_row(config, &GITLAB_GROUP_TABLE),
        )?;
        
        let company_names_ref = &company_names;
        let catch_phrases_ref = &catch_phrases;
        let date_pool_2024_ref = &date_pool_2024;
        
        let group_chunks: Vec<Vec<GitLabGroup>> = (1..=config.num_groups)
            .collect::<Vec<_>>()
            .par_chunks(PARALLEL_CHUNK_SIZE)
            .map(|chunk| {
                chunk.iter().map(|&i| {
                    let idx = (i - 1) % company_names_ref.len();
                    let company_name = &company_names_ref[idx];
                    let path = company_name
                        .to_lowercase()
                        .replace(" ", "-")
                        .replace(".", "");
                    let date_idx = idx % date_pool_ref.len();
                    let date_idx_2024 = idx % date_pool_2024_ref.len();
                    GitLabGroup {
                        parent_id: None,
                        root_namespace_id: 0,
                        group_id: i as u32,
                        name: Some(company_name.clone()),
                        full_path: Some(path),
                        description: Some(maybe_long_text(config, catch_phrases_ref[idx % catch_phrases_ref.len()].clone())),
                        visibility_level: Some(["public", "internal", "private"][i % 3].to_string()),
                        created_at: Some(date_pool_ref[date_idx].clone()),
                        updated_at: Some(date_pool_2024_ref[date_idx_2024].clone()),
                    }
                }).collect()
            })
            .collect();
        
        let mut buf_groups: Vec<GitLabGroup> = Vec::with_capacity(batch_rows);
        for chunk in group_chunks {
            for group in chunk {
                buf_groups.push(group);
                if buf_groups.len() >= batch_rows {
                    group_writer.write_chunk(&buf_groups, |g| g.group_id)?;
                    buf_groups.clear();
                }
            }
        }
        group_writer.write_chunk(&buf_groups, |g| g.group_id)?;
        println!("[GitLabGroup] Finalizing file...");
        group_writer.close()?;
        println!("[2/6] Groups complete.\n");

        println!("[3/6] Generating projects...");
        // 3) Projects (parallelize generation)
        let mut project_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_PROJECT_TABLE.parquet_filename),
            &GITLAB_PROJECT_TABLE,
            batch_rows,
            expected_projects,
            Self::estimate_bytes_per_row(config, &GITLAB_PROJECT_TABLE),
        )?;
        
        let sentences_ref = &sentences;
        let project_words_ref = &project_words;
        let date_pool_ref = &date_pool;
        let date_pool_2024_ref = &date_pool_2024;
        
        let project_chunks: Vec<Vec<GitLabProject>> = (1..=config.num_projects)
            .collect::<Vec<_>>()
            .par_chunks(PARALLEL_CHUNK_SIZE)
            .map(|chunk| {
                chunk.iter().map(|&i| {
                    let idx = (i - 1) % POOL_SIZE;
                    let project_name = format!("{}-{}", project_words_ref[idx], project_types[i % project_types.len()]);
                    let full_path = format!("group-{}/project-{}", (i % 10) + 1, i);
                    GitLabProject {
                        id: i as u32,
                        name: Some(project_name),
                        full_path: Some(full_path),
                        description: Some(maybe_long_text(config, sentences_ref[idx].clone())),
                        visibility_level: Some(["public", "internal", "private"][i % 3].to_string()),
                        created_at: Some(date_pool_ref[idx % date_pool_ref.len()].clone()),
                        updated_at: Some(date_pool_2024_ref[idx % date_pool_2024_ref.len()].clone()),
                        namespace_id: i as u32,
                    }
                }).collect()
            })
            .collect();
        
        let mut buf_projects: Vec<GitLabProject> = Vec::with_capacity(batch_rows);
        for chunk in project_chunks {
            for project in chunk {
                buf_projects.push(project);
                if buf_projects.len() >= batch_rows {
                    project_writer.write_chunk(&buf_projects, |p| p.id)?;
                    buf_projects.clear();
                }
            }
        }
        project_writer.write_chunk(&buf_projects, |p| p.id)?;
        println!("[GitLabProject] Finalizing file...");
        project_writer.close()?;
        println!("[3/6] Projects complete.\n");

        println!("[4/6] Generating milestones and epics...");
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

        // 4) Milestones (parallelize by project)
        let mut milestone_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_MILESTONE_TABLE.parquet_filename),
            &GITLAB_MILESTONE_TABLE,
            batch_rows,
            expected_milestones,
            Self::estimate_bytes_per_row(config, &GITLAB_MILESTONE_TABLE),
        )?;
        
        let milestone_chunks: Vec<Vec<GitLabMilestone>> = (1..=config.num_projects)
            .collect::<Vec<_>>()
            .par_chunks(100.max(PARALLEL_CHUNK_SIZE / config.num_milestones_per_project.max(1)))
            .map(|project_chunk| {
                let mut milestones = Vec::new();
                for &p in project_chunk {
                    let mut next_id = milestone_start_for_project(p);
                    for i in 1..=config.num_milestones_per_project {
                        let idx = ((p * config.num_milestones_per_project + i - 1) % POOL_SIZE) as usize;
                        milestones.push(GitLabMilestone {
                            id: next_id,
                            project_id: p as u32,
                            title: format!("v{}.{}.0", (p % 4) + 1, i),
                            description: maybe_long_text(config, sentences_ref[idx % sentences_ref.len()].clone()),
                            state: ["active", "closed"][(p + i) % 2].to_string(),
                            created_at: date_pool_2024_ref[idx % date_pool_2024_ref.len()].clone(),
                            updated_at: date_pool_2024_ref[(idx + 100) % date_pool_2024_ref.len()].clone(),
                            due_date: None,
                            start_date: None,
                        });
                        next_id += 1;
                    }
                }
                milestones
            })
            .collect();
        
        let mut buf_milestones: Vec<GitLabMilestone> = Vec::with_capacity(batch_rows);
        for chunk in milestone_chunks {
            for milestone in chunk {
                buf_milestones.push(milestone);
                if buf_milestones.len() >= batch_rows {
                    milestone_writer.write_chunk(&buf_milestones, |m| m.id)?;
                    buf_milestones.clear();
                }
            }
        }
        milestone_writer.write_chunk(&buf_milestones, |m| m.id)?;
        println!("[GitLabMilestone] Finalizing file...");
        milestone_writer.close()?;

        // 5) Epics (parallelize by group)
        let mut epic_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_EPIC_TABLE.parquet_filename),
            &GITLAB_EPIC_TABLE,
            batch_rows,
            expected_epics,
            Self::estimate_bytes_per_row(config, &GITLAB_EPIC_TABLE),
        )?;
        
        let epic_chunks: Vec<Vec<GitLabEpic>> = (1..=config.num_groups)
            .collect::<Vec<_>>()
            .par_chunks(100.max(PARALLEL_CHUNK_SIZE / config.num_epics_per_group.max(1)))
            .map(|group_chunk| {
                let mut epics = Vec::new();
                for &g in group_chunk {
                    let mut next_id = epic_start_for_group(g);
                    for i in 1..=config.num_epics_per_group {
                        let idx = ((g * config.num_epics_per_group + i - 1) % POOL_SIZE) as usize;
                        let author_id = ((next_id as usize) % config.num_users + 1) as u32;
                        let group_full_path = format!("group-{}", g);
                        epics.push(GitLabEpic {
                            id: next_id,
                            iid: i as u32,
                            group_id: g as u32,
                            author_id: Some(author_id),
                            title: Some(format!("Epic: {}", sentences_ref[idx % sentences_ref.len()])),
                            assignee_id: None,
                            confidential: false,
                            color: None,
                            group_full_path: Some(group_full_path),
                            state_id: ["opened", "closed"][(g + i) % 2].to_string(),
                            created_at: Some(date_pool_2024_ref[idx % date_pool_2024_ref.len()].clone()),
                            updated_at: Some(date_pool_2024_ref[(idx + 50) % date_pool_2024_ref.len()].clone()),
                            closed_at: None,
                            start_date: None,
                            end_date: None,
                        });
                        next_id += 1;
                    }
                }
                epics
            })
            .collect();
        
        let mut buf_epics: Vec<GitLabEpic> = Vec::with_capacity(batch_rows);
        for chunk in epic_chunks {
            for epic in chunk {
                buf_epics.push(epic);
                if buf_epics.len() >= batch_rows {
                    epic_writer.write_chunk(&buf_epics, |e| e.id)?;
                    buf_epics.clear();
                }
            }
        }
        epic_writer.write_chunk(&buf_epics, |e| e.id)?;
        println!("[GitLabEpic] Finalizing file...");
        epic_writer.close()?;
        println!("[4/6] Milestones and epics complete.\n");

        println!("[5/6] Generating issues and merge requests...");
        // 6) Issues (parallelize by project)
        let mut issue_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_ISSUE_TABLE.parquet_filename),
            &GITLAB_ISSUE_TABLE,
            batch_rows,
            expected_issues,
            Self::estimate_bytes_per_row(config, &GITLAB_ISSUE_TABLE),
        )?;
        
        let issue_titles_ref = &issue_titles;
        
        let project_chunk_size = 100.max(PARALLEL_CHUNK_SIZE / config.num_issues_per_project.max(1));
        let issue_chunks: Vec<Vec<GitLabIssue>> = (1..=config.num_projects)
            .collect::<Vec<_>>()
            .par_chunks(project_chunk_size)
            .map(|project_chunk| {
                let mut issues = Vec::new();
                for &p in project_chunk {
                    let mut next_issue_id = issue_start_for_project(p);
                    let group_id_for_project = pick_group_for_project(p as u32, config.num_groups);
                    for i in 1..=config.num_issues_per_project {
                        let idx = ((p * config.num_issues_per_project + i - 1) % POOL_SIZE) as usize;
                        let date_idx = idx % date_pool_2024_ref.len();
                        let created_at = &date_pool_2024_ref[date_idx];
                        let author_id = ((p + i) % config.num_users + 1) as u32;
                        let project_full_path = format!("group-{}/project-{}", group_id_for_project, p);
                        issues.push(GitLabIssue {
                            id: next_issue_id,
                            iid: i as u32,
                            project_id: p as u32,
                            author_id: Some(author_id),
                            title: Some(issue_titles_ref[idx].clone()),
                            state_id: ["opened", "closed"][(p + i) % 2].to_string(),
                            created_at: Some(created_at.clone()),
                            updated_at: Some(date_pool_2024_ref[(date_idx + 1) % date_pool_2024_ref.len()].clone()),
                            closed_at: Some(created_at.clone()),
                            project_full_path: Some(project_full_path),
                        });
                        next_issue_id += 1;
                    }
                }
                issues
            })
            .collect();
        
        let mut buf_issues: Vec<GitLabIssue> = Vec::with_capacity(batch_rows);
        for chunk in issue_chunks {
            for issue in chunk {
                buf_issues.push(issue);
                if buf_issues.len() >= batch_rows {
                    issue_writer.write_chunk(&buf_issues, |i| i.id)?;
                    buf_issues.clear();
                }
            }
        }
        issue_writer.write_chunk(&buf_issues, |i| i.id)?;
        println!("[GitLabIssue] Finalizing file...");
        issue_writer.close()?;

        // 7) Merge Requests (parallelize by project)
        let mut mr_writer = NodeStreamWriter::new(
            &Path::new(output_dir).join(GITLAB_MERGE_REQUEST_TABLE.parquet_filename),
            &GITLAB_MERGE_REQUEST_TABLE,
            batch_rows,
            expected_mrs,
            Self::estimate_bytes_per_row(config, &GITLAB_MERGE_REQUEST_TABLE),
        )?;
        
        let mr_titles_ref = &mr_titles;
        
        let mr_project_chunk_size = 100.max(PARALLEL_CHUNK_SIZE / config.num_mrs_per_project.max(1));
        let mr_chunks: Vec<Vec<GitLabMergeRequest>> = (1..=config.num_projects)
            .collect::<Vec<_>>()
            .par_chunks(mr_project_chunk_size)
            .map(|project_chunk| {
                let mut mrs = Vec::new();
                for &p in project_chunk {
                    let mut next_mr_id = mr_start_for_project(p);
                    for i in 1..=config.num_mrs_per_project {
                        let idx = ((p * config.num_mrs_per_project + i - 1) % POOL_SIZE) as usize;
                        let date_idx = idx % date_pool_2024_ref.len();
                        let created_at = &date_pool_2024_ref[date_idx];
                        let author_id = ((p + i * 3) % config.num_users + 1) as u32;
                        let state = ["opened", "closed", "merged"][(p + i) % 3].to_string();
                        mrs.push(GitLabMergeRequest {
                            id: next_mr_id,
                            iid: i as u32,
                            target_project_id: p as u32,
                            project_full_path: Some(format!("group-{}/project-{}", (p % 10) + 1, p)),
                            source_project_id: None,
                            author_id: Some(author_id),
                            title: Some(mr_titles_ref[idx].clone()),
                            state_id: state.clone(),
                            created_at: Some(created_at.clone()),
                            updated_at: Some(date_pool_2024_ref[(date_idx + 1) % date_pool_2024_ref.len()].clone()),
                            merged_at: None,
                        });
                        next_mr_id += 1;
                    }
                }
                mrs
            })
            .collect();
        
        let mut buf_mrs: Vec<GitLabMergeRequest> = Vec::with_capacity(batch_rows);
        for chunk in mr_chunks {
            for mr in chunk {
                buf_mrs.push(mr);
                if buf_mrs.len() >= batch_rows {
                    mr_writer.write_chunk(&buf_mrs, |m| m.id)?;
                    buf_mrs.clear();
                }
            }
        }
        mr_writer.write_chunk(&buf_mrs, |m| m.id)?;
        println!("[GitLabMergeRequest] Finalizing file...");
        mr_writer.close()?;
        println!("[5/6] Issues and merge requests complete.\n");

        println!("[6/6] Generating relationships...");
        // Second pass: generate relationships by from/to pair with single writer at a time
        Self::generate_relationships_second_pass(config, output_dir)?;
        println!("[6/6] Relationships complete.\n");

        // Export extended entities (branches, descriptions, notes, CI, vulnerabilities)
        crate::gitlab_estimation::extended_entities_generator::export_all_extended_entities(
            config,
            output_dir,
            batch_rows,
        )?;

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

        for &rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
            for (from, to, _rel_kind) in rel_table.from_to_pairs.iter() {
                let filename = from.relationship_filename(to);
                let path = Path::new(output_dir).join(&filename);
                let writer = {
                    // reuse RelStreamWriter with row_group_size ~ rel_batch
                    // Defined above; recreate here minimally
                    use parquet::{arrow::ArrowWriter, file::properties::WriterProperties};
                    use std::fs::File;
                    let file = File::create(&path)?;
                    let schema = std::sync::Arc::new(Schema::new(vec![
                        Field::new("source_id", DataType::UInt32, false),
                        Field::new("target_id", DataType::UInt32, false),
                    ]));
                    let props = WriterProperties::builder()
                        .set_max_row_group_size(rel_batch)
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
        }
    }

    /// Generate a complete GitLab dataset with realistic relationships
    pub fn generate_dataset(&mut self, config: &DatasetConfig) {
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
                username: Some(username.clone()),
                name: Some(format!("{} {}", first_name, last_name)),
                email: Some(format!("{}@{}", username, DomainSuffix().fake::<String>())),
                created_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string()),
                updated_at: None, 
                state: None,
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
                name: Some(company_name.clone()),
                full_path: Some(path),
                description: Some(maybe_long_text(config, CatchPhrase().fake())),
                visibility_level: Some(["public", "internal", "private"][(0..3).fake::<usize>()].to_string()),
                created_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string()),
                updated_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string()),
                parent_id: None,
                root_namespace_id: 0,
                group_id: i as u32,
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
                name: Some(project_name),
                description: Some(maybe_long_text(config, Sentence(5..15).fake())),
                visibility_level: Some(["public", "internal", "private"][(0..3).fake::<usize>()].to_string()),
                created_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string()),
                updated_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                )
                .fake::<DateTime<Utc>>()
                .to_string()),
                full_path: Some(format!("group-{}/project-{}", (i % 10) + 1, i)),
                namespace_id: i as u32,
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
                  end_date: None,
                    id: epic_id,
                    iid: i as u32,
                    group_id: group.group_id,
                    author_id: Some(self.users[(0..self.users.len()).fake::<usize>()].id),
                    title: Some(format!("Epic: {}", Sentence(3..8).fake::<String>())),
                    state_id: state.clone(),
                    group_full_path: Some(format!("group-{}", group.group_id)),
                    assignee_id: None,
                    confidential: false,
                    color: None,
                    created_at: Some(created_at.to_string()),
                    updated_at: Some(DateTimeBetween(
                        created_at,
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string()),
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

                } );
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
                  project_full_path: Some(format!("group-{}/project-{}", (project.id % 10) + 1, project.id)),
                    id: issue_id,
                    iid: i as u32,
                    project_id: project.id,
                    author_id: Some(self.users[(0..self.users.len()).fake::<usize>()].id),
                    title: Some(generate_issue_title()),
                    state_id: state.clone(),
                    created_at: Some(created_at.to_string()),
                    updated_at: Some(DateTimeBetween(
                        created_at,
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string()),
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
                    }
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
                    author_id: Some(self.users[(0..self.users.len()).fake::<usize>()].id),
                    title: Some(generate_mr_title()),
                    state_id: state.clone(),
                    created_at: Some(created_at.to_string()),
                    updated_at: Some(DateTimeBetween(
                        created_at,
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    )
                    .fake::<DateTime<Utc>>()
                    .to_string()),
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
                    target_project_id: project.id,
                    project_full_path: Some(format!("group-{}/project-{}", (project.id % 10) + 1, project.id)),
                    source_project_id: None,
                });
                mr_id += 1;
            }
        }
    }

    pub fn export_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        fs::create_dir_all(output_dir)?;

        self.export_users_to_parquet(output_dir)?;
        self.export_groups_to_parquet(output_dir)?;
        self.export_projects_to_parquet(output_dir)?;
        self.export_issues_to_parquet(output_dir)?;
        self.export_merge_requests_to_parquet(output_dir)?;
        self.export_epics_to_parquet(output_dir)?;
        self.export_milestones_to_parquet(output_dir)?;

        // Export relationships (separate relationship parquet files per from/to pair)
        self.export_relationships_to_parquet(output_dir)?;

        // Derive config from the generator's data for extended entities
        let derived_config = DatasetConfig {
            num_users: self.users.len(),
            num_groups: self.groups.len(),
            num_projects: self.projects.len(),
            num_issues_per_project: if self.projects.is_empty() { 0 } else { self.issues.len() / self.projects.len() },
            num_mrs_per_project: if self.projects.is_empty() { 0 } else { self.merge_requests.len() / self.projects.len() },
            num_epics_per_group: if self.groups.is_empty() { 0 } else { self.epics.len() / self.groups.len() },
            num_milestones_per_project: if self.projects.is_empty() { 0 } else { self.milestones.len() / self.projects.len() },
            num_branches_per_project: 2,
            num_notes_per_issue: 1,
            num_notes_per_mr: 2,
            num_pipelines_per_project: 3,
            num_stages_per_pipeline: 2,
            num_jobs_per_stage: 3,
            num_runners: 3,
            num_machines_per_runner: 1,
            num_variables_per_pipeline: 1,
            num_vulnerabilities_per_project: 1,
            num_findings_per_vulnerability: 1,
            num_scanners: 2,
            num_identifiers_per_finding: 1,
            num_feedback_per_vulnerability: 0,
            long_description_ratio: 0.0,
            long_description_size_bytes: 0,
        };

        // Export extended entities (branches, descriptions, notes, CI, vulnerabilities)
        crate::gitlab_estimation::extended_entities_generator::export_all_extended_entities(
            &derived_config,
            output_dir,
            1000, // batch size
        )?;

        println!("Successfully exported all GitLab data to Parquet files");
        Ok(())
    }

    fn export_users_to_parquet(&self, output_dir: &str) -> anyhow::Result<()> {
        let file_path = Path::new(output_dir).join(&GITLAB_USER_TABLE.parquet_filename);
        write_nodes_to_parquet_streaming(
            &self.users,
            &GITLAB_USER_TABLE,
            |u| u.id,
            &file_path,
            streaming_batch_rows(&DatasetConfig::default()),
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
            |g| g.group_id,
            &file_path,
            streaming_batch_rows(&DatasetConfig::default()),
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
            streaming_batch_rows(&DatasetConfig::default()),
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
            streaming_batch_rows(&DatasetConfig::default()),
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
            streaming_batch_rows(&DatasetConfig::default()),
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
            streaming_batch_rows(&DatasetConfig::default()),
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
            streaming_batch_rows(&DatasetConfig::default()),
        )?;
        println!(
            "Exported {} milestones to {}",
            self.milestones.len(),
            file_path.display()
        );
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct DatasetConfig {
    pub num_users: usize,
    pub num_groups: usize,
    pub num_projects: usize,
    pub num_issues_per_project: usize,
    pub num_mrs_per_project: usize,
    pub num_epics_per_group: usize,
    pub num_milestones_per_project: usize,

    // New: Branch configuration
    pub num_branches_per_project: usize,

    // New: Notes configuration
    pub num_notes_per_issue: usize,
    pub num_notes_per_mr: usize,

    // New: CI configuration
    pub num_pipelines_per_project: usize,
    pub num_stages_per_pipeline: usize,
    pub num_jobs_per_stage: usize,
    pub num_runners: usize,
    pub num_machines_per_runner: usize,
    pub num_variables_per_pipeline: usize,

    // New: Vulnerability configuration
    pub num_vulnerabilities_per_project: usize,
    pub num_findings_per_vulnerability: usize,
    pub num_scanners: usize,
    pub num_identifiers_per_finding: usize,
    pub num_feedback_per_vulnerability: usize,

    /// Fraction [0.0, 1.0] of rows that should get long descriptions
    pub long_description_ratio: f64,
    /// Approximate size in bytes for long description fields
    pub long_description_size_bytes: usize,
}

impl Default for DatasetConfig {
    fn default() -> Self {
        Self {
            num_users: 500,
            num_groups: 1000,
            num_projects: 200,
            num_issues_per_project: 20,
            num_mrs_per_project: 10,
            num_epics_per_group: 10,
            num_milestones_per_project: 4,
            num_branches_per_project: 3,
            num_notes_per_issue: 20,
            num_notes_per_mr: 20,
            num_pipelines_per_project: 20,
            num_stages_per_pipeline: 6,
            num_jobs_per_stage: 100,
            num_runners: 5,
            num_machines_per_runner: 2,
            num_variables_per_pipeline: 2,
            num_vulnerabilities_per_project: 100,
            num_findings_per_vulnerability: 100,
            num_scanners: 3,
            num_identifiers_per_finding: 1,
            num_feedback_per_vulnerability: 100,
            long_description_ratio: 0.0,
            long_description_size_bytes: 0,
        }
    }
}

impl DatasetConfig {
    pub fn small() -> Self {
        Self {
            num_users: 50,
            num_groups: 5,
            num_projects: 20,
            num_issues_per_project: 10,
            num_mrs_per_project: 5,
            num_epics_per_group: 2,
            num_milestones_per_project: 2,
            num_branches_per_project: 2,
            num_notes_per_issue: 1,
            num_notes_per_mr: 2,
            num_pipelines_per_project: 3,
            num_stages_per_pipeline: 2,
            num_jobs_per_stage: 3,
            num_runners: 3,
            num_machines_per_runner: 1,
            num_variables_per_pipeline: 1,
            num_vulnerabilities_per_project: 1,
            num_findings_per_vulnerability: 1,
            num_scanners: 2,
            num_identifiers_per_finding: 1,
            num_feedback_per_vulnerability: 0,
            long_description_ratio: 0.0,
            long_description_size_bytes: 0,
        }
    }

    pub fn large() -> Self {
        Self {
            num_users: 1000,
            num_groups: 50,
            num_projects: 500,
            num_issues_per_project: 100,
            num_mrs_per_project: 50,
            num_epics_per_group: 20,
            num_milestones_per_project: 10,
            num_branches_per_project: 5,
            num_notes_per_issue: 5,
            num_notes_per_mr: 8,
            num_pipelines_per_project: 20,
            num_stages_per_pipeline: 4,
            num_jobs_per_stage: 6,
            num_runners: 10,
            num_machines_per_runner: 3,
            num_variables_per_pipeline: 3,
            num_vulnerabilities_per_project: 5,
            num_findings_per_vulnerability: 2,
            num_scanners: 5,
            num_identifiers_per_finding: 2,
            num_feedback_per_vulnerability: 2,
            long_description_ratio: 0.0,
            long_description_size_bytes: 0,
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
fn generate_labels() -> Vec<String> {
    let all_labels = vec![
        "bug",
        "feature",
        "enhancement",
        "documentation",
        "help wanted",
        "good first issue",
        "priority::high",
        "priority::medium",
        "priority::low",
        "status::in-progress",
        "status::blocked",
        "frontend",
        "backend",
        "api",
        "security",
        "performance",
        "refactor",
        "testing",
        "ci/cd",
    ];

    let num_labels = (0..4).fake::<usize>();
    let mut labels = Vec::new();
    for _ in 0..num_labels {
        labels.push(all_labels[(0..all_labels.len()).fake::<usize>()].to_string());
    }
    labels.sort();
    labels.dedup();
    labels
}

fn generate_issue_title() -> String {
    let prefixes = [
        "Fix",
        "Add",
        "Update",
        "Remove",
        "Improve",
        "Refactor",
        "Implement",
    ];
    let subjects = [
        "authentication",
        "user interface",
        "database connection",
        "API endpoint",
        "error handling",
        "performance",
        "security",
        "documentation",
        "tests",
    ];

    format!(
        "{} {}",
        prefixes[(0..prefixes.len()).fake::<usize>()],
        subjects[(0..subjects.len()).fake::<usize>()]
    )
}

fn generate_mr_title() -> String {
    let prefixes = [
        "feat:",
        "fix:",
        "docs:",
        "style:",
        "refactor:",
        "test:",
        "chore:",
    ];
    let actions = ["add", "update", "fix", "remove", "improve", "implement"];
    let subjects = [
        "user authentication",
        "API endpoints",
        "database queries",
        "UI components",
        "error handling",
        "test coverage",
        "documentation",
        "performance",
    ];

    format!(
        "{} {} {}",
        prefixes[(0..prefixes.len()).fake::<usize>()],
        actions[(0..actions.len()).fake::<usize>()],
        subjects[(0..subjects.len()).fake::<usize>()]
    )
}

fn generate_branch_name() -> String {
    let types = ["feature", "bugfix", "hotfix", "chore"];
    let subjects = [
        "auth", "ui", "api", "db", "tests", "docs", "perf", "security",
    ];

    format!(
        "{}/{}-{}",
        types[(0..types.len()).fake::<usize>()],
        subjects[(0..subjects.len()).fake::<usize>()],
        (1000..9999).fake::<u32>()
    )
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
        Field::new("source_id", DataType::UInt32, false),
        Field::new("target_id", DataType::UInt32, false),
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
        100_000
    };
    // Increased cap for better throughput (was 50k)
    if rows > 200_000 {
        rows = 200_000;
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
        let group_ids: HashSet<u32> = self.groups.iter().map(|g| g.group_id).collect();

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
            self.groups[idx].group_id
        };

        for &table in GITLAB_RELATIONSHIP_TABLES.iter() {
            for (from, to, rel_kind) in table.from_to_pairs.iter() {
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
                            if gid != 0 && group_ids.contains(&gid) {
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
                                if user_ids.contains(&u1) && project_ids.contains(&project.id) {
                                    from_ids_vec.push(u1);
                                    to_ids_vec.push(project.id);
                                }
                                if user_ids.contains(&u2) && project_ids.contains(&project.id) && u1 != u2 {
                                    from_ids_vec.push(u2);
                                    to_ids_vec.push(project.id);
                                }
                            }
                        }
                    }

                    // Group membership
                    "MEMBER_OF_GROUP" => {
                        if !self.groups.is_empty() {
                            for (idx, user) in self.users.iter().enumerate() {
                                let g1 = self.groups[idx % self.groups.len()].group_id;
                                if group_ids.contains(&g1) {
                                    from_ids_vec.push(user.id);
                                    to_ids_vec.push(g1);
                                }
                                if self.groups.len() > 1 && (idx % 4 == 0) {
                                    let g2 = self.groups[(idx + 13) % self.groups.len()].group_id;
                                    if group_ids.contains(&g2) {
                                        from_ids_vec.push(user.id);
                                        to_ids_vec.push(g2);
                                    }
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
                                if project_ids.contains(&mr.target_project_id) {
                                    from_ids_vec.push(mr.id);
                                    to_ids_vec.push(mr.target_project_id);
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
                                if let Some(author_id) = issue.author_id {
                                if user_ids.contains(&author_id) {
                                    from_ids_vec.push(issue.id);
                                    to_ids_vec.push(author_id);
                                    }
                                }
                            }
                        }
                        ("GitLabMergeRequest", "GitLabUser") => {
                            for mr in &self.merge_requests {
                                if let Some(author_id) = mr.author_id {
                                if user_ids.contains(&author_id) {
                                    from_ids_vec.push(mr.id);
                                    to_ids_vec.push(author_id);
                                    }
                                }
                            }
                        }
                        ("GitLabEpic", "GitLabUser") => {
                            for e in &self.epics {
                                if let Some(author_id) = e.author_id {
                                    if user_ids.contains(&author_id) {
                                        from_ids_vec.push(e.id);
                                        to_ids_vec.push(author_id);
                                    }
                                }
                            }
                        }
                        _ => {}
                    },

                    // Assigned to (issues, MRs) - fields removed from schema
                    "ASSIGNED_TO" => {
                        // assignee_id field no longer exists in GitLabIssue/GitLabMergeRequest
                        // Skip this relationship type
                    },

                    "IN_MILESTONE" => {
                        if let ("GitLabIssue", "GitLabMilestone") = (from.name, to.name) {
                            // ~30% of issues should be in milestones
                            if !self.milestones.is_empty() {
                                // Build project -> Vec<milestone_id> map
                                let mut milestones_by_project: std::collections::HashMap<u32, Vec<u32>> =
                                    std::collections::HashMap::new();
                                for ms in &self.milestones {
                                    milestones_by_project
                                        .entry(ms.project_id)
                                        .or_default()
                                        .push(ms.id);
                                }

                                for (idx, issue) in self.issues.iter().enumerate() {
                                    // Assign roughly 30% of issues to milestones
                                    if idx % 3 == 0 {
                                        if let Some(milestone_pool) = milestones_by_project.get(&issue.project_id) {
                                            if !milestone_pool.is_empty() {
                                                let ms_id = milestone_pool[idx % milestone_pool.len()];
                                                from_ids_vec.push(issue.id);
                                                to_ids_vec.push(ms_id);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    },

                    "IN_EPIC" => {
                        if let ("GitLabIssue", "GitLabEpic") = (from.name, to.name) {
                            // ~20% of issues should belong to epics
                            if !self.epics.is_empty() && !self.projects.is_empty() {
                                // Build group -> Vec<epic_id> map
                                let mut epics_by_group: std::collections::HashMap<u32, Vec<u32>> =
                                    std::collections::HashMap::new();
                                for epic in &self.epics {
                                    epics_by_group
                                        .entry(epic.group_id)
                                        .or_default()
                                        .push(epic.id);
                                }

                                // Build project -> group_id map
                                let mut project_to_group: std::collections::HashMap<u32, u32> =
                                    std::collections::HashMap::new();
                                for project in &self.projects {
                                    let gid = pick_group_for_project(project.id);
                                    if gid != 0 && group_ids.contains(&gid) {
                                        project_to_group.insert(project.id, gid);
                                    }
                                }

                                for (idx, issue) in self.issues.iter().enumerate() {
                                    // Assign roughly 20% of issues to epics
                                    if idx % 5 == 0 {
                                        if let Some(&group_id) = project_to_group.get(&issue.project_id) {
                                            if let Some(epic_pool) = epics_by_group.get(&group_id) {
                                                if !epic_pool.is_empty() {
                                                    let epic_id = epic_pool[idx % epic_pool.len()];
                                                    from_ids_vec.push(issue.id);
                                                    to_ids_vec.push(epic_id);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    },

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
                                    if (mr.state_id == "merged" || mr.state_id == "closed")
                                        && let Some(pool) = issues_by_project.get(&mr.target_project_id)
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
                            // Group issues by project to only relate issues within same project
                            let mut issues_by_project: std::collections::HashMap<u32, Vec<u32>> =
                                std::collections::HashMap::new();
                            for issue in &self.issues {
                                issues_by_project
                                    .entry(issue.project_id)
                                    .or_default()
                                    .push(issue.id);
                            }

                            for (_project_id, issue_ids) in issues_by_project.iter() {
                                // Relate issues in pairs within the same project
                                for chunk in issue_ids.chunks(2) {
                                    if chunk.len() == 2 {
                                        from_ids_vec.push(chunk[0]);
                                        to_ids_vec.push(chunk[1]);
                                    }
                                }
                            }
                        }
                    }
                    "RELATED_TO_MERGE_REQUEST" => {
                        if let ("GitLabMergeRequest", "GitLabMergeRequest") = (from.name, to.name) {
                            // Group MRs by project to only relate MRs within same project
                            let mut mrs_by_project: std::collections::HashMap<u32, Vec<u32>> =
                                std::collections::HashMap::new();
                            for mr in &self.merge_requests {
                                mrs_by_project
                                    .entry(mr.target_project_id)
                                    .or_default()
                                    .push(mr.id);
                            }

                            for (_project_id, mr_ids) in mrs_by_project.iter() {
                                // Relate MRs in pairs within the same project
                                for chunk in mr_ids.chunks(2) {
                                    if chunk.len() == 2 {
                                        from_ids_vec.push(chunk[0]);
                                        to_ids_vec.push(chunk[1]);
                                    }
                                }
                            }
                        }
                    }

                    // Parent-child group hierarchy
                    "PARENT_GROUP" => {
                        if let ("GitLabGroup", "GitLabGroup") = (from.name, to.name) {
                            // Create a hierarchical structure where every 3rd group is a parent
                            // Group 1 is parent of groups 2-3
                            // Group 4 is parent of groups 5-6, etc.
                            if self.groups.len() > 1 {
                                for (idx, group) in self.groups.iter().enumerate() {
                                    let parent_idx = (idx / 3) * 3;
                                    if parent_idx < idx && parent_idx < self.groups.len() {
                                        let parent_id = self.groups[parent_idx].group_id;
                                        if parent_id != group.group_id && group_ids.contains(&parent_id) {
                                            from_ids_vec.push(parent_id);
                                            to_ids_vec.push(group.group_id);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Project belongs to group (reverse of CONTAINS_PROJECT)
                    "PROJECT_TO_GROUP" => {
                        if let ("GitLabProject", "GitLabGroup") = (from.name, to.name) {
                            // One group per project, deterministic assignment
                            for project in &self.projects {
                                let gid = pick_group_for_project(project.id);
                                if gid != 0 && group_ids.contains(&gid) {
                                    from_ids_vec.push(project.id);
                                    to_ids_vec.push(gid);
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
                        streaming_batch_rows(&DatasetConfig::default()),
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
