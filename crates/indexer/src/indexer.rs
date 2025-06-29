// ██╗  ██╗███╗   ██╗ ██████╗ ██╗    ██╗██╗     ███████╗██████╗  ██████╗ ███████╗
// ██║ ██╔╝████╗  ██║██╔═══██╗██║    ██║██║     ██╔════╝██╔══██╗██╔════╝ ██╔════╝
// █████╔╝ ██╔██╗ ██║██║   ██║██║ █╗ ██║██║     █████╗  ██║  ██║██║  ███╗█████╗
// ██╔═██╗ ██║╚██╗██║██║   ██║██║███╗██║██║     ██╔══╝  ██║  ██║██║   ██║██╔══╝
// ██║  ██╗██║ ╚████║╚██████╔╝╚███╔███╔╝███████╗███████╗██████╔╝╚██████╔╝███████╗
// ╚═╝  ╚═╝╚═╝  ╚═══╝ ╚═════╝  ╚══╝╚══╝ ╚══════╝╚══════╝╚═════╝  ╚═════╝ ╚══════╝
//
//  ██████╗ ██████╗  █████╗ ██████╗ ██╗  ██╗
// ██╔════╝ ██╔══██╗██╔══██╗██╔══██╗██║  ██║
// ██║  ███╗██████╔╝███████║██████╔╝███████║
// ██║   ██║██╔══██╗██╔══██║██╔═══╝ ██╔══██║
// ╚██████╔╝██║  ██║██║  ██║██║     ██║  ██║
//  ╚═════╝ ╚═╝  ╚═╝╚═╝  ╚═╝╚═╝     ╚═╝  ╚═╝
use crossbeam_channel::{bounded, Receiver, RecvTimeoutError, Sender};
use gitalisk_core::repository::gitalisk_repository::{
    CoreGitaliskRepository, FileInfo, IterFileOptions, StatusCode,
};
use log::{debug, error, info, warn};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use std::path::Path;

// Simplified imports - file processing is now handled by the File module
use crate::analysis::{AnalysisService, GraphData};
use std::collections::HashMap;

use crate::analysis::DefinitionNode;
use crate::database::{DatabaseConfig, KuzuConnection, SchemaManager};
use crate::parsing::processor::process_file_info;
use crate::project::source::FileSource;
use crate::stats::IndexingStats;
use crate::writer::{WriterResult, WriterService};
use kuzu::{Database, SystemConfig, Value};

// TEMPORARILY PUTTING STRUCT HEREs
// props: [("fqn", String("UserModel::activate!")), ("name", String("activate!")), ("definition_type", String("Method")), ("primary_file_path", String("app/models/user_model.rb")), ("primary_start_byte", Int64(861)), ("primary_end_byte", Int64(905)), ("primary_line_number", Int32(39)), ("total_locations", Int32(1))]
#[derive(Debug, Clone)]
pub struct DefinitionNodeFromKuzu {
    pub fqn: String,
    pub name: String,
    pub definition_type: String,
    pub primary_file_path: String,
    pub primary_start_byte: i64,
    pub primary_end_byte: i64,
    pub primary_line_number: i32,
    pub total_locations: i32,
}

impl DefinitionNodeFromKuzu {
    pub fn empty() -> Self {
        Self {
            fqn: String::new(),
            name: String::new(),
            definition_type: String::new(),
            primary_file_path: String::new(),
            primary_start_byte: 0,
            primary_end_byte: 0,
            primary_line_number: 0,
            total_locations: 0,
        }
    }

