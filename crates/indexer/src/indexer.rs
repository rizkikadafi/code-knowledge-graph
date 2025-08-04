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
use database::kuzu::database::KuzuDatabase;
use database::kuzu::schema::SchemaManager;
use gitalisk_core::repository::gitalisk_repository::FileInfo;
use log::{debug, error, info, warn};
use std::path::Path;
use std::time::{Duration, Instant};
use futures::stream::{self, StreamExt};
use tokio::fs;
use tokio::task;

// Simplified imports - file processing is now handled by the File module
use crate::analysis::{AnalysisService, types::GraphData};
use crate::database::changes::KuzuChanges;
use database::kuzu::config::DatabaseConfig;

use crate::parsing::processor::{FileProcessor, ProcessingResult};
use crate::project::source::FileSource;
use crate::writer::{WriterResult, WriterService};

use crate::database::utils::NodeIdGenerator;
pub use crate::parsing::changes::{FileChanges, FileChangesPathType};
pub use crate::parsing::processor::{
    ErroredFile, FileProcessingResult, ProcessingStage, ProcessingStats, SkippedFile,
};
use crate::project::source::ChangesFileSource;



type ParseFilesResult = (
    Vec<FileProcessingResult>,
    Vec<SkippedFile>,
    Vec<ErroredFile>,
    Vec<(String, String)>,
);

#[derive(Debug, Clone, Copy)]
pub struct IndexingConfig {
    pub worker_threads: usize,
    pub max_file_size: usize,
    pub respect_gitignore: bool,
    pub small_file_threshold: usize,
    pub batch_size: usize,
    pub max_concurrent_batches: usize,
}

impl Default for IndexingConfig {
    fn default() -> Self {
        Self {
            worker_threads: 0,
            max_file_size: 5_000_000,
            respect_gitignore: true,
            small_file_threshold: 50_000, // 50KB
            batch_size: 50,               // Files per batch
            max_concurrent_batches: 4,    // Number of concurrent batches
        }
    }
}

pub struct RepositoryIndexingResult {
    pub total_processing_time: Duration,
    pub repository_name: String,
    pub repository_path: String,
    pub file_results: Vec<FileProcessingResult>,
    pub skipped_files: Vec<SkippedFile>,
    pub errored_files: Vec<ErroredFile>,
    pub errors: Vec<(String, String)>, // Kept for backward compatibility
    pub graph_data: Option<GraphData>,
    pub writer_result: Option<WriterResult>,
    pub database_path: Option<String>,
    pub database_loaded: bool,
}

pub struct RepositoryReindexingResult {
    pub total_processing_time: Duration,
    pub repository_name: String,
    pub repository_path: String,
    pub file_results: Vec<FileProcessingResult>,
    pub skipped_files: Vec<SkippedFile>,
    pub errored_files: Vec<ErroredFile>,
    pub errors: Vec<(String, String)>, // Kept for backward compatibility
    pub graph_data: Option<GraphData>,
    pub writer_result: Option<WriterResult>,
    pub database_path: Option<String>,
    pub database_loaded: bool,
}

#[derive(Debug)]
pub enum AnalyzeAndWriteErrors {
    FailedToLoadDatabase(String),
    FailedToAnalyze(String),
    FailedToWrite(String),
}

#[derive(Debug)]
pub enum FatalIndexingError {
    FailedToGetFiles(String),
    FailedToProcessFiles(String),
    FailedToAnalyze(AnalyzeAndWriteErrors),
    FailedToWrite(AnalyzeAndWriteErrors),
    FailedToLoadDatabase(AnalyzeAndWriteErrors),
    FailedToSyncChanges(String),
}

