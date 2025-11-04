use crate::gitlab_estimation::schema::*;
use crate::schema::types::{ArrowBatchConverter, ToArrowBatch};
use chrono::{DateTime, TimeZone, Utc};
use fake::Fake;
use fake::faker::chrono::en::*;
use fake::faker::internet::en::*;
use fake::faker::lorem::en::*;
use parquet::arrow::ArrowWriter;
use rayon::prelude::*;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use super::data_generator::DatasetConfig;

const PARALLEL_CHUNK_SIZE_EXTENDED: usize = 10_000;

// Parquet writer configuration constants (same as main generator)
const PARQUET_IO_BUFFER_SIZE_BYTES: usize = 32 * 1024 * 1024;
const PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES: usize = 8 * 1024 * 1024;
const PARQUET_DICTIONARY_ENABLED: bool = false;
const PARQUET_COMPRESSION: parquet::basic::Compression = parquet::basic::Compression::SNAPPY;

/// Generate branches for all projects
pub fn generate_and_export_branches(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_BRANCH_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabBranch] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_BRANCH_TABLE.to_arrow_schema(), Some(props))?;

    let total_branches = config.num_projects * config.num_branches_per_project;
    let mut branch_id = 1u32;
    let mut buffer: Vec<GitLabBranch> = Vec::with_capacity(batch_rows);

    println!("[GitLabBranch] Writing {} branches...", total_branches);

    let branch_names = vec!["main", "develop", "staging", "production", "feature/new-feature",
                           "bugfix/fix-issue", "hotfix/critical", "release/v1.0"];

    for project_id in 1..=config.num_projects {
        for branch_idx in 0..config.num_branches_per_project {
            let branch_name = if branch_idx == 0 {
                "main".to_string()
            } else if branch_idx < branch_names.len() {
                branch_names[branch_idx].to_string()
            } else {
                format!("feature/branch-{}", branch_idx)
            };

            buffer.push(GitLabBranch {
                id: branch_id,
                project_id: project_id as u32,
                project_full_path: Some(format!("group-{}/project-{}", (project_id % 10) + 1, project_id)),
                name: branch_name,
                head_sha: Some(format!("{:040x}", branch_id * 12345)),
            });

            branch_id += 1;

            if buffer.len() >= batch_rows {
                let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_BRANCH_TABLE, |b| b.id)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                writer.write(&batch)?;
                buffer.clear();
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_BRANCH_TABLE, |b| b.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabBranch] Done. Wrote {} branches to {}", total_branches, path.display());
    Ok(())
}

/// Generate issue descriptions
pub fn generate_and_export_issue_descriptions(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_ISSUE_DESCRIPTION_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabIssueDescription] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_ISSUE_DESCRIPTION_TABLE.to_arrow_schema(), Some(props))?;

    let total_issues = config.num_projects * config.num_issues_per_project;
    let mut buffer: Vec<GitLabIssueDescription> = Vec::with_capacity(batch_rows);

    println!("[GitLabIssueDescription] Writing {} issue descriptions...", total_issues);

    let mut issue_id = 1u32;
    for _project_id in 1..=config.num_projects {
        for _issue_idx in 0..config.num_issues_per_project {
            buffer.push(GitLabIssueDescription {
                issue_id,
                description: Some(Sentence(10..30).fake()),
                updated_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string(),
            });

            issue_id += 1;

            if buffer.len() >= batch_rows {
                let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_ISSUE_DESCRIPTION_TABLE, |d| d.issue_id)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                writer.write(&batch)?;
                buffer.clear();
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_ISSUE_DESCRIPTION_TABLE, |d| d.issue_id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabIssueDescription] Done. Wrote {} descriptions to {}", total_issues, path.display());
    Ok(())
}

/// Generate MR descriptions
pub fn generate_and_export_mr_descriptions(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_MR_DESCRIPTION_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabMRDescription] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_MR_DESCRIPTION_TABLE.to_arrow_schema(), Some(props))?;

    let total_mrs = config.num_projects * config.num_mrs_per_project;
    let mut buffer: Vec<GitLabMRDescription> = Vec::with_capacity(batch_rows);

    println!("[GitLabMRDescription] Writing {} MR descriptions...", total_mrs);

    let mut mr_id = 1u32;
    for _project_id in 1..=config.num_projects {
        for _mr_idx in 0..config.num_mrs_per_project {
            buffer.push(GitLabMRDescription {
                merge_request_id: mr_id,
                description: Some(Sentence(10..30).fake()),
                updated_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string(),
            });

            mr_id += 1;

            if buffer.len() >= batch_rows {
                let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_MR_DESCRIPTION_TABLE, |d| d.merge_request_id)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                writer.write(&batch)?;
                buffer.clear();
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_MR_DESCRIPTION_TABLE, |d| d.merge_request_id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabMRDescription] Done. Wrote {} descriptions to {}", total_mrs, path.display());
    Ok(())
}

/// Generate epic descriptions
pub fn generate_and_export_epic_descriptions(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_EPIC_DESCRIPTION_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabEpicDescription] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_EPIC_DESCRIPTION_TABLE.to_arrow_schema(), Some(props))?;

    let total_epics = config.num_groups * config.num_epics_per_group;
    let mut buffer: Vec<GitLabEpicDescription> = Vec::with_capacity(batch_rows);

    println!("[GitLabEpicDescription] Writing {} epic descriptions...", total_epics);

    let mut epic_id = 1u32;
    for _group_id in 1..=config.num_groups {
        for _epic_idx in 0..config.num_epics_per_group {
            buffer.push(GitLabEpicDescription {
                epic_id,
                description: Some(Sentence(10..30).fake()),
                updated_at: DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string(),
            });

            epic_id += 1;

            if buffer.len() >= batch_rows {
                let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_EPIC_DESCRIPTION_TABLE, |d| d.epic_id)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                writer.write(&batch)?;
                buffer.clear();
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_EPIC_DESCRIPTION_TABLE, |d| d.epic_id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabEpicDescription] Done. Wrote {} descriptions to {}", total_epics, path.display());
    Ok(())
}