    pub fn from_kuzu_node(node: &Value) -> Self {
        if let Value::Node(node_val) = node {
            let mut node = Self::empty();
            for (prop_name, prop_value) in node_val.get_properties().iter() {
                match prop_name.as_str() {
                    "fqn" => {
                        if let Value::String(s) = prop_value {
                            node.fqn = s.to_string()
                        }
                    }
                    "name" => {
                        if let Value::String(s) = prop_value {
                            node.name = s.to_string()
                        }
                    }
                    "definition_type" => {
                        if let Value::String(s) = prop_value {
                            node.definition_type = s.to_string()
                        }
                    }
                    "primary_file_path" => {
                        if let Value::String(s) = prop_value {
                            node.primary_file_path = s.to_string()
                        }
                    }
                    "primary_start_byte" => {
                        if let Value::Int64(i) = prop_value {
                            node.primary_start_byte = *i
                        }
                    }
                    "primary_end_byte" => {
                        if let Value::Int64(i) = prop_value {
                            node.primary_end_byte = *i
                        }
                    }
                    "primary_line_number" => {
                        if let Value::Int32(i) = prop_value {
                            node.primary_line_number = *i
                        }
                    }
                    "total_locations" => {
                        if let Value::Int32(i) = prop_value {
                            node.total_locations = *i
                        }
                    }
                    _ => (),
                }
            }
            node
        } else {
            panic!("Expected Node value")
        }
    }
}

use crate::database::utils::NodeIdGenerator;
pub use crate::parsing::processor::{FileProcessingResult, ProcessingStats};

const DEFAULT_WORKER_THREADS: usize = 8;
const WORK_QUEUE_CAPACITY: usize = 10000;
const RESULT_QUEUE_CAPACITY: usize = 10000;
const PROGRESS_UPDATE_INTERVAL: usize = 50;
const RESULT_TIMEOUT_SECS: u64 = 30;

#[derive(Debug, Clone)]
pub struct IndexingConfig {
    pub worker_threads: usize,
    pub max_file_size: usize,
    pub respect_gitignore: bool,
}

impl Default for IndexingConfig {
    fn default() -> Self {
        Self {
            worker_threads: 0,
            max_file_size: 5_000_000,
            respect_gitignore: true,
        }
    }
}

pub struct RepositoryIndexingResult {
    pub repository_name: String,
    pub repository_path: String,
    pub file_results: Vec<FileProcessingResult>,
    pub total_files_processed: usize,
    pub total_files_skipped: usize,
    pub total_files_errored: usize,
    pub total_processing_time: Duration,
    pub errors: Vec<(String, String)>,
    pub graph_data: Option<GraphData>,
    pub writer_result: Option<WriterResult>,
    pub database_path: Option<String>,
    pub database_loaded: bool,
}

pub struct RepositoryReindexingResult {
    pub repository_name: String,
    pub repository_path: String,
    pub database_path: Option<String>,
    pub database_loaded: bool,
    pub file_results: Vec<FileProcessingResult>,
    pub total_files_processed: usize,
    pub total_files_skipped: usize,
}

/// Internal messages for worker communication
enum WorkMessage {
    ProcessFile(FileInfo),
}

enum ResultMessage {
    Success(FileProcessingResult),
    Skipped(String, String),
    Error(String, String),
}

pub struct RepositoryIndexer {
    pub name: String,
    pub path: String,
}

impl RepositoryIndexer {
    pub fn new(name: String, path: String) -> Self {
        Self { name, path }
    }

