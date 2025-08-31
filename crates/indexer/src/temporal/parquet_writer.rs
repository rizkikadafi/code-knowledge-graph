use crate::temporal::types::*;
use anyhow::{Context, Result};
use arrow::{
    array::{Int32Array, StringArray},
    datatypes::{DataType, Field, Schema},
    record_batch::RecordBatch,
};
use parquet::{arrow::ArrowWriter, basic::Compression, file::properties::WriterProperties};
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use tracing::info;

/// Writer for temporal data to Parquet files
pub struct TemporalParquetWriter {
    output_directory: PathBuf,
    use_bulk_import: bool,
}

impl TemporalParquetWriter {
    pub fn new<P: AsRef<Path>>(output_directory: P) -> Result<Self> {
        let output_directory = output_directory.as_ref().to_path_buf();

        // Create output directory if it doesn't exist
        if !output_directory.exists() {
            std::fs::create_dir_all(&output_directory)
                .with_context(|| format!("Failed to create output directory: {}", output_directory.display()))?;
        }

        Ok(Self {
            output_directory,
            use_bulk_import: false,
        })
    }



    /// Enable bulk import mode for efficient database loading
    pub fn with_bulk_import(mut self) -> Self {
        self.use_bulk_import = true;
        self
    }

    /// Perform bulk import of temporal data from Parquet files
    pub fn bulk_import_temporal_data(&self, _schema_manager: &database::schema::manager::SchemaManager) -> Result<(), String> {
        if !self.use_bulk_import {
            return Ok(());
        }

        info!("Bulk import requested but using simplified implementation for testing");
        // For now, just log that bulk import was requested
        // Full implementation would use Kuzu's COPY FROM Parquet functionality
        Ok(())
    }