/// Generate issue notes (optimized with pre-generated pools)
pub fn generate_and_export_issue_notes_optimized(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
    sentences: &[String],
    date_pool: &[String],
) -> anyhow::Result<()> {
    let total_issues = config.num_projects * config.num_issues_per_project;
    let total_notes = total_issues * config.num_notes_per_issue;
    
    const MAX_PARQUET_ROW_GROUPS: usize = 32767;
    let min_batch_for_limit = if total_notes == 0 {
        1
    } else {
        ((total_notes as f64) / (MAX_PARQUET_ROW_GROUPS as f64)).ceil() as usize
    };
    let effective_batch_rows = min_batch_for_limit.max(batch_rows);
    
    let path = Path::new(output_dir).join(GITLAB_ISSUE_NOTE_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabIssueNote] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(effective_batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_ISSUE_NOTE_TABLE.to_arrow_schema(), Some(props))?;

    println!("[GitLabIssueNote] Writing {} issue notes...", total_notes);

    const POOL_SIZE: usize = 10_000;
    let note_chunks: Vec<Vec<GitLabIssueNote>> = (1..=config.num_projects)
        .collect::<Vec<_>>()
        .par_chunks(100.max(PARALLEL_CHUNK_SIZE_EXTENDED / config.num_issues_per_project.max(1)))
        .map(|project_chunk| {
            let mut notes = Vec::new();
            for &project_id in project_chunk {
                let base_issue_id = ((project_id - 1) * config.num_issues_per_project + 1) as u32;
                for issue_idx in 0..config.num_issues_per_project {
                    let issue_id = base_issue_id + issue_idx as u32;
                    let base_note_id = ((issue_id - 1) * config.num_notes_per_issue as u32 + 1) as u32;
                    for note_idx in 0..config.num_notes_per_issue {
                        let note_id = base_note_id + note_idx as u32;
                        let idx = ((project_id * config.num_issues_per_project * config.num_notes_per_issue + issue_idx * config.num_notes_per_issue + note_idx) % POOL_SIZE) as usize;
                        notes.push(GitLabIssueNote {
                            id: note_id,
                            note: Some(sentences[idx % sentences.len()].clone()),
                            noteable_id: issue_id,
                            author_id: Some(((project_id + issue_idx + note_idx) % config.num_users + 1) as u32),
                            system: (project_id + issue_idx + note_idx) % 100 < 20,
                            internal: (project_id + issue_idx + note_idx) % 100 < 10,
                            created_at: date_pool[idx % date_pool.len()].clone(),
                            updated_at: date_pool[(idx + 1) % date_pool.len()].clone(),
                        });
                    }
                }
            }
            notes
        })
        .collect();

    let mut buffer: Vec<GitLabIssueNote> = Vec::with_capacity(effective_batch_rows);
    let mut written = 0usize;
    for chunk in note_chunks {
        for note in chunk {
            buffer.push(note);
            if buffer.len() >= effective_batch_rows {
                let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_ISSUE_NOTE_TABLE, |n| n.id)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                writer.write(&batch)?;
                written += buffer.len();
                if written % 1_000_000 == 0 {
                    println!("[GitLabIssueNote] Progress: {}/{} notes written", written, total_notes);
                }
                buffer.clear();
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_ISSUE_NOTE_TABLE, |n| n.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
        written += buffer.len();
    }

    writer.close()?;
    println!("[GitLabIssueNote] Done. Wrote {} notes to {}", written, path.display());
    Ok(())
}

/// Generate issue notes (legacy - kept for compatibility)
pub fn generate_and_export_issue_notes(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let sentences: Vec<String> = (0..10_000).into_par_iter().map(|_| Sentence(5..15).fake()).collect();
    let date_pool: Vec<String> = (0..1000).into_par_iter().map(|_| {
        DateTimeBetween(
            Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
        ).fake::<DateTime<Utc>>().to_string()
    }).collect();
    generate_and_export_issue_notes_optimized(config, output_dir, batch_rows, &sentences, &date_pool)
}

/// Generate MR notes (optimized with pre-generated pools)
pub fn generate_and_export_mr_notes_optimized(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
    sentences: &[String],
    date_pool: &[String],
) -> anyhow::Result<()> {
    let total_mrs = config.num_projects * config.num_mrs_per_project;
    let total_notes = total_mrs * config.num_notes_per_mr;
    
    const MAX_PARQUET_ROW_GROUPS: usize = 32767;
    let min_batch_for_limit = if total_notes == 0 {
        1
    } else {
        ((total_notes as f64) / (MAX_PARQUET_ROW_GROUPS as f64)).ceil() as usize
    };
    let effective_batch_rows = min_batch_for_limit.max(batch_rows);
    
    let path = Path::new(output_dir).join(GITLAB_MR_NOTE_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabMRNote] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(effective_batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_MR_NOTE_TABLE.to_arrow_schema(), Some(props))?;

    println!("[GitLabMRNote] Writing {} MR notes...", total_notes);

    const POOL_SIZE: usize = 10_000;
    let note_chunks: Vec<Vec<GitLabMRNote>> = (1..=config.num_projects)
        .collect::<Vec<_>>()
        .par_chunks(100.max(PARALLEL_CHUNK_SIZE_EXTENDED / config.num_mrs_per_project.max(1)))
        .map(|project_chunk| {
            let mut notes = Vec::new();
            for &project_id in project_chunk {
                let base_mr_id = ((project_id - 1) * config.num_mrs_per_project + 1) as u32;
                for mr_idx in 0..config.num_mrs_per_project {
                    let mr_id = base_mr_id + mr_idx as u32;
                    let base_note_id = ((mr_id - 1) * config.num_notes_per_mr as u32 + 1) as u32;
                    for note_idx in 0..config.num_notes_per_mr {
                        let note_id = base_note_id + note_idx as u32;
                        let idx = ((project_id * config.num_mrs_per_project * config.num_notes_per_mr + mr_idx * config.num_notes_per_mr + note_idx) % POOL_SIZE) as usize;
                        notes.push(GitLabMRNote {
                            id: note_id,
                            note: Some(sentences[idx % sentences.len()].clone()),
                            noteable_id: mr_id,
                            author_id: Some(((project_id + mr_idx + note_idx) % config.num_users + 1) as u32),
                            system: (project_id + mr_idx + note_idx) % 100 < 20,
                            internal: (project_id + mr_idx + note_idx) % 100 < 10,
                            created_at: date_pool[idx % date_pool.len()].clone(),
                            updated_at: date_pool[(idx + 1) % date_pool.len()].clone(),
                        });
                    }
                }
            }
            notes
        })
        .collect();

    let mut buffer: Vec<GitLabMRNote> = Vec::with_capacity(effective_batch_rows);
    let mut written = 0usize;
    for chunk in note_chunks {
        for note in chunk {
            buffer.push(note);
            if buffer.len() >= effective_batch_rows {
                let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_MR_NOTE_TABLE, |n| n.id)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                writer.write(&batch)?;
                written += buffer.len();
                if written % 1_000_000 == 0 {
                    println!("[GitLabMRNote] Progress: {}/{} notes written", written, total_notes);
                }
                buffer.clear();
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_MR_NOTE_TABLE, |n| n.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
        written += buffer.len();
    }

    writer.close()?;
    println!("[GitLabMRNote] Done. Wrote {} notes to {}", written, path.display());
    Ok(())
}

/// Generate MR notes (legacy - kept for compatibility)
pub fn generate_and_export_mr_notes(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let sentences: Vec<String> = (0..10_000).into_par_iter().map(|_| Sentence(5..15).fake()).collect();
    let date_pool: Vec<String> = (0..1000).into_par_iter().map(|_| {
        DateTimeBetween(
            Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
        ).fake::<DateTime<Utc>>().to_string()
    }).collect();
    generate_and_export_mr_notes_optimized(config, output_dir, batch_rows, &sentences, &date_pool)
}

/// Generate CI runners
pub fn generate_and_export_ci_runners(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_CI_RUNNER_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabCIRunner] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_CI_RUNNER_TABLE.to_arrow_schema(), Some(props))?;

    let mut buffer: Vec<GitLabCIRunner> = Vec::with_capacity(batch_rows);

    println!("[GitLabCIRunner] Writing {} CI runners...", config.num_runners);

    let runner_types = vec!["instance_type", "group_type", "project_type"];
    let access_levels = vec!["not_protected", "ref_protected"];

    for runner_id in 1..=config.num_runners {
        buffer.push(GitLabCIRunner {
            id: runner_id as u32,
            runner_type: Some(runner_types[(0..runner_types.len()).fake::<usize>()].to_string()),
            access_level: Some(access_levels[(0..access_levels.len()).fake::<usize>()].to_string()),
            creation_state: Some("finished".to_string()),
            registration_type: Some("authenticated_user".to_string()),
            active: Some(true),
            run_untagged: Some((0..2).fake::<u8>() == 1),
            locked: Some(false),
            name: Some(format!("runner-{}", runner_id)),
            description: Some(format!("GitLab Runner {}", runner_id)),
            maintainer_note: None,
            maximum_timeout: Some(3600),
            creator_id: Some((((runner_id as u32 - 1) % config.num_users as u32) + 1)),
            organization_id: Some(1),
            created_at: Some(DateTimeBetween(
                Utc.with_ymd_and_hms(2023, 1, 1, 0, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
            ).fake::<DateTime<Utc>>().to_string()),
            updated_at: Some(DateTimeBetween(
                Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
            ).fake::<DateTime<Utc>>().to_string()),
            contacted_at: Some(DateTimeBetween(
                Utc.with_ymd_and_hms(2024, 11, 1, 0, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
            ).fake::<DateTime<Utc>>().to_string()),
            token_expires_at: None,
        });

        if buffer.len() >= batch_rows {
            let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_RUNNER_TABLE, |r| r.id)
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            writer.write(&batch)?;
            buffer.clear();
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_RUNNER_TABLE, |r| r.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabCIRunner] Done. Wrote {} runners to {}", config.num_runners, path.display());
    Ok(())
}

/// Generate CI runner machines
pub fn generate_and_export_ci_runner_machines(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_CI_RUNNER_MACHINE_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabCIRunnerMachine] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_CI_RUNNER_MACHINE_TABLE.to_arrow_schema(), Some(props))?;

    let total_machines = config.num_runners * config.num_machines_per_runner;
    let mut buffer: Vec<GitLabCIRunnerMachine> = Vec::with_capacity(batch_rows);

    println!("[GitLabCIRunnerMachine] Writing {} runner machines...", total_machines);

    let platforms = vec!["linux", "windows", "macos"];
    let architectures = vec!["amd64", "arm64", "386"];
    let executor_types = vec!["docker", "shell", "kubernetes"];

    let mut machine_id = 1u32;
    for runner_id in 1..=config.num_runners {
        for machine_idx in 0..config.num_machines_per_runner {
            buffer.push(GitLabCIRunnerMachine {
                id: machine_id,
                runner_id: runner_id as u32,
                runner_type: Some("instance_type".to_string()),
                executor_type: Some(executor_types[(0..executor_types.len()).fake::<usize>()].to_string()),
                creation_state: Some("finished".to_string()),
                system_xid: format!("s_{}_{}", runner_id, machine_idx),
                platform: Some(platforms[(0..platforms.len()).fake::<usize>()].to_string()),
                architecture: Some(architectures[(0..architectures.len()).fake::<usize>()].to_string()),
                revision: Some(format!("16.7.{}", (0..10).fake::<u32>())),
                ip_address: Some(IPv4().fake::<String>()),
                version: Some(format!("16.7.{}", (0..10).fake::<u32>())),
                created_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2023, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()),
                updated_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()),
                contacted_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 11, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()),
                organization_id: Some(1),
            });

            machine_id += 1;

            if buffer.len() >= batch_rows {
                let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_RUNNER_MACHINE_TABLE, |m| m.id)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                writer.write(&batch)?;
                buffer.clear();
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_RUNNER_MACHINE_TABLE, |m| m.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabCIRunnerMachine] Done. Wrote {} machines to {}", total_machines, path.display());
    Ok(())
}