impl std::fmt::Display for FatalIndexingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FatalIndexingError::FailedToGetFiles(msg) => write!(f, "Failed to get files: {msg}"),
            FatalIndexingError::FailedToProcessFiles(msg) => {
                write!(f, "Failed to process files: {msg}")
            }
            FatalIndexingError::FailedToAnalyze(err) => write!(f, "Failed to analyze: {err:?}"),
            FatalIndexingError::FailedToWrite(err) => write!(f, "Failed to write: {err:?}"),
            FatalIndexingError::FailedToLoadDatabase(err) => {
                write!(f, "Failed to load database: {err:?}")
            }
            FatalIndexingError::FailedToSyncChanges(msg) => {
                write!(f, "Failed to sync changes: {msg}")
            }
        }
    }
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

    /// FIXME: SEPARATE THIS INTO A SEPARATE MODULE/EXECUTOR
    pub async fn index_files<F: FileSource>(
        &self,
        database: &KuzuDatabase,
        output_directory: &str,
        database_path: &str,
        file_source: F,
        config: &IndexingConfig,
    ) -> Result<RepositoryIndexingResult, FatalIndexingError> {
        let start_time = Instant::now();
        info!("Starting repository indexing for: {}", self.name);

        let files = file_source
            .get_files(config)
            .map_err(|e| FatalIndexingError::FailedToGetFiles(e.to_string()))?;

        let total_files = files.len();

        let (file_results, skipped_files, errored_files, errors) =
            self.parse_files(files, config).await?;

        let (graph_data, writer_result) = self.analyze_and_write_graph_data(
            database,
            &file_results,
            output_directory,
            database_path,
        )?;

        let file_results_len = file_results.len();
        let skipped_files_len = skipped_files.len();
        let errored_files_len = errored_files.len();

        let mut indexing_result = RepositoryIndexingResult {
            total_processing_time: start_time.elapsed(),
            repository_name: self.name.clone(),
            repository_path: self.path.clone(),
            file_results,
            skipped_files,
            errored_files,
            errors,
            graph_data: None,
            writer_result: None,
            database_path: None,
            database_loaded: false,
        };

        indexing_result.graph_data = Some(graph_data);
        indexing_result.writer_result = Some(writer_result);

        info!(
            "✅ Repository indexing completed for '{}' in {:?}",
            self.name, indexing_result.total_processing_time
        );
        info!(
            "📊 Final results: {:.1}% complete - {} processed, {} skipped, {} errors",
            (file_results_len as f64 / total_files as f64) * 100.0,
            file_results_len,
            skipped_files_len,
            errored_files_len
        );

        Ok(indexing_result)
    }

    pub async fn parse_files(
        &self,
        files: Vec<FileInfo>,
        config: &IndexingConfig,
    ) -> Result<ParseFilesResult, FatalIndexingError> {
        if files.is_empty() {
            return Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
        }

        self.parse_files_impl(files, config).await
    }

    async fn parse_files_impl(
        &self,
        files: Vec<FileInfo>,
        config: &IndexingConfig,
    ) -> Result<ParseFilesResult, FatalIndexingError> {
        let total_files = files.len();
        info!("Processing {total_files} files with async I/O and batching");

        // Classify files into small and large
        let (small_files, large_files) = self.classify_files(files, config).await;
        
        let small_file_count = small_files.len();
        let large_file_count = large_files.len();
        
        info!(
            "Classified files: {} small files (< {}KB), {} large files", 
            small_file_count,
            config.small_file_threshold / 1024,
            large_file_count
        );

        // Create batches for small files
        let batches = self.create_file_batches(small_files, config);
        info!("Created {} batches for small files", batches.len());

        let mut all_results = Vec::new();
        let mut all_skipped = Vec::new();
        let mut all_errored = Vec::new();
        let mut all_errors = Vec::new();

        // Process batches concurrently
        if !batches.is_empty() {
            let batch_stream = stream::iter(batches)
                .map(|batch| self.process_file_batch_async(batch, config))
                .buffer_unordered(config.max_concurrent_batches);

            let batch_results: Vec<_> = batch_stream.collect().await;
            
            for batch_result in batch_results {
                match batch_result {
                    Ok((results, skipped, errored, errors)) => {
                        all_results.extend(results);
                        all_skipped.extend(skipped);
                        all_errored.extend(errored);
                        all_errors.extend(errors);
                    }
                    Err(e) => {
                        error!("Batch processing failed: {e}");
                        return Err(e);
                    }
                }
            }
        }

        // Process large files individually
        if !large_files.is_empty() {
            let large_file_stream = stream::iter(large_files)
                .map(|file| self.process_single_file_async(file, config))
                .buffer_unordered(std::cmp::min(4, num_cpus::get()));

            let large_file_results: Vec<_> = large_file_stream.collect().await;
            
            for file_result in large_file_results {
                match file_result {
                    Ok(ProcessingResult::Success(result)) => all_results.push(result),
                    Ok(ProcessingResult::Skipped(skipped)) => all_skipped.push(skipped),
                    Ok(ProcessingResult::Error(errored)) => {
                        all_errors.push((errored.file_path.clone(), errored.error_message.clone()));
                        all_errored.push(errored);
                    }
                    Err(e) => {
                        error!("Large file processing failed: {e}");
                        return Err(FatalIndexingError::FailedToProcessFiles(e.to_string()));
                    }
                }
            }
        }

        let processed_count = all_results.len();
        let skipped_count = all_skipped.len();
        let error_count = all_errored.len();

        info!(
            "✅ Async processing completed: {} processed, {} skipped, {} errors",
            processed_count, skipped_count, error_count
        );

        Ok((all_results, all_skipped, all_errored, all_errors))
    }

    async fn classify_files(
        &self,
        files: Vec<FileInfo>,
        config: &IndexingConfig,
    ) -> (Vec<FileInfo>, Vec<FileInfo>) {
        let mut small_files = Vec::new();
        let mut large_files = Vec::new();

        // Get file sizes concurrently in chunks to avoid overwhelming the filesystem
        let chunk_size = 100;
        for chunk in files.chunks(chunk_size) {
            let size_futures = chunk.iter().map(|file| async {
                let full_path = if file.path.to_string_lossy().starts_with(&self.path) {
                    file.path.to_path_buf()
                } else {
                    Path::new(&self.path).join(&file.path)
                };

                match fs::metadata(&full_path).await {
                    Ok(metadata) => Some((file.clone(), metadata.len())),
                    Err(_) => None, // Will be handled as an error during processing
                }
            });

            let sizes: Vec<_> = futures::future::join_all(size_futures).await;
            
            for size_result in sizes {
                if let Some((file, size)) = size_result {
                    if size as usize <= config.small_file_threshold {
                        small_files.push(file);
                    } else {
                        large_files.push(file);
                    }
                }
            }
        }

        (small_files, large_files)
    }

    fn create_file_batches(&self, files: Vec<FileInfo>, config: &IndexingConfig) -> Vec<Vec<FileInfo>> {
        let mut batches = Vec::new();
        let mut current_batch = Vec::new();

        for file in files {
            current_batch.push(file);
            
            if current_batch.len() >= config.batch_size {
                batches.push(std::mem::take(&mut current_batch));
            }
        }

        // Add remaining files as final batch
        if !current_batch.is_empty() {
            batches.push(current_batch);
        }

        batches
    }

    async fn process_file_batch_async(
        &self,
        batch: Vec<FileInfo>,
        config: &IndexingConfig,
    ) -> Result<ParseFilesResult, FatalIndexingError> {
        let batch_size = batch.len();
        debug!("Processing batch of {} files", batch_size);

        // Read all files in the batch concurrently
        let read_futures = batch.into_iter().map(|file| {
            let repo_path = self.path.clone();
            let max_file_size = config.max_file_size;

            async move {
                let full_path = if file.path.to_string_lossy().starts_with(&repo_path) {
                    file.path.to_path_buf()
                } else {
                    Path::new(&repo_path).join(&file.path)
                };

                // Check file size first
                let metadata = match fs::metadata(&full_path).await {
                    Ok(metadata) => metadata,
                    Err(e) => {
                        return Err(ProcessingError::Error(
                            file.path.to_string_lossy().to_string(),
                            format!("Failed to read metadata: {e}")
                        ));
                    }
                };

                if metadata.len() as usize > max_file_size {
                    return Err(ProcessingError::Skipped(
                        file.path.to_string_lossy().to_string(),
                        format!("File too large: {} bytes", metadata.len()),
                    ));
                }

                // Read file content
                let content = match fs::read_to_string(&full_path).await {
                    Ok(content) => content,
                    Err(e) => {
                        return Err(ProcessingError::Error(
                            file.path.to_string_lossy().to_string(),
                            format!("Failed to read file: {e}")
                        ));
                    }
                };

                Ok((file, content))
            }
        });

        let file_contents: Vec<_> = futures::future::join_all(read_futures).await;

        // Process files in the batch using CPU threads
        let processing_tasks: Vec<_> = file_contents
            .into_iter()
            .map(|file_result| {
                task::spawn_blocking(move || {
                    match file_result {
                        Ok((file_info, content)) => {
                            let processor = FileProcessor::from_file_info(file_info, &content);
                            processor.process()
                        }
                        Err(ProcessingError::Skipped(file_path, reason)) => {
                            ProcessingResult::Skipped(SkippedFile {
                                file_path,
                                reason,
                                file_size: None,
                            })
                        }
                        Err(ProcessingError::Error(file_path, error_msg)) => {
                            ProcessingResult::Error(ErroredFile {
                                file_path,
                                error_message: error_msg,
                                error_stage: ProcessingStage::FileSystem,
                            })
                        }
                    }
                })
            })
            .collect();

        let processing_results = futures::future::join_all(processing_tasks).await;

        // Collect results
        let mut file_results = Vec::new();
        let mut skipped_files = Vec::new();
        let mut errored_files = Vec::new();
        let mut errors = Vec::new();

        for task_result in processing_results {
            match task_result {
                Ok(ProcessingResult::Success(result)) => file_results.push(result),
                Ok(ProcessingResult::Skipped(skipped)) => skipped_files.push(skipped),
                Ok(ProcessingResult::Error(errored)) => {
                    errors.push((errored.file_path.clone(), errored.error_message.clone()));
                    errored_files.push(errored);
                }
                Err(e) => {
                    error!("Task execution failed: {e}");
                    return Err(FatalIndexingError::FailedToProcessFiles(
                        format!("Batch processing task failed: {e}")
                    ));
                }
            }
        }

        debug!(
            "Batch processed: {} results, {} skipped, {} errors",
            file_results.len(),
            skipped_files.len(),
            errored_files.len()
        );

        Ok((file_results, skipped_files, errored_files, errors))
    }

    async fn process_single_file_async(
        &self,
        file: FileInfo,
        config: &IndexingConfig,
    ) -> Result<ProcessingResult, anyhow::Error> {
        let repo_path = self.path.clone();
        let max_file_size = config.max_file_size;
        
        // Read file asynchronously
        let (file_info, content) = {
            let full_path = if file.path.to_string_lossy().starts_with(&repo_path) {
                file.path.to_path_buf()
            } else {
                Path::new(&repo_path).join(&file.path)
            };

            let metadata = fs::metadata(&full_path).await?;
            
            if metadata.len() as usize > max_file_size {
                return Ok(ProcessingResult::Skipped(SkippedFile {
                    file_path: file.path.to_string_lossy().to_string(),
                    reason: format!("File too large: {} bytes", metadata.len()),
                    file_size: Some(metadata.len()),
                }));
            }

            let content = fs::read_to_string(&full_path).await?;
            (file, content)
        };

        // Process file in a blocking task
        let result = task::spawn_blocking(move || {
            let processor = FileProcessor::from_file_info(file_info, &content);
            processor.process()
        }).await?;

        Ok(result)
    }

    fn get_files<F: FileSource>(
        &self,
        file_source: F,
        config: &IndexingConfig,
    ) -> Result<Vec<FileInfo>, FatalIndexingError> {
        file_source
            .get_files(config)
            .map_err(|e| FatalIndexingError::FailedToGetFiles(e.to_string()))
    }

    /// Analyze processed files, write graph data to Parquet files, and load into Kuzu database
    /// FIXME: SEPARATE THIS INTO A SEPARATE MODULE/EXECUTOR
    pub fn analyze_and_write_graph_data(
        &self,
        database: &KuzuDatabase,
        file_results: &Vec<FileProcessingResult>,
        output_directory: &str,
        database_path: &str,
    ) -> Result<(GraphData, WriterResult), FatalIndexingError> {
        info!(
            "Starting analysis and writing phase for repository: {}",
            self.name
        );
        let start_time = Instant::now();

        let analysis_service = AnalysisService::new(self.name.clone(), self.path.clone());

        let graph_data = analysis_service
            .analyze_results(file_results)
            .map_err(|e| {
                FatalIndexingError::FailedToAnalyze(AnalyzeAndWriteErrors::FailedToAnalyze(
                    e.to_string(),
                ))
            })?;

        info!(
            "Analysis completed: {} files, {} definitions, {} imported symbols, {} relationships",
            graph_data.file_nodes.len(),
            graph_data.definition_nodes.len(),
            graph_data.imported_symbol_nodes.len(),
            graph_data.directory_relationships.len()
                + graph_data.file_definition_relationships.len()
                + graph_data.file_imported_symbol_relationships.len()
                + graph_data.definition_relationships.len()
                + graph_data.definition_imported_symbol_relationships.len()
        );

        let writer_service = WriterService::new(output_directory).map_err(|e| {
            FatalIndexingError::FailedToWrite(AnalyzeAndWriteErrors::FailedToWrite(e.to_string()))
        })?;

        let mut node_id_generator = NodeIdGenerator::new();

        let writer_result = writer_service
            .write_graph_data(&graph_data, &mut node_id_generator)
            .map_err(|e| {
                FatalIndexingError::FailedToWrite(AnalyzeAndWriteErrors::FailedToWrite(
                    e.to_string(),
                ))
            })?;

        let analysis_duration = start_time.elapsed();
        info!(
            "✅ Analysis and writing completed in {:?}. Parquet files created: {}",
            analysis_duration,
            writer_result.files_written.len()
        );

        info!("Loading graph data into Kuzu database at: {database_path}");
        self.load_into_database(database, output_directory, database_path)
            .map_err(|e| {
                FatalIndexingError::FailedToLoadDatabase(
                    AnalyzeAndWriteErrors::FailedToLoadDatabase(e.to_string()),
                )
            })?;

        Ok((graph_data, writer_result))
    }

    pub async fn process_files_full_with_database<F: FileSource>(
        &self,
        database: &KuzuDatabase,
        file_source: F,
        config: &IndexingConfig,
        output_directory: &str,
        database_path: &str,
    ) -> Result<RepositoryIndexingResult, FatalIndexingError> {
        let indexing_result = self.index_files(
            database,
            output_directory,
            database_path,
            file_source,
            config,
        ).await?;

        Ok(indexing_result)
    }

    pub async fn reindex_repository(
        &mut self,
        database: &KuzuDatabase,
        file_changes: FileChanges,
        config: &IndexingConfig,
        database_path: &str,
        output_path: &str,
    ) -> Result<RepositoryReindexingResult, FatalIndexingError> {
        let start_time = Instant::now();

        if !file_changes.has_changes() {
            warn!("No files to process in repository: {}", self.name);
            return Ok(RepositoryReindexingResult {
                total_processing_time: start_time.elapsed(),
                repository_name: self.name.clone(),
                repository_path: self.path.clone(),
                file_results: Vec::new(),
                skipped_files: Vec::new(),
                errored_files: Vec::new(),
                errors: Vec::new(),
                graph_data: None,
                writer_result: None,
                database_path: Some(database_path.to_string()),
                database_loaded: false,
            });
        }

        let database_instance = database.get_or_create_database(database_path, None);
        if database_instance.is_none() {
            return Err(FatalIndexingError::FailedToLoadDatabase(
                AnalyzeAndWriteErrors::FailedToLoadDatabase(format!(
                    "Failed to create database: {database_path}."
                )),
            ));
        } else {
            info!("Found database_instance for reindexing: {database_instance:?}");
        }
        let database_instance = database_instance.unwrap();

        let file_source = ChangesFileSource::new(&file_changes, self.path.clone());
        let files = self.get_files(file_source, config)?;

        let (file_results, skipped_files, errored_files, errors) =
            self.parse_files(files, config).await?;

        let analysis_service = AnalysisService::new(self.name.clone(), self.path.clone());

        let graph_data = analysis_service
            .analyze_results(&file_results)
            .map_err(|e| {
                FatalIndexingError::FailedToAnalyze(AnalyzeAndWriteErrors::FailedToAnalyze(
                    e.to_string(),
                ))
            })?;

        // Sync diff changes to kuzu
        let mut kuzu_syncer = KuzuChanges::new(
            &database_instance,
            file_changes,
            graph_data.clone(),
            &self.path,
            output_path,
        );

        kuzu_syncer
            .sync_changes()
            .map(|writer_result| RepositoryReindexingResult {
                total_processing_time: start_time.elapsed(),
                repository_name: self.name.clone(),
                repository_path: self.path.clone(),
                file_results,
                skipped_files,
                errored_files,
                errors,
                graph_data: None,
                writer_result: Some(writer_result),
                database_path: Some(database_path.to_string()),
                database_loaded: true,
            })
            .map_err(|e| FatalIndexingError::FailedToSyncChanges(e.to_string()))
    }

    /// Load Parquet data into Kuzu database
    /// FIXME: SEPARATE THIS INTO A SEPARATE MODULE/EXECUTOR
    fn load_into_database(
        &self,
        database: &KuzuDatabase,
        parquet_directory: &str,
        database_path: &str,
    ) -> Result<(), String> {
        info!("Initializing Kuzu database and loading graph data...");

        let config = DatabaseConfig::new(database_path)
            .with_buffer_size(512 * 1024 * 1024)
            .with_compression(true);

        let database_instance = database
            .force_new_database(database_path, Some(config))
            .ok_or(format!("Failed to create database: {database_path}."))?;

        let database_instance = database_instance;

        let schema_manager = SchemaManager::new(&database_instance);
        schema_manager
            .initialize_schema()
            .map_err(|e| format!("Failed to initialize database schema: {e:?}"))?;

        schema_manager
            .import_graph_data(parquet_directory)
            .map_err(|e| format!("Failed to import graph data: {e:?}"))?;

        match schema_manager.get_schema_stats() {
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


}

#[derive(Debug)]
enum ProcessingError {
    Skipped(String, String), // file_path, reason
    Error(String, String),   // file_path, error_message
}
