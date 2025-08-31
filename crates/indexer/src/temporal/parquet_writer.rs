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

        // Materialize intervals into base tables for Kuzu querying
        if !intervals.definition_intervals.is_empty() {
            // Build a deterministic ID map for (fqn, valid_from, valid_to) to u32 IDs
            let id_map = Self::build_materialized_id_map(&intervals.definition_intervals);

            let file_path = self.output_directory.join("definitions_temporal.parquet");
            self.write_materialized_definitions(&intervals.definition_intervals, &id_map, &file_path)?;
            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "definitions_temporal".to_string(),
                record_count: intervals.definition_intervals.len(),
                file_size_bytes: self.get_file_size(&file_path)?,
            });
            if !intervals.definition_relationship_intervals.is_empty() {
                let file_path = self
                    .output_directory
                    .join("definitionnode_to_definitionnode_relationships_temporal.parquet");
                self.write_materialized_definition_relationships(
                    &intervals.definition_relationship_intervals,
                    &intervals.definition_intervals,
                    &id_map,
                    &file_path,
                )?;
                files_written.push(WrittenFile {
                    file_path: file_path.clone(),
                    file_type: "definitionnode_to_definitionnode_relationships_temporal".to_string(),
                    record_count: intervals.definition_relationship_intervals.len(),
                    file_size_bytes: self.get_file_size(&file_path)?,
                });
            }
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

    /// Build a deterministic mapping from (fqn, vfrom, vto) -> unique u32 id
    fn build_materialized_id_map(
        def_intervals: &[DefinitionInterval],
    ) -> std::collections::HashMap<(String, i32, i32), u32> {
        // Collect unique keys
        let mut keys: Vec<(String, i32, i32)> = def_intervals
            .iter()
            .map(|i| {
                (
                    i.fqn.clone(),
                    i.interval.valid_from_commit_index,
                    i.interval.valid_to_commit_index.unwrap_or(-1),
                )
            })
            .collect();
        keys.sort_unstable();
        keys.dedup();

        // Assign IDs starting from a high range to avoid colliding with snapshot PKs
        let base: u32 = 0x8000_0000;
        let mut map = std::collections::HashMap::with_capacity(keys.len());
        for (idx, key) in keys.into_iter().enumerate() {
            let id = base.saturating_add(idx as u32);
            map.insert(key, id);
        }
        map
    }

    /// Materialize definition intervals as DefinitionNode rows
    fn write_materialized_definitions(
        &self,
        intervals: &[DefinitionInterval],
        id_map: &std::collections::HashMap<(String, i32, i32), u32>,
        file_path: &Path,
    ) -> Result<()> {
        // Schema matches DefinitionNode (base table) including temporal columns appended
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::UInt32, false),
            Field::new("fqn", DataType::Utf8, false),
            Field::new("name", DataType::Utf8, false),
            Field::new("definition_type", DataType::Utf8, false),
            Field::new("primary_file_path", DataType::Utf8, false),
            Field::new("primary_start_byte", DataType::Int64, false),
            Field::new("primary_end_byte", DataType::Int64, false),
            Field::new("start_line", DataType::Int32, false),
            Field::new("end_line", DataType::Int32, false),
            Field::new("start_col", DataType::Int32, false),
            Field::new("end_col", DataType::Int32, false),
            Field::new("total_locations", DataType::Int32, false),
            Field::new("valid_from_commit_index", DataType::Int32, true),
            Field::new("valid_to_commit_index", DataType::Int32, true),
        ]));

        // Deduplicate by (fqn, vfrom, vto)
        use std::collections::HashMap;
        let mut uniq: HashMap<(String, i32, i32), &DefinitionInterval> = HashMap::new();
        for i in intervals {
            let key = (
                i.fqn.clone(),
                i.interval.valid_from_commit_index,
                i.interval.valid_to_commit_index.unwrap_or(-1),
            );
            uniq.entry(key).or_insert(i);
        }

        let len = uniq.len();
        let mut ids = Vec::with_capacity(len);
        let mut fqns = Vec::with_capacity(len);
        let mut names = Vec::with_capacity(len);
        let mut def_types = Vec::with_capacity(len);
        let mut file_paths = Vec::with_capacity(len);
        let mut pstart = Vec::with_capacity(len);
        let mut pend = Vec::with_capacity(len);
        let mut sl = Vec::with_capacity(len);
        let mut el = Vec::with_capacity(len);
        let mut sc = Vec::with_capacity(len);
        let mut ec = Vec::with_capacity(len);
        let mut total = Vec::with_capacity(len);
        let mut vfrom = Vec::with_capacity(len);
        let mut vto: Vec<Option<i32>> = Vec::with_capacity(len);

        for (key, i) in uniq.into_iter() {
            let id = *id_map.get(&key).expect("id_map missing definition interval key");
            ids.push(id);
            fqns.push(i.fqn.clone());
            let name = i
                .fqn
                .rsplit(|c| c == ':' || c == '#')
                .next()
                .unwrap_or("")
                .to_string();
            names.push(name);
            def_types.push(i.definition_type.clone());
            file_paths.push(i.primary_file_path_first_seen.clone());
            pstart.push(0i64);
            pend.push(0i64);
            sl.push(0i32);
            el.push(0i32);
            sc.push(0i32);
            ec.push(0i32);
            total.push(1i32);
            vfrom.push(i.interval.valid_from_commit_index);
            vto.push(i.interval.valid_to_commit_index);
        }

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(arrow::array::UInt32Array::from(ids)),
                Arc::new(StringArray::from(fqns)),
                Arc::new(StringArray::from(names)),
                Arc::new(StringArray::from(def_types)),
                Arc::new(StringArray::from(file_paths)),
                Arc::new(arrow::array::Int64Array::from(pstart)),
                Arc::new(arrow::array::Int64Array::from(pend)),
                Arc::new(Int32Array::from(sl)),
                Arc::new(Int32Array::from(el)),
                Arc::new(Int32Array::from(sc)),
                Arc::new(Int32Array::from(ec)),
                Arc::new(Int32Array::from(total)),
                Arc::new(Int32Array::from(vfrom)),
                Arc::new(Int32Array::from(vto)),
            ],
        )?;

        self.write_batch_to_parquet(file_path, schema, &batch)
    }

    /// Materialize relationship intervals as DEFINITION_RELATIONSHIPS rows referencing materialized definition ids
    fn write_materialized_definition_relationships(
        &self,
        rel_intervals: &[DefinitionRelationshipInterval],
        def_intervals: &[DefinitionInterval],
        id_map: &std::collections::HashMap<(String, i32, i32), u32>,
        file_path: &Path,
    ) -> Result<()> {
        // Build index: fqn -> sorted vec of (from, to, id)
        let mut def_index: std::collections::HashMap<String, Vec<(i32, i32, u32)>> = std::collections::HashMap::new();
        for d in def_intervals {
            let key = (
                d.fqn.clone(),
                d.interval.valid_from_commit_index,
                d.interval.valid_to_commit_index.unwrap_or(-1),
            );
            if let Some(id) = id_map.get(&key) {
                def_index
                    .entry(d.fqn.clone())
                    .or_default()
                    .push((key.1, key.2, *id));
            }
        }
        for v in def_index.values_mut() {
            v.sort_unstable_by_key(|(from, _to, _id)| *from);
        }

        let find_id = |fqn: &str, commit_idx: i32| -> Option<u32> {
            if let Some(list) = def_index.get(fqn) {
                // Prefer interval covering commit_idx
                for (from, to, id) in list.iter() {
                    let to_cmp = if *to < 0 { i32::MAX } else { *to };
                    if *from <= commit_idx && commit_idx <= to_cmp {
                        return Some(*id);
                    }
                }
                // Fallback: latest interval with from <= commit_idx
                let mut candidate: Option<u32> = None;
                for (from, _to, id) in list.iter() {
                    if *from <= commit_idx {
                        candidate = Some(*id);
                    } else {
                        break;
                    }
                }
                if candidate.is_some() {
                    return candidate;
                }
                // Fallback: earliest interval
                if let Some((_, _, id)) = list.first() {
                    return Some(*id);
                }
            }
            None
        };
        let schema = Arc::new(Schema::new(vec![
            Field::new("source_id", DataType::UInt32, false),
            Field::new("target_id", DataType::UInt32, false),
            Field::new("type", DataType::UInt8, false),
            Field::new("valid_from_commit_index", DataType::Int32, true),
            Field::new("valid_to_commit_index", DataType::Int32, true),
        ]));

        let mut src_ids = Vec::with_capacity(rel_intervals.len());
        let mut dst_ids = Vec::with_capacity(rel_intervals.len());
        let mut types: Vec<u8> = Vec::with_capacity(rel_intervals.len());
        let mut vfrom = Vec::with_capacity(rel_intervals.len());
        let mut vto: Vec<Option<i32>> = Vec::with_capacity(rel_intervals.len());

        for r in rel_intervals {
            let rf = r.interval.valid_from_commit_index;
            let sid = find_id(&r.from_fqn, rf)
                .unwrap_or_else(|| panic!("Missing source id for (\"{}\", {})", r.from_fqn, rf));
            let tid = find_id(&r.to_fqn, rf)
                .unwrap_or_else(|| panic!("Missing target id for (\"{}\", {})", r.to_fqn, rf));
            src_ids.push(sid);
            dst_ids.push(tid);
            // Relationship type mapping unknown here; default to 0
            types.push(0u8);
            vfrom.push(r.interval.valid_from_commit_index);
            vto.push(r.interval.valid_to_commit_index);
        }

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(arrow::array::UInt32Array::from(src_ids)),
                Arc::new(arrow::array::UInt32Array::from(dst_ids)),
                Arc::new(arrow::array::UInt8Array::from(types)),
                Arc::new(Int32Array::from(vfrom)),
                Arc::new(Int32Array::from(vto)),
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