/// Generate CI pipelines for all projects
pub fn generate_and_export_ci_pipelines(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_CI_PIPELINE_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabCIPipeline] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_CI_PIPELINE_TABLE.to_arrow_schema(), Some(props))?;

    let total_pipelines = config.num_projects * config.num_pipelines_per_project;
    let mut buffer: Vec<GitLabCIPipeline> = Vec::with_capacity(batch_rows);

    println!("[GitLabCIPipeline] Writing {} CI pipelines...", total_pipelines);

    let statuses = vec!["success", "failed", "canceled", "running", "pending", "skipped"];
    let sources = vec!["push", "web", "trigger", "schedule", "api", "merge_request_event"];

    let mut pipeline_id = 1u32;
    for project_id in 1..=config.num_projects {
        for iid in 1..=config.num_pipelines_per_project {
            let status = statuses[(0..statuses.len()).fake::<usize>()];
            let created = DateTimeBetween(
                Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
            ).fake::<DateTime<Utc>>();

            buffer.push(GitLabCIPipeline {
                id: pipeline_id,
                partition_id: 100,
                project_id: project_id as u32,
                project_full_path: Some(format!("group-{}/project-{}", (project_id % 10) + 1, project_id)),
                status: Some(status.to_string()),
                source: Some(sources[(0..sources.len()).fake::<usize>()].to_string()),
                config_source: Some("repository_source".to_string()),
                user_id: Some((((pipeline_id - 1) % config.num_users as u32) + 1)),
                ref_name: Some("main".to_string()),
                sha: Some(format!("{:040x}", pipeline_id * 54321)),
                before_sha: Some(format!("{:040x}", (pipeline_id - 1) * 54321)),
                duration: if status == "running" || status == "pending" { None } else { Some((30..3600).fake()) },
                tag: Some(false),
                yaml_errors: None,
                started_at: Some(created.to_string()),
                finished_at: if status == "running" || status == "pending" { None } else { Some((created + chrono::Duration::seconds((30..3600).fake())).to_string()) },
                created_at: Some(created.to_string()),
                updated_at: Some(created.to_string()),
                iid: Some(iid as u32),
                merge_request_id: if (pipeline_id % 10) < 3 { Some((((pipeline_id - 1) % (config.num_projects * config.num_mrs_per_project) as u32) + 1)) } else { None },
                pipeline_schedule_id: None,
                metadata_name: None,
                auto_cancel_on_new_commit: Some("conservative".to_string()),
                auto_cancel_on_job_failure: Some("none".to_string()),
            });

            pipeline_id += 1;

            if buffer.len() >= batch_rows {
                let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_PIPELINE_TABLE, |p| p.id)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                writer.write(&batch)?;
                buffer.clear();
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_PIPELINE_TABLE, |p| p.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabCIPipeline] Done. Wrote {} pipelines to {}", total_pipelines, path.display());
    Ok(())
}