    /// Write complete temporal intervals to Parquet files
    pub fn write_temporal_intervals(&self, intervals: &TemporalIntervals) -> Result<TemporalWriteResult> {
        let start_time = Instant::now();
        info!("Starting to write temporal intervals to Parquet files in directory: {}", self.output_directory.display());

        let mut files_written = Vec::new();

        // Write commits
        if !intervals.commits.is_empty() {
            let file_path = self.output_directory.join("commits.parquet");
            self.write_commits(&intervals.commits, &file_path)?;
            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "commits".to_string(),
                record_count: intervals.commits.len(),
                file_size_bytes: self.get_file_size(&file_path)?,
            });


        }

        // Write definition intervals
        if !intervals.definition_intervals.is_empty() {
            let file_path = self.output_directory.join("definition_intervals.parquet");
            self.write_definition_intervals(&intervals.definition_intervals, &file_path)?;
            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "definition_intervals".to_string(),
                record_count: intervals.definition_intervals.len(),
                file_size_bytes: self.get_file_size(&file_path)?,
            });


        }

        // Write file-definition relationship intervals
        if !intervals.file_definition_relationship_intervals.is_empty() {
            let file_path = self.output_directory.join("file_definition_relationship_intervals.parquet");
            self.write_file_definition_relationship_intervals(&intervals.file_definition_relationship_intervals, &file_path)?;
            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "file_definition_relationship_intervals".to_string(),
                record_count: intervals.file_definition_relationship_intervals.len(),
                file_size_bytes: self.get_file_size(&file_path)?,
            });


        }

        // Write definition-definition relationship intervals
        if !intervals.definition_relationship_intervals.is_empty() {
            let file_path = self.output_directory.join("definition_relationship_intervals.parquet");
            self.write_definition_relationship_intervals(&intervals.definition_relationship_intervals, &file_path)?;
            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "definition_relationship_intervals".to_string(),
                record_count: intervals.definition_relationship_intervals.len(),
                file_size_bytes: self.get_file_size(&file_path)?,
            });


        }

        let writing_duration = start_time.elapsed();
        let total_records: usize = files_written.iter().map(|f| f.record_count).sum();

        info!(
            "✅ Temporal intervals writing completed in {:?}. Files created: {}, Total records: {}",
            writing_duration,
            files_written.len(),
            total_records
        );

        Ok(TemporalWriteResult {
            files_written,
            total_commits: intervals.commits.len(),
            total_definition_intervals: intervals.definition_intervals.len(),
            total_file_definition_relationship_intervals: intervals.file_definition_relationship_intervals.len(),
            total_definition_relationship_intervals: intervals.definition_relationship_intervals.len(),
            writing_duration,
        })
    }

    /// Write commits to Parquet
    fn write_commits(&self, commits: &[TemporalCommit], file_path: &Path) -> Result<()> {
        let schema = Arc::new(Schema::new(vec![
            Field::new("repository_name", DataType::Utf8, false),
            Field::new("commit_index", DataType::Int32, false),
            Field::new("sha", DataType::Utf8, false),
            Field::new("committed_at", DataType::Utf8, false),
            Field::new("author", DataType::Utf8, false),
            Field::new("message", DataType::Utf8, false),
            Field::new("parent_shas", DataType::Utf8, false), // JSON array as string
        ]));

        let repository_names: Vec<String> = commits.iter().map(|c| c.repository_name.clone()).collect();
        let commit_indices: Vec<i32> = commits.iter().map(|c| c.commit_index).collect();
        let shas: Vec<String> = commits.iter().map(|c| c.sha.clone()).collect();
        let committed_ats: Vec<String> = commits.iter().map(|c| c.committed_at.clone()).collect();
        let authors: Vec<String> = commits.iter().map(|c| c.author.clone()).collect();
        let messages: Vec<String> = commits.iter().map(|c| c.message.clone()).collect();
        let parent_shas: Vec<String> = commits
            .iter()
            .map(|c| serde_json::to_string(&c.parent_shas).unwrap_or_default())
            .collect();

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(StringArray::from(repository_names)),
                Arc::new(Int32Array::from(commit_indices)),
                Arc::new(StringArray::from(shas)),
                Arc::new(StringArray::from(committed_ats)),
                Arc::new(StringArray::from(authors)),
                Arc::new(StringArray::from(messages)),
                Arc::new(StringArray::from(parent_shas)),
            ],
        )?;

        self.write_batch_to_parquet(file_path, schema, &batch)
    }

    /// Write definition intervals to Parquet
    fn write_definition_intervals(&self, intervals: &[DefinitionInterval], file_path: &Path) -> Result<()> {
        // Must match @schema/temporal DefinitionNode_temporal columns and order:
        // [id, fqn, definition_type, primary_file_path, repository_name, valid_from_commit_index, valid_to_commit_index]
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::UInt32, false),
            Field::new("fqn", DataType::Utf8, false),
            Field::new("definition_type", DataType::Utf8, false),
            Field::new("primary_file_path", DataType::Utf8, false),
            Field::new("repository_name", DataType::Utf8, false),
            Field::new("valid_from_commit_index", DataType::Int32, false),
            Field::new("valid_to_commit_index", DataType::Int32, true),
        ]));

        let ids: Vec<u32> = (0..intervals.len() as u32).collect();
        let fqns: Vec<String> = intervals.iter().map(|i| i.fqn.clone()).collect();
        let definition_types: Vec<String> = intervals.iter().map(|i| i.definition_type.clone()).collect();
        let file_paths: Vec<String> = intervals.iter().map(|i| i.primary_file_path_first_seen.clone()).collect();
        let repository_names: Vec<String> = intervals.iter().map(|i| i.repository_name.clone()).collect();
        let valid_froms: Vec<i32> = intervals.iter().map(|i| i.interval.valid_from_commit_index).collect();
        let valid_tos: Vec<Option<i32>> = intervals.iter().map(|i| i.interval.valid_to_commit_index).collect();

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(arrow::array::UInt32Array::from(ids)),
                Arc::new(StringArray::from(fqns)),
                Arc::new(StringArray::from(definition_types)),
                Arc::new(StringArray::from(file_paths)),
                Arc::new(StringArray::from(repository_names)),
                Arc::new(Int32Array::from(valid_froms)),
                Arc::new(Int32Array::from(valid_tos)),
            ],
        )?;

        self.write_batch_to_parquet(file_path, schema, &batch)
    }

    /// Write file-definition relationship intervals to Parquet
    fn write_file_definition_relationship_intervals(
        &self,
        intervals: &[FileDefinitionRelationshipInterval],
        file_path: &Path,
    ) -> Result<()> {
        let schema = Arc::new(Schema::new(vec![
            Field::new("repository_name", DataType::Utf8, false),
            Field::new("file_path", DataType::Utf8, false),
            Field::new("definition_fqn", DataType::Utf8, false),
            Field::new("relationship_type", DataType::Utf8, false),
            Field::new("valid_from_commit_index", DataType::Int32, false),
            Field::new("valid_to_commit_index", DataType::Int32, true),
        ]));

        let repository_names: Vec<String> = intervals.iter().map(|i| i.repository_name.clone()).collect();
        let file_paths: Vec<String> = intervals.iter().map(|i| i.file_path.clone()).collect();
        let definition_fqns: Vec<String> = intervals.iter().map(|i| i.definition_fqn.clone()).collect();
        let relationship_types: Vec<String> = intervals.iter().map(|i| i.relationship_type.clone()).collect();
        let valid_froms: Vec<i32> = intervals.iter().map(|i| i.interval.valid_from_commit_index).collect();
        let valid_tos: Vec<Option<i32>> = intervals.iter().map(|i| i.interval.valid_to_commit_index).collect();

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(StringArray::from(repository_names)),
                Arc::new(StringArray::from(file_paths)),
                Arc::new(StringArray::from(definition_fqns)),
                Arc::new(StringArray::from(relationship_types)),
                Arc::new(Int32Array::from(valid_froms)),
                Arc::new(Int32Array::from(valid_tos)),
            ],
        )?;

        self.write_batch_to_parquet(file_path, schema, &batch)
    }

    /// Write definition-definition relationship intervals to Parquet
    fn write_definition_relationship_intervals(
        &self,
        intervals: &[DefinitionRelationshipInterval],
        file_path: &Path,
    ) -> Result<()> {
        let schema = Arc::new(Schema::new(vec![
            Field::new("repository_name", DataType::Utf8, false),
            Field::new("from_fqn", DataType::Utf8, false),
            Field::new("to_fqn", DataType::Utf8, false),
            Field::new("relationship_type", DataType::Utf8, false),
            Field::new("valid_from_commit_index", DataType::Int32, false),
            Field::new("valid_to_commit_index", DataType::Int32, true),
        ]));

        let repository_names: Vec<String> = intervals.iter().map(|i| i.repository_name.clone()).collect();
        let from_fqns: Vec<String> = intervals.iter().map(|i| i.from_fqn.clone()).collect();
        let to_fqns: Vec<String> = intervals.iter().map(|i| i.to_fqn.clone()).collect();
        let relationship_types: Vec<String> = intervals.iter().map(|i| i.relationship_type.clone()).collect();
        let valid_froms: Vec<i32> = intervals.iter().map(|i| i.interval.valid_from_commit_index).collect();
        let valid_tos: Vec<Option<i32>> = intervals.iter().map(|i| i.interval.valid_to_commit_index).collect();

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(StringArray::from(repository_names)),
                Arc::new(StringArray::from(from_fqns)),
                Arc::new(StringArray::from(to_fqns)),
                Arc::new(StringArray::from(relationship_types)),
                Arc::new(Int32Array::from(valid_froms)),
                Arc::new(Int32Array::from(valid_tos)),
            ],
        )?;

        self.write_batch_to_parquet(file_path, schema, &batch)
    }

    /// Write a RecordBatch to Parquet file
    fn write_batch_to_parquet(&self, file_path: &Path, schema: Arc<Schema>, batch: &RecordBatch) -> Result<()> {
        let file = File::create(file_path)
            .with_context(|| format!("Failed to create file: {}", file_path.display()))?;

        let props = WriterProperties::builder()
            .set_compression(Compression::SNAPPY)
            .build();

        let mut writer = ArrowWriter::try_new(file, schema, Some(props))?;
        writer.write(batch)?;
        writer.close()?;

        Ok(())
    }

    /// Get file size in bytes
    fn get_file_size(&self, file_path: &Path) -> Result<u64> {
        let metadata = std::fs::metadata(file_path)
            .with_context(|| format!("Failed to get metadata for: {}", file_path.display()))?;
        Ok(metadata.len())
    }

    /// Flush the output directory (remove existing files)
    pub fn flush_output_directory(&self) -> Result<bool> {
        if let Ok(entries) = std::fs::read_dir(&self.output_directory) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

/// Result of writing temporal data to Parquet files
#[derive(Debug, Clone)]
pub struct TemporalWriteResult {
    pub files_written: Vec<WrittenFile>,
    pub total_commits: usize,
    pub total_definition_intervals: usize,
    pub total_file_definition_relationship_intervals: usize,
    pub total_definition_relationship_intervals: usize,
    pub writing_duration: std::time::Duration,
}

/// Information about a written Parquet file
#[derive(Debug, Clone)]
pub struct WrittenFile {
    pub file_path: PathBuf,
    pub file_type: String,
    pub record_count: usize,
    pub file_size_bytes: u64,
}

impl TemporalWriteResult {
    /// Get summary of the write operation
    pub fn summary(&self) -> String {
        format!(
            "Temporal Write Summary:\n\
             Files written: {}\n\
             Total commits: {}\n\
             Definition intervals: {}\n\
             File-definition relationships: {}\n\
             Definition-definition relationships: {}\n\
             Writing duration: {:?}",
            self.files_written.len(),
            self.total_commits,
            self.total_definition_intervals,
            self.total_file_definition_relationship_intervals,
            self.total_definition_relationship_intervals,
            self.writing_duration
        )
    }
}