    pub fn with_name(name: String, path: String) -> Self {
        Self { name, path }
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn index_files<F: FileSource>(
        &self,
        file_source: F,
        config: &IndexingConfig,
    ) -> Result<RepositoryIndexingResult, String> {
        let start_time = Instant::now();
        info!("Starting repository indexing for: {}", self.name);

        let files = file_source
            .get_files(config)
            .map_err(|e| format!("Failed to get files: {e}"))?;

        if files.is_empty() {
            warn!("No files to process in repository: {}", self.name);
            return Ok(RepositoryIndexingResult {
                repository_name: self.name.clone(),
                repository_path: self.path.clone(),
                file_results: Vec::new(),
                total_files_processed: 0,
                total_files_skipped: 0,
                total_files_errored: 0,
                total_processing_time: start_time.elapsed(),
                errors: Vec::new(),
                graph_data: None,
                writer_result: None,
                database_path: None,
                database_loaded: false,
            });
        }

        let worker_count = if config.worker_threads == 0 {
            std::cmp::min(num_cpus::get(), DEFAULT_WORKER_THREADS)
        } else {
            config.worker_threads
        };

        let total_files = files.len();
        info!("Processing {total_files} files using {worker_count} worker threads");

        let stats = Arc::new(IndexingStats::new());

        let (work_sender, work_receiver) =
            bounded::<WorkMessage>(WORK_QUEUE_CAPACITY.max(total_files));
        let (result_sender, result_receiver) = bounded::<ResultMessage>(RESULT_QUEUE_CAPACITY);

        let feeder_work_sender = work_sender;
        let feeder_handle = thread::spawn(move || {
            info!("Feeder thread started, distributing {} files", files.len());
            for file_info in files {
                if feeder_work_sender
                    .send(WorkMessage::ProcessFile(file_info))
                    .is_err()
                {
                    error!("Work channel closed unexpectedly");
                    break;
                }
            }
            drop(feeder_work_sender);
            info!("Feeder thread finished");
        });

        let mut worker_handles = Vec::with_capacity(worker_count);
        for worker_id in 0..worker_count {
            let worker_receiver = work_receiver.clone();
            let worker_sender = result_sender.clone();
            let repo_path = self.path.clone();
            let max_file_size = config.max_file_size;

            let handle = thread::spawn(move || {
                debug!("Worker {worker_id} started");
                Self::worker_task(
                    worker_id,
                    worker_receiver,
                    worker_sender,
                    repo_path,
                    max_file_size,
                );
                debug!("Worker {worker_id} finished");
            });
            worker_handles.push(handle);
        }

        drop(work_receiver);
        drop(result_sender);

        let mut file_results = Vec::new();
        let mut total_files_processed = 0;
        let mut total_files_skipped = 0;
        let mut total_files_errored = 0;
        let mut errors = Vec::new();
        let mut messages_received = 0;

        // Use timeout-based result collection to prevent hanging
        loop {
            let timeout = Duration::from_secs(RESULT_TIMEOUT_SECS);
            match result_receiver.recv_timeout(timeout) {
                Ok(result_msg) => {
                    messages_received += 1;

                    match &result_msg {
                        ResultMessage::Success(file_result) => {
                            let file_extension =
                                IndexingStats::extract_extension(&file_result.file_path);
                            stats.increment_file_type_processed(&file_extension);
                            total_files_processed += 1;
                        }
                        ResultMessage::Skipped(file_path, _) => {
                            let file_extension = IndexingStats::extract_extension(file_path);
                            stats.increment_file_type_skipped(&file_extension);
                            total_files_skipped += 1;
                        }
                        ResultMessage::Error(file_path, _) => {
                            let file_extension = IndexingStats::extract_extension(file_path);
                            stats.increment_file_type_errored(&file_extension);
                            total_files_errored += 1;
                        }
                    }

                    if messages_received % PROGRESS_UPDATE_INTERVAL == 0 {
                        let progress_pct = stats.progress_percentage(total_files);
                        let completed = stats.total_files_processed();
                        info!(
                            "🔄 Progress: {:.1}% ({}/{} files) - {} processed, {} skipped, {} errors",
                            progress_pct,
                            completed,
                            total_files,
                            stats.files_processed(),
                            stats.files_skipped(),
                            stats.files_errored()
                        );
                    }

                    match result_msg {
                        ResultMessage::Success(file_result) => {
                            file_results.push(file_result);
                        }
                        ResultMessage::Skipped(file_path, reason) => {
                            debug!("Skipped {file_path}: {reason}");
                        }
                        ResultMessage::Error(file_path, error_msg) => {
                            errors.push((file_path.clone(), error_msg.clone()));
                            error!("Error processing {file_path}: {error_msg}");
                        }
                    }

                    if messages_received >= total_files {
                        info!("All {total_files} files processed, finishing result collection");
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    warn!(
                        "Result collection timeout after {RESULT_TIMEOUT_SECS}s. Received {messages_received}/{total_files} messages. Checking if workers are still alive..."
                    );

                    let mut active_workers = 0;
                    for handle in &worker_handles {
                        if !handle.is_finished() {
                            active_workers += 1;
                        }
                    }

                    if active_workers == 0 {
                        warn!("No active workers remaining, breaking from result collection");
                        break;
                    } else {
                        info!("{active_workers} workers still active, continuing to wait...");
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    info!("Result channel closed, all workers finished");
                    break;
                }
            }
        }

        info!("Waiting for feeder thread to complete...");
        feeder_handle.join().map_err(|_| "Feeder thread panicked")?;

        info!(
            "Waiting for {} worker threads to complete...",
            worker_handles.len()
        );
        for (i, handle) in worker_handles.into_iter().enumerate() {
            handle
                .join()
                .map_err(|_| format!("Worker thread {i} panicked"))?;
        }

        let total_processing_time = start_time.elapsed();

        info!(
            "✅ Repository indexing completed for '{}' in {:?}",
            self.name, total_processing_time
        );
        info!(
            "📊 Final results: {:.1}% complete - {} processed, {} skipped, {} errors",
            stats.progress_percentage(total_files),
            stats.files_processed(),
            stats.files_skipped(),
            stats.files_errored()
        );

        let file_type_stats = stats.format_file_type_stats();
        if !file_type_stats.trim().is_empty() {
            info!("📁 File type breakdown:\n{file_type_stats}");
        }

        Ok(RepositoryIndexingResult {
            repository_name: self.name.clone(),
            repository_path: self.path.clone(),
            file_results,
            total_files_processed,
            total_files_skipped,
            total_files_errored,
            total_processing_time,
            errors,
            graph_data: None,
            writer_result: None,
            database_path: None,
            database_loaded: false,
        })
    }

    /// Analyze processed files, write graph data to Parquet files, and load into Kuzu database
    pub fn analyze_and_write_graph_data(
        &self,
        indexing_result: &mut RepositoryIndexingResult,
        output_directory: &str,
        database_path: Option<&str>,
    ) -> Result<(), String> {
        info!(
            "Starting analysis and writing phase for repository: {}",
            self.name
        );
        let start_time = Instant::now();

        let analysis_service = AnalysisService::new(self.name.clone(), self.path.clone());

        let graph_data = analysis_service
            .analyze_results(&indexing_result.file_results)
            .map_err(|e| format!("Analysis failed: {e}"))?;

        info!(
            "Analysis completed: {} files, {} definitions, {} relationships",
            graph_data.file_nodes.len(),
            graph_data.definition_nodes.len(),
            graph_data.file_definition_relationships.len()
        );

        let writer_service = WriterService::new(output_directory)
            .map_err(|e| format!("Failed to create writer service: {e}"))?;

        let mut node_id_generator = NodeIdGenerator::new();

        let writer_result = writer_service
            .write_graph_data(&graph_data, &mut node_id_generator)
            .map_err(|e| format!("Writing failed: {e}"))?;

        let analysis_duration = start_time.elapsed();
        info!(
            "✅ Analysis and writing completed in {:?}. Parquet files created: {}",
            analysis_duration,
            writer_result.files_written.len()
        );

        indexing_result.graph_data = Some(graph_data);
        indexing_result.writer_result = Some(writer_result);

        if let Some(db_path) = database_path {
            info!("Loading graph data into Kuzu database at: {db_path}");
            match self.load_into_database(output_directory, db_path) {
                Ok(_) => {
                    info!("✅ Successfully loaded graph data into Kuzu database");
                    indexing_result.database_path = Some(db_path.to_string());
                    indexing_result.database_loaded = true;
                }
                Err(e) => {
                    warn!("⚠️ Failed to load graph data into database: {e}");
                    indexing_result.database_path = Some(db_path.to_string());
                    indexing_result.database_loaded = false;
                }
            }
        }

        Ok(())
    }
    /// Full repository processing pipeline: discover, index, analyze, and write
    pub fn process_files_full<F: FileSource>(
        &self,
        file_source: F,
        config: &IndexingConfig,
        output_directory: &str,
    ) -> Result<RepositoryIndexingResult, String> {
        self.process_files_full_with_database(file_source, config, output_directory, None)
    }

    pub fn process_files_full_with_database<F: FileSource>(
        &self,
        file_source: F,
        config: &IndexingConfig,
        output_directory: &str,
        database_path: Option<&str>,
    ) -> Result<RepositoryIndexingResult, String> {
        let mut indexing_result = self.index_files(file_source, config)?;
        self.analyze_and_write_graph_data(&mut indexing_result, output_directory, database_path)?;
        Ok(indexing_result)
    }

    // pub struct GraphData {
    //     /// Directory nodes to be written to directories.parquet
    //     pub directory_nodes: Vec<DirectoryNode>,
    //     /// File nodes to be written to files.parquet
    //     pub file_nodes: Vec<FileNode>,
    //     /// Definition nodes to be written to definitions.parquet
    //     pub definition_nodes: Vec<DefinitionNode>,
    //     /// Directory relationships to be written to directory_relationships.parquet
    //     pub directory_relationships: Vec<DirectoryRelationship>,
    //     /// File-to-definition relationships to be written to file_definition_relationships.parquet
    //     pub file_definition_relationships: Vec<FileDefinitionRelationship>,
    //     /// Definition-to-definition relationships to be written to definition_relationships.parquet
    //     pub definition_relationships: Vec<DefinitionRelationship>,
    // }

    // pub fn reindex_repository(
    //     &mut self,
    //     config: &IndexingConfig,
    //     database_path: Option<&str>,
    // ) -> Result<RepositoryReindexingResult, String> {
    //     // Step 1: Discover files
    //     self.discover_files(config)?;

    //     let status = self.gitalisk_repo.get_status().map_err(|e| e.to_string())?;

    //     // Deleted includes: deleted, deleted (w/o --cached)
    //     let workspace_path = Path::new(&self.gitalisk_repo.workspace_path);

    //     let deleted_file_paths = status
    //         .iter()
    //         .filter(|file| {
    //             file.status.index == StatusCode::Deleted || file.status.worktree == StatusCode::Deleted
    //         })
    //         .map(|file| {
    //             let full_path = workspace_path.join(&file.path);
    //             full_path.strip_prefix(workspace_path)
    //                 .unwrap_or(&full_path)
    //                 .to_string_lossy()
    //                 .replace('\\', "/")
    //         })
    //         .collect::<Vec<_>>();

    //     // get the files that are in both (Note: this doesn't account for deleted files, which will be handled separately)
    //     let files_in_both = self
    //         .files
    //         .iter()
    //         .filter(|file| {
    //             status
    //                 .iter()
    //                 .any(|status| status.path == file.path.to_string_lossy().to_string())
    //         })
    //         .cloned()
    //         .collect::<Vec<_>>();

    //     // reassign self.files to files_in_both clone
    //     self.files = files_in_both.clone();

    //     for file in &self.files {
    //         println!("changed file from self.files after reassigning: {:?}", file);
    //     }

    //     // Step 2: Index repository (parse and process files)
    //     let indexing_result = self.index_repository(config)?;

    //     // Create analysis service
    //     let analysis_service =
    //         AnalysisService::new(self.name.clone(), self.gitalisk_repo.path.clone());

    //     // Analyze the file processing results to create graph data
    //     let graph_data = analysis_service
    //         .analyze_results(&indexing_result.file_results)
    //         .map_err(|e| format!("Analysis failed: {}", e))?;

    //     let db_path = database_path.expect("Database path is required");
    //     let database =
    //         Database::new(db_path, SystemConfig::default()).expect("Failed to create database");
    //     let connection = KuzuConnection::new(&database, db_path.to_string())
    //         .expect("Failed to create connection");

    //     // Build the file paths condition for the query
    //     let file_paths: Vec<String> = files_in_both
    //         .iter()
    //         .map(|file| {
    //             let path_str = file.path.to_string_lossy();
    //             if path_str.starts_with(&self.gitalisk_repo.path) {
    //                 path_str[self.gitalisk_repo.path.len()..]
    //                     .trim_start_matches('/')
    //                     .to_string()
    //             } else {
    //                 path_str.into_owned()
    //             }
    //         })
    //         .collect();

    //     let file_paths_query = file_paths
    //         .iter()
    //         .map(|path| format!("'{}'", path))
    //         .collect::<Vec<_>>()
    //         .join(", ");

    //     println!("file_paths: {:?}", file_paths);

    //     // GET DEFINITIONS only from modified files
    //     let query = format!(
    //         "MATCH (n:DefinitionNode) 
    //          WHERE n.primary_file_path IN [{}] 
    //          RETURN n",
    //         file_paths_query
    //     );

    //     let result = connection.query(&query).expect("Failed to execute query");
    //     let kuzu_definitions: Vec<DefinitionNodeFromKuzu> = result
    //         .filter_map(|row| {
    //             if let Value::Node(_node_val) = &row[0] {
    //                 Some(DefinitionNodeFromKuzu::from_kuzu_node(&row[0]))
    //             } else {
    //                 None
    //             }
    //         })
    //         .collect();

    //     // DIFF DEFINITIONS
    //     let mut flattened_definitions: Vec<DefinitionNode> = Vec::new();
    //     for def in &graph_data.definition_nodes {
    //         for file_location in &def.file_locations {
    //             let flattened_definition = DefinitionNode {
    //                 fqn: def.fqn.clone(),
    //                 definition_type: def.definition_type.clone(),
    //                 name: def.name.clone(),
    //                 file_locations: vec![file_location.clone()],
    //             };
    //             flattened_definitions.push(flattened_definition);
    //         }
    //     }

    //     // Find changed definitions (existing in both but with different byte ranges)
    //     let changed_definitions = flattened_definitions
    //         .iter()
    //         .filter(|def| {
    //             if let Some(kuzu_def) = kuzu_definitions.iter().find(|kuzu_def| {
    //                 kuzu_def.fqn == def.fqn
    //                     && kuzu_def.primary_file_path == def.file_locations[0].file_path
    //             }) {
    //                 // Only keep if the byte range is different
    //                 let file_location = &def.file_locations[0];
    //                 kuzu_def.primary_start_byte != file_location.start_byte as i64
    //                     || kuzu_def.primary_end_byte != file_location.end_byte as i64
    //             } else {
    //                 false
    //             }
    //         })
    //         .cloned()
    //         .collect::<Vec<_>>();

    //     // Find added definitions (exist in new but not in kuzu)
    //     let added_definitions = flattened_definitions
    //         .iter()
    //         .filter(|def| {
    //             !kuzu_definitions.iter().any(|kuzu_def| {
    //                 kuzu_def.fqn == def.fqn
    //                     && kuzu_def.primary_file_path == def.file_locations[0].file_path
    //             })
    //         })
    //         .cloned()
    //         .collect::<Vec<_>>();

    //     let added_or_changed_definitions =
    //         [added_definitions.clone(), changed_definitions.clone()].concat();

    //     // Find removed definitions (exist in kuzu but not in new)
    //     let removed_definitions = kuzu_definitions
    //         .iter()
    //         .filter(|kuzu_def| {
    //             !flattened_definitions.iter().any(|def| {
    //                 def.fqn == kuzu_def.fqn
    //                     && def.file_locations[0].file_path == kuzu_def.primary_file_path
    //             })
    //         })
    //         .cloned()
    //         .collect::<Vec<_>>();

    //     // println!("changed_definitions: {:?}", changed_definitions);
    //     // println!("added_definitions: {:?}", added_definitions);
    //     // println!("removed_definitions: {:?}", removed_definitions);

    //     let definition_count = connection.definition_count(&file_paths);
    //     println!("definition_count: {:?}", definition_count);

    //     // Handle deleted files
    //     if !deleted_file_paths.is_empty() {
    //         println!("Deleting {} deleted files", deleted_file_paths.len());

    //         // Build deleted file paths condition for the delete query
    //         let deleted_paths_query = deleted_file_paths
    //             .iter()
    //             .map(|file| format!("'{}'", file))
    //             .collect::<Vec<_>>()
    //             .join(", ");

    //         // Delete the nodes and their relationships
    //         let delete_query = format!(
    //             "MATCH (n:DefinitionNode) 
    //              WHERE n.primary_file_path IN [{}] 
    //              DETACH DELETE n",
    //             deleted_paths_query
    //         );

    //         connection
    //             .query(&delete_query)
    //             .expect("Failed to delete deleted files");

    //         println!("Successfully deleted {} deleted files", deleted_file_paths.len());
    //     }

    //     // Handle removed definitions first
    //     if !removed_definitions.is_empty() {
    //         println!("Removing {} definitions", removed_definitions.len());

    //         // Build FQNs condition for the delete query
    //         let fqns = removed_definitions
    //             .iter()
    //             .map(|def| format!("'{}'", def.fqn))
    //             .collect::<Vec<_>>()
    //             .join(", ");

    //         // Delete the nodes and their relationships
    //         let delete_query = format!(
    //             "MATCH (n:DefinitionNode) 
    //              WHERE n.fqn IN [{}] AND n.primary_file_path IN [{}]
    //              DETACH DELETE n",
    //             fqns, file_paths_query
    //         );

    //         connection
    //             .query(&delete_query)
    //             .expect("Failed to delete removed definitions");

    //         println!(
    //             "Successfully removed definitions: {:?}",
    //             removed_definitions
    //                 .iter()
    //                 .map(|d| &d.fqn)
    //                 .collect::<Vec<_>>()
    //         );
    //     }

    //     // Handle added or changed definitions
    //     if !added_or_changed_definitions.is_empty() {
    //         println!(
    //             "Updating {} definitions",
    //             added_or_changed_definitions.len()
    //         );

    //         // Process all changed definitions in a single batch operation
    //         let definitions_params: Vec<String> = added_or_changed_definitions
    //             .iter()
    //             .map(|def| {
    //                 let file_location = &def.file_locations[0];
    //                 format!(
    //                     "{{fqn: '{}', primary_file_path: '{}', name: '{}', definition_type: '{:?}', primary_start_byte: {}, primary_end_byte: {}, primary_line_number: {}, total_locations: 1}}",
    //                     def.fqn,
    //                     file_location.file_path,
    //                     def.name,
    //                     def.definition_type,
    //                     file_location.start_byte,
    //                     file_location.end_byte,
    //                     file_location.line_number
    //                 )
    //             })
    //             .collect();

    //         let batch_merge_query = format!(
    //             "UNWIND [{}] as props
    //              MERGE (n:DefinitionNode {{fqn: props.fqn, primary_file_path: props.primary_file_path}})
    //              ON MATCH SET
    //                 n.name = props.name,
    //                 n.definition_type = props.definition_type,
    //                 n.primary_start_byte = props.primary_start_byte,
    //                 n.primary_end_byte = props.primary_end_byte,
    //                 n.primary_line_number = props.primary_line_number
    //              ON CREATE SET
    //                 n.name = props.name,
    //                 n.definition_type = props.definition_type,
    //                 n.primary_start_byte = props.primary_start_byte,
    //                 n.primary_end_byte = props.primary_end_byte,
    //                 n.primary_line_number = props.primary_line_number,
    //                 n.total_locations = props.total_locations",
    //             definitions_params.join(", ")
    //         );

    //         connection
    //             .query(&batch_merge_query)
    //             .expect("Failed to merge definitions in batch");

    //         let definition_count_after = connection.definition_count(&file_paths);
    //         println!("definition_count_after: {:?}", definition_count_after);
    //     }

    //     Ok(RepositoryReindexingResult {
    //         repository_name: self.name.clone(),
    //         repository_path: self.gitalisk_repo.path.clone(),
    //         database_path: database_path.map(|s| s.to_string()),
    //         database_loaded: false,
    //         file_results: Vec::new(),
    //         total_files_processed: 0,
    //         total_files_skipped: 0,
    //     })
    // }

    /// Load Parquet data into Kuzu database
    fn load_into_database(
        &self,
        parquet_directory: &str,
        database_path: &str,
    ) -> Result<(), String> {
        info!("Initializing Kuzu database and loading graph data...");

        let config = DatabaseConfig::new(database_path)
            .with_buffer_size(512 * 1024 * 1024)
            .with_compression(true);

        let database = KuzuConnection::create_database(config)
            .map_err(|e| format!("Failed to create database: {e:?}"))?;

        let connection_manager = KuzuConnection::new(&database, database_path.to_string())
            .map_err(|e| format!("Failed to create database connection: {e:?}"))?;

        let schema_manager = SchemaManager::new();
        schema_manager
            .initialize_schema(&connection_manager)
            .map_err(|e| format!("Failed to initialize database schema: {e:?}"))?;

        schema_manager
            .import_graph_data(&connection_manager, parquet_directory)
            .map_err(|e| format!("Failed to import graph data: {e:?}"))?;

        match schema_manager.get_schema_stats(&connection_manager) {
            Ok(stats) => {
                info!("Database loading completed successfully:");
                info!("{stats}");
            }
            Err(e) => {
                warn!("Failed to get database statistics: {e:?}");
            }
        }

        Ok(())
    }

    fn worker_task(
        worker_id: usize,
        work_receiver: Receiver<WorkMessage>,
        result_sender: Sender<ResultMessage>,
        repo_path: String,
        max_file_size: usize,
    ) {
        while let Ok(work_msg) = work_receiver.recv() {
            match work_msg {
                WorkMessage::ProcessFile(file_info) => {
                    let result =
                        Self::process_single_file_info(file_info, &repo_path, max_file_size);

                    let result_msg = match result {
                        Ok(file_result) => ResultMessage::Success(file_result),
                        Err(ProcessingError::Skipped(file_path, reason)) => {
                            ResultMessage::Skipped(file_path, reason)
                        }
                        Err(ProcessingError::Error(file_path, error_msg)) => {
                            ResultMessage::Error(file_path, error_msg)
                        }
                    };

                    if result_sender.send(result_msg).is_err() {
                        error!("Worker {worker_id}: Result channel closed");
                        break;
                    }
                }
            }
        }
    }

    fn process_single_file_info(
        file_info: FileInfo,
        repo_path: &str,
        max_file_size: usize,
    ) -> Result<FileProcessingResult, ProcessingError> {
        let file_path = file_info.path.to_string_lossy().to_string();

        let full_path = if file_path.starts_with(repo_path) {
            file_path.clone()
        } else {
            format!("{repo_path}/{file_path}")
        };

        let metadata = std::fs::metadata(&full_path).map_err(|e| {
            ProcessingError::Error(file_path.clone(), format!("Failed to read metadata: {e}"))
        })?;

        if metadata.len() as usize > max_file_size {
            return Err(ProcessingError::Skipped(
                file_path.clone(),
                format!("File too large: {} bytes", metadata.len()),
            ));
        }

        let content = std::fs::read_to_string(&full_path).map_err(|e| {
            ProcessingError::Error(file_path.clone(), format!("Failed to read file: {e}"))
        })?;

        process_file_info(file_info, &content)
            .map_err(|e| ProcessingError::Error(file_path, e.to_string()))
    }
}

#[derive(Debug)]
enum ProcessingError {
    Skipped(String, String), // file_path, reason
    Error(String, String),   // file_path, error_message
}