/// Generate CI stages
pub fn generate_and_export_ci_stages(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_CI_STAGE_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabCIStage] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_CI_STAGE_TABLE.to_arrow_schema(), Some(props))?;

    let total_pipelines = config.num_projects * config.num_pipelines_per_project;
    let total_stages = total_pipelines * config.num_stages_per_pipeline;
    let mut buffer: Vec<GitLabCIStage> = Vec::with_capacity(batch_rows);

    println!("[GitLabCIStage] Writing {} CI stages...", total_stages);

    let stage_names = vec!["build", "test", "deploy", "review", "cleanup"];
    let statuses = vec!["success", "failed", "canceled", "running", "pending", "skipped"];

    let mut stage_id = 1u32;
    let mut pipeline_id = 1u32;
    for project_id in 1..=config.num_projects {
        for _ in 0..config.num_pipelines_per_project {
            for position in 0..config.num_stages_per_pipeline {
                buffer.push(GitLabCIStage {
                    id: stage_id,
                    partition_id: 100,
                    pipeline_id,
                    pipeline_partition_id: 100,
                    project_id: project_id as u32,
                    name: Some(stage_names[position.min(stage_names.len() - 1)].to_string()),
                    status: Some(statuses[(0..statuses.len()).fake::<usize>()].to_string()),
                    position: Some(position as u32),
                    created_at: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                    updated_at: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                });

                stage_id += 1;

                if buffer.len() >= batch_rows {
                    let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_STAGE_TABLE, |s| s.id)
                        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                    writer.write(&batch)?;
                    buffer.clear();
                }
            }
            pipeline_id += 1;
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_STAGE_TABLE, |s| s.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabCIStage] Done. Wrote {} stages to {}", total_stages, path.display());
    Ok(())
}

/// Generate CI jobs
pub fn generate_and_export_ci_jobs(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_CI_JOB_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabCIJob] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_CI_JOB_TABLE.to_arrow_schema(), Some(props))?;

    let total_pipelines = config.num_projects * config.num_pipelines_per_project;
    let total_stages = total_pipelines * config.num_stages_per_pipeline;
    let total_jobs = total_stages * config.num_jobs_per_stage;
    let mut buffer: Vec<GitLabCIJob> = Vec::with_capacity(batch_rows);

    println!("[GitLabCIJob] Writing {} CI jobs...", total_jobs);

    let job_names = vec!["compile", "unit-test", "integration-test", "lint", "security-scan",
                         "build-image", "deploy-staging", "deploy-production"];
    let statuses = vec!["success", "failed", "canceled", "running", "pending", "skipped"];
    let failure_reasons = vec!["script_failure", "runner_system_failure", "stuck_or_timeout_failure", "job_execution_timeout"];

    let mut job_id = 1u32;
    let mut stage_id = 1u32;
    let mut pipeline_id = 1u32;
    for project_id in 1..=config.num_projects {
        for _ in 0..config.num_pipelines_per_project {
            for _ in 0..config.num_stages_per_pipeline {
                for job_idx in 0..config.num_jobs_per_stage {
                    let status = statuses[(0..statuses.len()).fake::<usize>()];
                    let created = DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>();

                    buffer.push(GitLabCIJob {
                        id: job_id,
                        partition_id: 100,
                        pipeline_id,
                        pipeline_partition_id: 100,
                        stage_id: Some(stage_id),
                        stage_partition_id: Some(100),
                        project_id: project_id as u32,
                        project_full_path: Some(format!("group-{}/project-{}", (project_id % 10) + 1, project_id)),
                        name: Some(job_names[job_idx.min(job_names.len() - 1)].to_string()),
                        status: Some(status.to_string()),
                        allow_failure: Some((0..100).fake::<u8>() < 20),
                        execution_condition: Some("on_success".to_string()),
                        queued_at: Some(created.to_string()),
                        started_at: if status != "pending" { Some((created + chrono::Duration::seconds((1..60).fake())).to_string()) } else { None },
                        finished_at: if status != "running" && status != "pending" { Some((created + chrono::Duration::seconds((60..600).fake())).to_string()) } else { None },
                        erased_at: None,
                        retried: Some((0..100).fake::<u8>() < 10),
                        failure_reason: if status == "failed" { Some(failure_reasons[(0..failure_reasons.len()).fake::<usize>()].to_string()) } else { None },
                        scheduled_at: None,
                        user_id: Some((((job_id - 1) % config.num_users as u32) + 1)),
                        runner_id: if status != "pending" {
                            Some((((job_id - 1) % config.num_runners as u32) + 1))
                        } else {
                            None
                        },
                        auto_canceled_by_id: None,
                    });

                    job_id += 1;

                    if buffer.len() >= batch_rows {
                        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_JOB_TABLE, |j| j.id)
                            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                        writer.write(&batch)?;
                        buffer.clear();
                    }
                }
                stage_id += 1;
            }
            pipeline_id += 1;
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_JOB_TABLE, |j| j.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabCIJob] Done. Wrote {} jobs to {}", total_jobs, path.display());
    Ok(())
}

/// Generate CI pipeline variables
pub fn generate_and_export_ci_pipeline_variables(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_CI_PIPELINE_VARIABLE_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabCIPipelineVariable] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_CI_PIPELINE_VARIABLE_TABLE.to_arrow_schema(), Some(props))?;

    let total_pipelines = config.num_projects * config.num_pipelines_per_project;
    let total_variables = total_pipelines * config.num_variables_per_pipeline;
    let mut buffer: Vec<GitLabCIPipelineVariable> = Vec::with_capacity(batch_rows);

    println!("[GitLabCIPipelineVariable] Writing {} pipeline variables...", total_variables);

    let var_keys = vec!["CI_ENVIRONMENT", "DEPLOY_ENV", "BUILD_NUMBER", "VERSION", "API_KEY"];

    let mut variable_id = 1u32;
    let mut pipeline_id = 1u32;
    for project_id in 1..=config.num_projects {
        for _ in 0..config.num_pipelines_per_project {
            for var_idx in 0..config.num_variables_per_pipeline {
                buffer.push(GitLabCIPipelineVariable {
                    id: variable_id,
                    pipeline_id,
                    pipeline_partition_id: 100,
                    project_id: project_id as u32,
                    key: var_keys[var_idx.min(var_keys.len() - 1)].to_string(),
                    value: Some(format!("value-{}", variable_id)),
                    raw: Some((0..2).fake::<u8>() == 1),
                    variable_type: Some("env_var".to_string()),
                });

                variable_id += 1;

                if buffer.len() >= batch_rows {
                    let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_PIPELINE_VARIABLE_TABLE, |v| v.id)
                        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                    writer.write(&batch)?;
                    buffer.clear();
                }
            }
            pipeline_id += 1;
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_CI_PIPELINE_VARIABLE_TABLE, |v| v.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabCIPipelineVariable] Done. Wrote {} variables to {}", total_variables, path.display());
    Ok(())
}
/// Generate vulnerability scanners
pub fn generate_and_export_vulnerability_scanners(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_VULNERABILITY_SCANNER_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabVulnerabilityScanner] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_VULNERABILITY_SCANNER_TABLE.to_arrow_schema(), Some(props))?;

    let mut buffer: Vec<GitLabVulnerabilityScanner> = Vec::with_capacity(batch_rows);

    println!("[GitLabVulnerabilityScanner] Writing {} scanners...", config.num_scanners);

    let scanner_names = vec!["GitLab SAST", "GitLab Dependency Scanning", "GitLab Container Scanning", "Trivy", "Semgrep"];
    let vendors = vec!["GitLab", "Aqua Security", "Semgrep Inc"];

    let mut scanner_id = 1u32;
    for project_id in 1..=config.num_scanners.min(config.num_projects) {
        buffer.push(GitLabVulnerabilityScanner {
            id: scanner_id,
            project_id: project_id as u32,
            external_id: format!("scanner-{}", scanner_id),
            name: scanner_names[((scanner_id - 1) as usize) % scanner_names.len()].to_string(),
            vendor: Some(vendors[((scanner_id - 1) as usize) % vendors.len()].to_string()),
            created_at: Some(DateTimeBetween(
                Utc.with_ymd_and_hms(2023, 1, 1, 0, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
            ).fake::<DateTime<Utc>>().to_string()),
            updated_at: Some(DateTimeBetween(
                Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
            ).fake::<DateTime<Utc>>().to_string()),
        });

        scanner_id += 1;

        if buffer.len() >= batch_rows {
            let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_SCANNER_TABLE, |s| s.id)
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            writer.write(&batch)?;
            buffer.clear();
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_SCANNER_TABLE, |s| s.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabVulnerabilityScanner] Done. Wrote {} scanners to {}", config.num_scanners, path.display());
    Ok(())
}

