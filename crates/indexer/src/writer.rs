use crate::analysis::types::{
    DefinitionNode, DirectoryNode, FileNode, GraphData, ImportedSymbolNode,
};
use crate::mutation::types::ConsolidatedRelationship;
use crate::mutation::utils::{GraphMapper, NodeIdGenerator};
use anyhow::{Context, Error, Result};
use arrow::{
    array::{UInt8Array, UInt32Array},
    datatypes::{DataType, Field, Schema},
    record_batch::RecordBatch,
};
use database::graph::RelationshipTypeMapping;
use database::schema::init::NODE_TABLES;
use database::schema::types::{ArrowBatchConverter, ToArrowBatch};
use parquet::{arrow::ArrowWriter, basic::Compression, file::properties::WriterProperties};
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// Writer service for creating Parquet files from graph data
pub struct WriterService {
    output_directory: PathBuf,
}

/// Results of writing graph data to Parquet files
#[derive(Debug, Clone)]
pub struct WriterResult {
    pub files_written: Vec<WrittenFile>,
    pub total_directories: usize,
    pub total_files: usize,
    pub total_definitions: usize,
    pub total_imported_symbols: usize,
    pub total_directory_relationships: usize,
    pub total_file_definition_relationships: usize,
    pub total_file_imported_symbol_relationships: usize,
    pub total_definition_relationships: usize,
    pub total_definition_imported_symbol_relationships: usize,
    pub writing_duration: Duration,
}

/// Information about a written Parquet file
#[derive(Debug, Clone)]
pub struct WrittenFile {
    pub file_path: PathBuf,
    pub file_type: String,
    pub record_count: usize,
    pub file_size_bytes: u64,
}

impl WriterService {
    /// Create a new writer service
    pub fn new<P: AsRef<Path>>(output_directory: P) -> Result<Self> {
        let output_directory = output_directory.as_ref().to_path_buf();

        // Create output directory if it doesn't exist
        if !output_directory.exists() {
            std::fs::create_dir_all(&output_directory).with_context(|| {
                format!(
                    "Failed to create output directory: {}",
                    output_directory.display()
                )
            })?;
        }

        Ok(Self { output_directory })
    }

    pub fn flush_output_directory(&self) -> Result<bool, Error> {
        if let Ok(entries) = std::fs::read_dir(&self.output_directory) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }

        // Check if the output directory is empty
        if let Ok(entries) = std::fs::read_dir(&self.output_directory)
            && entries.flatten().count() == 0
        {
            return Ok(true);
        }
        Ok(false)
    }

    pub fn write_batch_to_parquet(
        &self,
        file_path: &Path,
        schema: Arc<Schema>,
        batch: &RecordBatch,
    ) -> Result<()> {
        // Write to parquet file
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

    /// Write graph data to Parquet files with consolidated relationship schema
    pub fn write_graph_data(
        &self,
        graph_data: &GraphData,
        node_id_generator: &mut NodeIdGenerator,
    ) -> Result<WriterResult> {
        let start_time = Instant::now();
        log::info!(
            "Starting to write graph data to Parquet files in directory: {}",
            self.output_directory.display()
        );

        let mut files_written = Vec::new();
        let mut relationship_mapping = RelationshipTypeMapping::new();

        let mut graph_mapper =
            GraphMapper::new(graph_data, node_id_generator, &mut relationship_mapping);
        let relationships = graph_mapper.map_graph_data()?;

        let batches = [
            (
                &NODE_TABLES[0],
                ArrowBatchConverter::to_record_batch(
                    &graph_data.directory_nodes,
                    &*database::schema::init::DIRECTORY_TABLE,
                    |n: &DirectoryNode| node_id_generator.get_directory_id(&n.path).unwrap_or(0),
                ),
                "directories",
            ),
            (
                &NODE_TABLES[1],
                ArrowBatchConverter::to_record_batch(
                    &graph_data.file_nodes,
                    &*database::schema::init::FILE_TABLE,
                    |n: &FileNode| node_id_generator.get_file_id(&n.path).unwrap_or(0),
                ),
                "files",
            ),
            (
                &NODE_TABLES[2],
                ArrowBatchConverter::to_record_batch(
                    &graph_data.definition_nodes,
                    &*database::schema::init::DEFINITION_TABLE,
                    |n: &DefinitionNode| {
                        let range = n.location.to_range();
                        node_id_generator
                            .get_definition_id(&n.location.file_path, &range)
                            .unwrap_or(0)
                    },
                ),
                "definitions",
            ),
            (
                &NODE_TABLES[3],
                ArrowBatchConverter::to_record_batch(
                    &graph_data.imported_symbol_nodes,
                    &*database::schema::init::IMPORTED_SYMBOL_TABLE,
                    |n: &ImportedSymbolNode| {
                        node_id_generator
                            .get_imported_symbol_id(&n.location)
                            .unwrap_or(0)
                    },
                ),
                "imported_symbols",
            ),
        ];

        for (table, batch, file_type) in batches {
            let file_path = self
                .output_directory
                .join(format!("{}.parquet", table.parquet_filename));
            log::info!(
                "Writing {} nodes to Parquet: {}",
                file_type,
                file_path.display()
            );
            match batch {
                Ok(batch) => {
                    if batch.num_rows() == 0 {
                        continue;
                    }
                    self.write_batch_to_parquet(&file_path, table.to_arrow_schema(), &batch)?;
                    log::info!(
                        "✅ Successfully wrote {} {} nodes to Parquet",
                        batch.num_rows(),
                        table.name
                    );
                    files_written.push(WrittenFile {
                        file_path: file_path.clone(),
                        file_type: file_type.to_string(),
                        record_count: batch.num_rows(),
                        file_size_bytes: self.get_file_size(&file_path)?,
                    });
                }
                Err(e) => {
                    log::error!(
                        "Error converting {} nodes to Arrow batch: {}",
                        table.name,
                        e
                    );
                }
            }
        }

        // Write directory-to-directory relationships
        if !relationships.directory_to_directory.is_empty() {
            let file_path = self
                .output_directory
                .join("directory_to_directory_relationships.parquet");
            let record_count = relationships.directory_to_directory.len();
            self.write_consolidated_relationships(
                &file_path,
                &relationships.directory_to_directory,
            )?;

            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "directory_to_directory_relationships".to_string(),
                record_count,
                file_size_bytes: self.get_file_size(&file_path)?,
            });
        }

        // Write directory-to-file relationships
        if !relationships.directory_to_file.is_empty() {
            let file_path = self
                .output_directory
                .join("directory_to_file_relationships.parquet");
            let record_count = relationships.directory_to_file.len();
            self.write_consolidated_relationships(&file_path, &relationships.directory_to_file)?;

            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "directory_to_file_relationships".to_string(),
                record_count,
                file_size_bytes: self.get_file_size(&file_path)?,
            });
        }

        // Write file-to-definition relationships (FILE_DEFINES)
        if !relationships.file_to_definition.is_empty() {
            let file_path = self
                .output_directory
                .join("file_to_definition_relationships.parquet");
            let record_count = relationships.file_to_definition.len();
            self.write_consolidated_relationships(&file_path, &relationships.file_to_definition)?;

            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "file_to_definition_relationships".to_string(),
                record_count,
                file_size_bytes: self.get_file_size(&file_path)?,
            });
        }

        // Write file-to-imported-symbol relationships (FILE_IMPORTS)
        if !relationships.file_to_imported_symbol.is_empty() {
            let file_path = self
                .output_directory
                .join("file_to_imported_symbol_relationships.parquet");
            let record_count = relationships.file_to_imported_symbol.len();
            self.write_consolidated_relationships(
                &file_path,
                &relationships.file_to_imported_symbol,
            )?;

            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "file_to_imported_symbol_relationships".to_string(),
                record_count,
                file_size_bytes: self.get_file_size(&file_path)?,
            });
        }

        // Write definition relationships (all MODULE_TO_*, CLASS_TO_*, METHOD_*)
        if !relationships.definition_to_definition.is_empty() {
            let file_path = self
                .output_directory
                .join("definition_to_definition_relationships.parquet");
            let record_count = relationships.definition_to_definition.len();
            self.write_consolidated_relationships(
                &file_path,
                &relationships.definition_to_definition,
            )?;

            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "definition_to_definition_relationships".to_string(),
                record_count,
                file_size_bytes: self.get_file_size(&file_path)?,
            });
        }

        // Write definition-to-imported-symbol relationships (all DEFINES_IMPORTED_SYMBOL)
        if !relationships.definition_to_imported_symbol.is_empty() {
            let file_path = self
                .output_directory
                .join("definition_to_imported_symbol_relationships.parquet");
            let record_count = relationships.definition_to_imported_symbol.len();
            self.write_consolidated_relationships(
                &file_path,
                &relationships.definition_to_imported_symbol,
            )?;

            files_written.push(WrittenFile {
                file_path: file_path.clone(),
                file_type: "definition_to_imported_symbol_relationships".to_string(),
                record_count,
                file_size_bytes: self.get_file_size(&file_path)?,
            });
        }

        let writing_duration = start_time.elapsed();

        log::info!(
            "✅ Parquet writing completed in {:?}. Files written: {}",
            writing_duration,
            files_written.len()
        );

        Ok(WriterResult {
            files_written,
            total_directories: graph_data.directory_nodes.len(),
            total_files: graph_data.file_nodes.len(),
            total_definitions: graph_data.definition_nodes.len(),
            total_imported_symbols: graph_data.imported_symbol_nodes.len(),
            total_directory_relationships: relationships.directory_to_directory.len()
                + relationships.directory_to_file.len(),
            total_file_definition_relationships: relationships.file_to_definition.len(),
            total_file_imported_symbol_relationships: relationships.file_to_imported_symbol.len(),
            total_definition_relationships: relationships.definition_to_definition.len(),
            total_definition_imported_symbol_relationships: relationships
                .definition_to_imported_symbol
                .len(),
            writing_duration,
        })
    }

    /// Write consolidated relationships to a Parquet file
    fn write_consolidated_relationships(
        &self,
        file_path: &Path,
        relationships: &[ConsolidatedRelationship],
    ) -> Result<()> {
        log::info!(
            "Writing {} consolidated relationships to Parquet: {}",
            relationships.len(),
            file_path.display()
        );

        // TODO: For now, this schema will be hardcoded
        // Define Arrow schema for consolidated relationships
        let schema = Arc::new(Schema::new(vec![
            Field::new("source_id", DataType::UInt32, false),
            Field::new("target_id", DataType::UInt32, false),
            Field::new("type", DataType::UInt8, false),
        ]));

        // Convert data to Arrow arrays
        let source_id_array = UInt32Array::from(
            relationships
                .iter()
                .map(|r| r.source_id)
                .collect::<Vec<_>>(),
        );
        let target_id_array = UInt32Array::from(
            relationships
                .iter()
                .map(|r| r.target_id)
                .collect::<Vec<_>>(),
        );
        let type_array = UInt8Array::from(
            relationships
                .iter()
                .map(|r| r.relationship_type)
                .collect::<Vec<_>>(),
        );

        // Create record batch
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(source_id_array),
                Arc::new(target_id_array),
                Arc::new(type_array),
            ],
        )?;

        self.write_batch_to_parquet(file_path, schema, &batch)?;

        log::info!(
            "✅ Successfully wrote {} consolidated relationships to Parquet",
            relationships.len()
        );
        Ok(())
    }

    /// Get file size in bytes
    fn get_file_size(&self, file_path: &Path) -> Result<u64> {
        let metadata = std::fs::metadata(file_path)
            .with_context(|| format!("Failed to get metadata for file: {}", file_path.display()))?;
        Ok(metadata.len())
    }
}