/// Generate vulnerabilities
pub fn generate_and_export_vulnerabilities(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_VULNERABILITY_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabVulnerability] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_VULNERABILITY_TABLE.to_arrow_schema(), Some(props))?;

    let total_vulns = config.num_projects * config.num_vulnerabilities_per_project;
    let mut buffer: Vec<GitLabVulnerability> = Vec::with_capacity(batch_rows);

    println!("[GitLabVulnerability] Writing {} vulnerabilities...", total_vulns);

    let severities = vec!["critical", "high", "medium", "low", "info", "unknown"];
    let states = vec!["detected", "confirmed", "dismissed", "resolved"];
    let report_types = vec!["sast", "dependency_scanning", "container_scanning", "dast", "secret_detection"];

    let mut vuln_id = 1u32;
    for project_id in 1..=config.num_projects {
        for _ in 0..config.num_vulnerabilities_per_project {
            let state = states[(0..states.len()).fake::<usize>()];
            buffer.push(GitLabVulnerability {
                id: vuln_id,
                project_id: project_id as u32,
                title: Some(format!("Security vulnerability {}", vuln_id)),
                severity: Some(severities[(0..severities.len()).fake::<usize>()].to_string()),
                state: Some(state.to_string()),
                report_type: Some(report_types[(0..report_types.len()).fake::<usize>()].to_string()),
                author_id: Some((((vuln_id - 1) % config.num_users as u32) + 1)),
                resolved_by_id: if state == "resolved" { Some((((vuln_id - 1) % config.num_users as u32) + 1)) } else { None },
                confirmed_by_id: if state == "confirmed" { Some((((vuln_id - 1) % config.num_users as u32) + 1)) } else { None },
                dismissed_by_id: if state == "dismissed" { Some((((vuln_id - 1) % config.num_users as u32) + 1)) } else { None },
                finding_id: Some(vuln_id),
                severity_overridden: Some(false),
                resolved_on_default_branch: Some(state == "resolved"),
                present_on_default_branch: Some(state == "detected" || state == "confirmed"),
                auto_resolved: Some(false),
                created_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()),
                updated_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()),
                detected_at: Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()),
                resolved_at: if state == "resolved" { Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()) } else { None },
                dismissed_at: if state == "dismissed" { Some(DateTimeBetween(
                    Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                ).fake::<DateTime<Utc>>().to_string()) } else { None },
            });

            vuln_id += 1;

            if buffer.len() >= batch_rows {
                let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_TABLE, |v| v.id)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                writer.write(&batch)?;
                buffer.clear();
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_TABLE, |v| v.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabVulnerability] Done. Wrote {} vulnerabilities to {}", total_vulns, path.display());
    Ok(())
}

/// Wrapper function to export all extended entities
pub fn export_all_extended_entities(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    println!("\n=== Generating Extended Entities ===\n");
    
    println!("Pre-generating string pools for extended entities...");
    const POOL_SIZE: usize = 10_000;
    let sentences: Vec<String> = (0..POOL_SIZE).into_par_iter().map(|_| Sentence(5..15).fake()).collect();
    let date_pool_2024: Vec<String> = (0..1000).into_par_iter().map(|_| {
        DateTimeBetween(
            Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
        ).fake::<DateTime<Utc>>().to_string()
    }).collect();
    println!("Pool generation complete.\n");
    
    // Generate branches
    println!("[1/15] Generating branches...");
    generate_and_export_branches(config, output_dir, batch_rows)?;
    
    // Generate descriptions
    println!("[2/15] Generating issue descriptions...");
    generate_and_export_issue_descriptions(config, output_dir, batch_rows)?;
    println!("[3/15] Generating MR descriptions...");
    generate_and_export_mr_descriptions(config, output_dir, batch_rows)?;
    println!("[4/15] Generating epic descriptions...");
    generate_and_export_epic_descriptions(config, output_dir, batch_rows)?;
    
    // Generate notes (optimized with pools)
    println!("[5/15] Generating issue notes...");
    generate_and_export_issue_notes_optimized(config, output_dir, batch_rows, &sentences, &date_pool_2024)?;
    println!("[6/15] Generating MR notes...");
    generate_and_export_mr_notes_optimized(config, output_dir, batch_rows, &sentences, &date_pool_2024)?;
    
    // Generate CI entities
    println!("[7/15] Generating CI runners...");
    generate_and_export_ci_runners(config, output_dir, batch_rows)?;
    println!("[8/15] Generating CI runner machines...");
    generate_and_export_ci_runner_machines(config, output_dir, batch_rows)?;
    println!("[9/15] Generating CI pipelines...");
    generate_and_export_ci_pipelines(config, output_dir, batch_rows)?;
    println!("[10/15] Generating CI stages...");
    generate_and_export_ci_stages(config, output_dir, batch_rows)?;
    println!("[11/15] Generating CI jobs...");
    generate_and_export_ci_jobs(config, output_dir, batch_rows)?;
    println!("[12/15] Generating CI pipeline variables...");
    generate_and_export_ci_pipeline_variables(config, output_dir, batch_rows)?;
    
    // Generate vulnerability entities
    println!("[13/15] Generating vulnerability scanners...");
    generate_and_export_vulnerability_scanners(config, output_dir, batch_rows)?;
    println!("[14/15] Generating vulnerabilities...");
    generate_and_export_vulnerabilities(config, output_dir, batch_rows)?;
    generate_and_export_vulnerability_findings_wrapper(config, output_dir, batch_rows)?;
    generate_and_export_vulnerability_identifiers_wrapper(config, output_dir, batch_rows)?;
    generate_and_export_vulnerability_feedback_wrapper(config, output_dir, batch_rows)?;

    // Generate all extended entity relationships
    println!("[15/15] Generating extended entity relationships...");
    export_extended_relationships(config, output_dir)?;

    println!("\n=== Extended Entities Generation Complete ===\n");
    Ok(())
}

/// Generate vulnerability findings (not yet added to export_all_extended_entities)
pub fn generate_and_export_vulnerability_findings_wrapper(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_VULNERABILITY_FINDING_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabVulnerabilityFinding] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_VULNERABILITY_FINDING_TABLE.to_arrow_schema(), Some(props))?;

    let total_vulns = config.num_projects * config.num_vulnerabilities_per_project;
    let total_findings = total_vulns * config.num_findings_per_vulnerability;
    let mut buffer: Vec<GitLabVulnerabilityFinding> = Vec::with_capacity(batch_rows);

    println!("[GitLabVulnerabilityFinding] Writing {} findings...", total_findings);

    let severities = vec!["critical", "high", "medium", "low", "info", "unknown"];
    let report_types = vec!["sast", "dependency_scanning", "container_scanning", "dast", "secret_detection"];
    let detection_methods = vec!["generic_analyzer", "specific_analyzer", "signature_match"];

    let mut finding_id = 1u32;
    let mut vuln_id = 1u32;
    for project_id in 1..=config.num_projects {
        for _ in 0..config.num_vulnerabilities_per_project {
            for _ in 0..config.num_findings_per_vulnerability {
                buffer.push(GitLabVulnerabilityFinding {
                    id: finding_id,
                    project_id: project_id as u32,
                    vulnerability_id: Some(vuln_id),
                    scanner_id: Some((((finding_id - 1) % config.num_scanners.min(config.num_projects) as u32) + 1)),
                    primary_identifier_id: Some((((finding_id - 1) % 100) + 1)),
                    severity: Some(severities[(0..severities.len()).fake::<usize>()].to_string()),
                    report_type: Some(report_types[(0..report_types.len()).fake::<usize>()].to_string()),
                    detection_method: Some(detection_methods[(0..detection_methods.len()).fake::<usize>()].to_string()),
                    uuid: Some(format!("{:032x}", finding_id * 999)),
                    name: Some(format!("Finding: Security issue {}", finding_id)),
                    description: Some(Sentence(10..20).fake()),
                    solution: Some(Sentence(5..10).fake()),
                    cve: if (0..100).fake::<u8>() < 30 { Some(format!("CVE-2024-{}", (10000..99999).fake::<u32>())) } else { None },
                    initial_pipeline_id: Some((((finding_id - 1) % (config.num_projects * config.num_pipelines_per_project) as u32) + 1)),
                    latest_pipeline_id: Some((((finding_id - 1) % (config.num_projects * config.num_pipelines_per_project) as u32) + 1)),
                    created_at: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                    updated_at: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                    detected_at: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                });

                finding_id += 1;

                if buffer.len() >= batch_rows {
                    let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_FINDING_TABLE, |f| f.id)
                        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                    writer.write(&batch)?;
                    buffer.clear();
                }
            }
            vuln_id += 1;
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_FINDING_TABLE, |f| f.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabVulnerabilityFinding] Done. Wrote {} findings to {}", total_findings, path.display());
    Ok(())
}

/// Generate vulnerability identifiers
pub fn generate_and_export_vulnerability_identifiers_wrapper(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_VULNERABILITY_IDENTIFIER_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabVulnerabilityIdentifier] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_VULNERABILITY_IDENTIFIER_TABLE.to_arrow_schema(), Some(props))?;

    let total_vulns = config.num_projects * config.num_vulnerabilities_per_project;
    let total_findings = total_vulns * config.num_findings_per_vulnerability;
    let total_identifiers = total_findings * config.num_identifiers_per_finding;
    let mut buffer: Vec<GitLabVulnerabilityIdentifier> = Vec::with_capacity(batch_rows);

    println!("[GitLabVulnerabilityIdentifier] Writing {} identifiers...", total_identifiers);

    let identifier_types = vec!["cve", "cwe", "wasc", "owasp"];

    let mut identifier_id = 1u32;
    for project_id in 1..=config.num_projects {
        for _ in 0..(config.num_vulnerabilities_per_project * config.num_findings_per_vulnerability) {
            for _ in 0..config.num_identifiers_per_finding {
                let id_type = identifier_types[(0..identifier_types.len()).fake::<usize>()];
                buffer.push(GitLabVulnerabilityIdentifier {
                    id: identifier_id,
                    project_id: project_id as u32,
                    external_type: id_type.to_string(),
                    external_id: match id_type {
                        "cve" => format!("CVE-2024-{}", (10000..99999).fake::<u32>()),
                        "cwe" => format!("CWE-{}", (1..1000).fake::<u32>()),
                        "wasc" => format!("WASC-{}", (1..50).fake::<u32>()),
                        "owasp" => format!("OWASP-A{}", (1..10).fake::<u32>()),
                        _ => format!("ID-{}", identifier_id),
                    },
                    name: Some(format!("{} Identifier {}", id_type.to_uppercase(), identifier_id)),
                    url: Some(format!("https://security.example.com/{}/{}", id_type, identifier_id)),
                    created_at: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                    updated_at: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                });

                identifier_id += 1;

                if buffer.len() >= batch_rows {
                    let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_IDENTIFIER_TABLE, |i| i.id)
                        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                    writer.write(&batch)?;
                    buffer.clear();
                }
            }
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_IDENTIFIER_TABLE, |i| i.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabVulnerabilityIdentifier] Done. Wrote {} identifiers to {}", total_identifiers, path.display());
    Ok(())
}