impl WriterResult {
    /// Format the writer result as a readable string
    pub fn format_summary(&self) -> String {
        let mut result = String::new();
        result.push_str(&format!(
            "📦 Parquet Writer Summary (completed in {:?}):\n",
            self.writing_duration
        ));
        result.push_str(&format!(
            "  • Total files written: {}\n",
            self.files_written.len()
        ));
        result.push_str(&format!(
            "  • Directory nodes: {}\n",
            self.total_directories
        ));
        result.push_str(&format!("  • File nodes: {}\n", self.total_files));
        result.push_str(&format!(
            "  • Definition nodes: {}\n",
            self.total_definitions
        ));
        result.push_str(&format!(
            "  • Imported symbol nodes: {}\n",
            self.total_imported_symbols
        ));
        result.push_str(&format!(
            "  • Directory relationships: {}\n",
            self.total_directory_relationships
        ));
        result.push_str(&format!(
            "  • File-definition relationships: {}\n",
            self.total_file_definition_relationships
        ));
        result.push_str(&format!(
            "  • File-imported-symbol relationships: {}\n",
            self.total_file_imported_symbol_relationships
        ));
        result.push_str(&format!(
            "  • Definition-definition relationships: {}\n",
            self.total_definition_relationships
        ));
        result.push_str(&format!(
            "  • Definition-imported-symbol relationships: {}\n",
            self.total_definition_imported_symbol_relationships
        ));

        if !self.files_written.is_empty() {
            result.push_str("  • Files created:\n");
            for written_file in &self.files_written {
                result.push_str(&format!(
                    "    - {} ({} records, {} bytes)\n",
                    written_file.file_path.display(),
                    written_file.record_count,
                    written_file.file_size_bytes
                ));
            }
        }

        result
    }
}