/// Generate vulnerability feedback
pub fn generate_and_export_vulnerability_feedback_wrapper(
    config: &DatasetConfig,
    output_dir: &str,
    batch_rows: usize,
) -> anyhow::Result<()> {
    let path = Path::new(output_dir).join(GITLAB_VULNERABILITY_FEEDBACK_TABLE.parquet_filename);
    if path.exists() {
        println!("[GitLabVulnerabilityFeedback] Skipping - file already exists: {}", path.display());
        return Ok(());
    }
    
    if config.num_feedback_per_vulnerability == 0 {
        // Create empty file
        let file = File::create(&path)?;
        let props = parquet::file::properties::WriterProperties::builder()
            .set_max_row_group_size(batch_rows)
            .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
            .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
            .set_compression(PARQUET_COMPRESSION)
            .build();
        let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
        let mut writer = ArrowWriter::try_new(buf, GITLAB_VULNERABILITY_FEEDBACK_TABLE.to_arrow_schema(), Some(props))?;
        writer.close()?;
        println!("[GitLabVulnerabilityFeedback] Done. Wrote 0 feedback entries to {}", path.display());
        return Ok(());
    }

    let path = Path::new(output_dir).join(GITLAB_VULNERABILITY_FEEDBACK_TABLE.parquet_filename);
    let file = File::create(&path)?;
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_size(batch_rows)
        .set_dictionary_enabled(PARQUET_DICTIONARY_ENABLED)
        .set_data_page_size_limit(PARQUET_DATA_PAGE_SIZE_LIMIT_BYTES)
        .set_compression(PARQUET_COMPRESSION)
        .build();
    let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
    let mut writer = ArrowWriter::try_new(buf, GITLAB_VULNERABILITY_FEEDBACK_TABLE.to_arrow_schema(), Some(props))?;

    let total_vulns = config.num_projects * config.num_vulnerabilities_per_project;
    let total_feedback = total_vulns * config.num_feedback_per_vulnerability;
    let mut buffer: Vec<GitLabVulnerabilityFeedback> = Vec::with_capacity(batch_rows);

    println!("[GitLabVulnerabilityFeedback] Writing {} feedback entries...", total_feedback);

    let feedback_types = vec!["dismissal", "issue", "merge_request"];
    let categories = vec!["sast", "dependency_scanning", "container_scanning"];
    let dismissal_reasons = vec!["acceptable_risk", "false_positive", "used_in_tests", "not_applicable"];

    let mut feedback_id = 1u32;
    let mut vuln_id = 1u32;
    for project_id in 1..=config.num_projects {
        for _ in 0..config.num_vulnerabilities_per_project {
            for _ in 0..config.num_feedback_per_vulnerability {
                let feedback_type = feedback_types[(0..feedback_types.len()).fake::<usize>()];
                buffer.push(GitLabVulnerabilityFeedback {
                    id: feedback_id,
                    project_id: project_id as u32,
                    author_id: Some((((feedback_id - 1) % config.num_users as u32) + 1)),
                    pipeline_id: Some((((feedback_id - 1) % (config.num_projects * config.num_pipelines_per_project) as u32) + 1)),
                    issue_id: if feedback_type == "issue" { Some((((feedback_id - 1) % (config.num_projects * config.num_issues_per_project) as u32) + 1)) } else { None },
                    merge_request_id: if feedback_type == "merge_request" { Some((((feedback_id - 1) % (config.num_projects * config.num_mrs_per_project) as u32) + 1)) } else { None },
                    feedback_type: Some(feedback_type.to_string()),
                    category: Some(categories[(0..categories.len()).fake::<usize>()].to_string()),
                    dismissal_reason: if feedback_type == "dismissal" { Some(dismissal_reasons[(0..dismissal_reasons.len()).fake::<usize>()].to_string()) } else { None },
                    comment: Some(Sentence(5..15).fake()),
                    comment_timestamp: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                    finding_uuid: Some(format!("{:032x}", vuln_id * 999)),
                    created_at: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                    updated_at: Some(DateTimeBetween(
                        Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                        Utc.with_ymd_and_hms(2024, 12, 31, 23, 59, 59).unwrap(),
                    ).fake::<DateTime<Utc>>().to_string()),
                });

                feedback_id += 1;

                if buffer.len() >= batch_rows {
                    let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_FEEDBACK_TABLE, |f| f.id)
                        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                    writer.write(&batch)?;
                    buffer.clear();
                }
            }
            vuln_id += 1;
        }
    }

    if !buffer.is_empty() {
        let batch = ArrowBatchConverter::to_record_batch(&buffer, &GITLAB_VULNERABILITY_FEEDBACK_TABLE, |f| f.id)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        writer.write(&batch)?;
    }

    writer.close()?;
    println!("[GitLabVulnerabilityFeedback] Done. Wrote {} feedback entries to {}", total_feedback, path.display());
    Ok(())
}

/// Export all relationships for extended entities
pub fn export_extended_relationships(
    config: &DatasetConfig,
    output_dir: &str,
) -> anyhow::Result<()> {
    use std::fs::File;
    use std::io::BufWriter;
    use parquet::arrow::ArrowWriter;
    use arrow::array::{UInt32Array, RecordBatch};
    use arrow::datatypes::{Schema, Field, DataType};
    use std::sync::Arc;
    use std::path::Path;

    println!("\n=== Generating Extended Entity Relationships ===\n");

    let schema = Arc::new(Schema::new(vec![
        Field::new("source_id", DataType::UInt32, false),
        Field::new("target_id", DataType::UInt32, false),
    ]));

    // Helper to write relationship file
    let write_rel = |filename: &str, source_ids: Vec<u32>, target_ids: Vec<u32>| -> anyhow::Result<()> {
        let path = Path::new(output_dir).join(filename);
        let file = File::create(&path)?;
        let props = parquet::file::properties::WriterProperties::builder()
            .set_compression(PARQUET_COMPRESSION)
            .build();
        let buf = BufWriter::with_capacity(PARQUET_IO_BUFFER_SIZE_BYTES, file);
        let mut writer = ArrowWriter::try_new(buf, schema.clone(), Some(props))?;

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(UInt32Array::from(source_ids.clone())),
                Arc::new(UInt32Array::from(target_ids.clone())),
            ],
        )?;
        writer.write(&batch)?;
        writer.close()?;
        
        println!("  Wrote {} relationships to {}", source_ids.len(), filename);
        Ok(())
    };

    // 1. Branch relationships
    // HAS_BRANCH: project -> branch
    let mut branch_sources = Vec::new();
    let mut branch_targets = Vec::new();
    let mut branch_id = 1;
    for proj_id in 1..=config.num_projects {
        for _ in 0..config.num_branches_per_project {
            branch_sources.push(proj_id as u32);
            branch_targets.push(branch_id);
            branch_id += 1;
        }
    }
    write_rel("gl_project_to_gl_branch_relationships.parquet", branch_sources, branch_targets)?;

    // 2. Description relationships
    // HAS_DESCRIPTION_ISSUE: issue -> issue_description
    let issue_desc_sources: Vec<u32> = (1..=config.num_projects * config.num_issues_per_project).map(|i| i as u32).collect();
    let issue_desc_targets = issue_desc_sources.clone();
    write_rel("gl_issue_to_gl_issue_description_relationships.parquet", issue_desc_sources, issue_desc_targets)?;

    // HAS_DESCRIPTION_MR: mr -> mr_description
    let mr_desc_sources: Vec<u32> = (1..=config.num_projects * config.num_mrs_per_project).map(|i| i as u32).collect();
    let mr_desc_targets = mr_desc_sources.clone();
    write_rel("gl_mr_to_gl_mr_description_relationships.parquet", mr_desc_sources, mr_desc_targets)?;

    // HAS_DESCRIPTION_EPIC: epic -> epic_description
    let epic_desc_sources: Vec<u32> = (1..=config.num_groups * config.num_epics_per_group).map(|i| i as u32).collect();
    let epic_desc_targets = epic_desc_sources.clone();
    write_rel("gl_epic_to_gl_epic_description_relationships.parquet", epic_desc_sources, epic_desc_targets)?;

    // 3. Note relationships
    // NOTE_ON: issue_note -> issue
    let mut note_sources = Vec::new();
    let mut note_targets = Vec::new();
    let mut note_id = 1;
    for issue_id in 1..=config.num_projects * config.num_issues_per_project {
        for _ in 0..config.num_notes_per_issue {
            note_sources.push(note_id);
            note_targets.push(issue_id as u32);
            note_id += 1;
        }
    }
    write_rel("NOTE_ON_gl_issue_note_to_gl_issue.parquet", note_sources, note_targets)?;

    // NOTE_ON: mr_note -> mr
    let mut mr_note_sources = Vec::new();
    let mut mr_note_targets = Vec::new();
    let mut mr_note_id = 1;
    for mr_id in 1..=config.num_projects * config.num_mrs_per_project {
        for _ in 0..config.num_notes_per_mr {
            mr_note_sources.push(mr_note_id);
            mr_note_targets.push(mr_id as u32);
            mr_note_id += 1;
        }
    }
    write_rel("NOTE_ON_gl_mr_note_to_gl_mr.parquet", mr_note_sources, mr_note_targets)?;

    // 4. CI relationships
    // PIPELINE_TO_PROJECT: pipeline -> project
    let mut pipeline_sources = Vec::new();
    let mut pipeline_targets = Vec::new();
    let mut pipeline_id = 1;
    for proj_id in 1..=config.num_projects {
        for _ in 0..config.num_pipelines_per_project {
            pipeline_sources.push(pipeline_id);
            pipeline_targets.push(proj_id as u32);
            pipeline_id += 1;
        }
    }
    write_rel("gl_ci_pipeline_to_gl_project_relationships.parquet", pipeline_sources, pipeline_targets)?;

    // PIPELINE_HAS_STAGE: pipeline -> stage
    let mut stage_sources = Vec::new();
    let mut stage_targets = Vec::new();
    let mut stage_id = 1;
    let total_pipelines = config.num_projects * config.num_pipelines_per_project;
    for pipe_id in 1..=total_pipelines {
        for _ in 0..config.num_stages_per_pipeline {
            stage_sources.push(pipe_id as u32);
            stage_targets.push(stage_id);
            stage_id += 1;
        }
    }
    write_rel("gl_ci_pipeline_to_gl_ci_stage_relationships.parquet", stage_sources, stage_targets)?;

    // STAGE_HAS_JOB: stage -> job
    let mut job_sources = Vec::new();
    let mut job_targets = Vec::new();
    let mut job_id = 1;
    let total_stages = total_pipelines * config.num_stages_per_pipeline;
    for stage_id in 1..=total_stages {
        for _ in 0..config.num_jobs_per_stage {
            job_sources.push(stage_id as u32);
            job_targets.push(job_id);
            job_id += 1;
        }
    }
    write_rel("gl_ci_stage_to_gl_ci_job_relationships.parquet", job_sources, job_targets)?;

    // JOB_TO_PIPELINE: job -> pipeline
    let total_jobs = total_stages * config.num_jobs_per_stage;
    let mut job_to_pipe_sources = Vec::new();
    let mut job_to_pipe_targets = Vec::new();
    let mut job_id = 1;
    for pipe_id in 1..=total_pipelines {
        let jobs_per_pipeline = config.num_stages_per_pipeline * config.num_jobs_per_stage;
        for _ in 0..jobs_per_pipeline {
            job_to_pipe_sources.push(job_id);
            job_to_pipe_targets.push(pipe_id as u32);
            job_id += 1;
        }
    }
    write_rel("gl_ci_job_to_gl_ci_pipeline_relationships.parquet", job_to_pipe_sources, job_to_pipe_targets)?;

    // MACHINE_FOR_RUNNER: machine -> runner
    let mut machine_sources = Vec::new();
    let mut machine_targets = Vec::new();
    let mut machine_id = 1;
    for runner_id in 1..=config.num_runners {
        for _ in 0..config.num_machines_per_runner {
            machine_sources.push(machine_id);
            machine_targets.push(runner_id as u32);
            machine_id += 1;
        }
    }
    write_rel("gl_ci_runner_machine_to_gl_ci_runner_relationships.parquet", machine_sources, machine_targets)?;

    // PIPELINE_HAS_VARIABLE: pipeline -> variable
    let mut var_sources = Vec::new();
    let mut var_targets = Vec::new();
    let mut var_id = 1;
    for pipe_id in 1..=total_pipelines {
        for _ in 0..config.num_variables_per_pipeline {
            var_sources.push(pipe_id as u32);
            var_targets.push(var_id);
            var_id += 1;
        }
    }
    write_rel("gl_ci_pipeline_to_gl_ci_pipeline_variable_relationships.parquet", var_sources, var_targets)?;

    // 5. Vulnerability relationships
    // VULNERABILITY_IN_PROJECT: vulnerability -> project
    let mut vuln_sources = Vec::new();
    let mut vuln_targets = Vec::new();
    let mut vuln_id = 1;
    for proj_id in 1..=config.num_projects {
        for _ in 0..config.num_vulnerabilities_per_project {
            vuln_sources.push(vuln_id);
            vuln_targets.push(proj_id as u32);
            vuln_id += 1;
        }
    }
    write_rel("gl_vulnerability_to_gl_project_relationships.parquet", vuln_sources, vuln_targets)?;

    // VULNERABILITY_HAS_FINDING: vulnerability -> finding
    let total_vulns = config.num_projects * config.num_vulnerabilities_per_project;
    let mut finding_sources = Vec::new();
    let mut finding_targets = Vec::new();
    let mut finding_id = 1;
    for vuln_id in 1..=total_vulns {
        for _ in 0..config.num_findings_per_vulnerability {
            finding_sources.push(vuln_id as u32);
            finding_targets.push(finding_id);
            finding_id += 1;
        }
    }
    write_rel("gl_vulnerability_to_gl_vulnerability_finding_relationships.parquet", finding_sources, finding_targets)?;

    // FINDING_DETECTED_BY: finding -> scanner
    let total_findings = total_vulns * config.num_findings_per_vulnerability;
    let scanner_sources: Vec<u32> = (1..=total_findings).map(|i| i as u32).collect();
    let scanner_targets: Vec<u32> = scanner_sources.iter().enumerate().map(|(idx, _)| ((idx % config.num_scanners) + 1) as u32).collect();
    write_rel("gl_vulnerability_finding_to_gl_vulnerability_scanner_relationships.parquet", scanner_sources, scanner_targets)?;

    // FINDING_PRIMARY_IDENTIFIER: finding -> identifier
    let identifier_sources: Vec<u32> = (1..=total_findings).map(|i| i as u32).collect();
    let identifier_targets = identifier_sources.clone();
    write_rel("gl_vulnerability_finding_to_gl_vulnerability_identifier_relationships.parquet", identifier_sources, identifier_targets)?;

    println!("\n=== Extended Entity Relationships Complete ===\n");
    Ok(())
}
