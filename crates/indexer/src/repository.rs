use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};
use std::sync::{Arc, Mutex};
use crossbeam_channel::{bounded, Receiver, Sender, RecvTimeoutError};
use log::{debug, error, info, warn};
use gitalisk_core::repository::gitalisk_repository::CoreGitaliskRepository;
// Simplified imports - file processing is now handled by the File module

use crate::file::File;

// Constants for channel capacity and threading
const DEFAULT_WORKER_THREADS: usize = 8;
const WORK_QUEUE_CAPACITY: usize = 10000; // Increased capacity
const RESULT_QUEUE_CAPACITY: usize = 10000; // Increased capacity
const PROGRESS_UPDATE_INTERVAL: usize = 50; // Update progress every 50 files
const RESULT_TIMEOUT_SECS: u64 = 30; // Timeout for result collection

/// Progress tracking for repository indexing
#[derive(Debug, Clone)]
pub struct IndexingProgress {
    pub total_files: usize,
    pub processed: usize,
    pub skipped: usize,
    pub errored: usize,
}

impl IndexingProgress {
    pub fn new(total_files: usize) -> Self {
        Self {
            total_files,
            processed: 0,
            skipped: 0,
            errored: 0,
        }
    }

    pub fn completed(&self) -> usize {
        self.processed + self.skipped + self.errored
    }

    pub fn progress_percentage(&self) -> f64 {
        if self.total_files == 0 {
            100.0
        } else {
            (self.completed() as f64 / self.total_files as f64) * 100.0
        }
    }
}

/// Core repository structure that manages file discovery and parallel processing
#[derive(Debug, Clone)]
pub struct Repository {
    /// Gitalisk repository for file discovery and git operations
    pub gitalisk_repo: CoreGitaliskRepository,
    /// Repository name for identification
    pub name: String,
    /// Files discovered in the repository
    pub files: Vec<File>,
}

/// Configuration for repository indexing
#[derive(Debug, Clone)]
pub struct IndexingConfig {
    /// Number of worker threads to use (0 means auto-detect)
    pub worker_threads: usize,
    /// Supported file extensions to process
    pub file_extensions: Vec<String>,
    /// Maximum file size to process (in bytes)
    pub max_file_size: usize,
    /// Whether to skip files in .gitignore
    pub respect_gitignore: bool,
}

impl Default for IndexingConfig {
    fn default() -> Self {
        Self {
            worker_threads: 0, // Auto-detect
            file_extensions: vec![
                "rb".to_string(),
                "py".to_string(), 
                "js".to_string(),
                "ts".to_string(),
            ],
            max_file_size: 5_000_000, // 5MB
            respect_gitignore: true,
        }
    }
}

// Re-export from file module
pub use crate::file::{FileProcessingResult, ProcessingStats};

/// Aggregated results from repository indexing
pub struct RepositoryIndexingResult {
    pub repository_name: String,
    pub repository_path: String,
    pub file_results: Vec<FileProcessingResult>,
    pub total_files_processed: usize,
    pub total_files_skipped: usize,
    pub total_files_errored: usize,
    pub total_processing_time: Duration,
    pub errors: Vec<(String, String)>, // (file_path, error_message)
}

/// Internal messages for worker communication
enum WorkMessage {
    ProcessFile(String), // file_path
}

/// Internal messages for result collection
enum ResultMessage {
    Success(FileProcessingResult),
    Skipped(String, String), // file_path, reason
    Error(String, String),   // file_path, error_message
}

impl Repository {
    /// Create a new repository from a gitalisk repository
    pub fn new(gitalisk_repo: CoreGitaliskRepository) -> Self {
        let name = gitalisk_repo.path
            .split('/')
            .last()
            .unwrap_or("unknown")
            .to_string();
        
        Self {
            gitalisk_repo,
            name,
            files: Vec::new(),
        }
    }

    /// Create a new repository with a custom name
    pub fn with_name(gitalisk_repo: CoreGitaliskRepository, name: String) -> Self {
        Self {
            gitalisk_repo,
            name,
            files: Vec::new(),
        }
    }

    /// Get the repository path
    pub fn path(&self) -> &str {
        &self.gitalisk_repo.path
    }

    /// Get the workspace path
    pub fn workspace_path(&self) -> &str {
        &self.gitalisk_repo.workspace_path
    }

    /// Discover files in the repository using gitalisk
    pub fn discover_files(&mut self, config: &IndexingConfig) -> Result<(), String> {
        info!("Discovering files in repository: {}", self.name);
        let start_time = Instant::now();

        // Use gitalisk to find repository files
        let file_paths = self.gitalisk_repo.find_repo_files()
            .map_err(|e| format!("Failed to discover files: {}", e))?;

        // Filter files based on configuration
        let filtered_files: Vec<String> = file_paths
            .into_iter()
            .filter(|path| self.should_process_file(path, config))
            .collect();

        // Convert to File structs (we'll load content during processing)
        self.files = filtered_files
            .into_iter()
            .map(|path| File::new_empty(path))
            .collect();

        let discovery_time = start_time.elapsed();
        info!(
            "Discovered {} files in repository '{}' in {:?}",
            self.files.len(),
            self.name,
            discovery_time
        );

        Ok(())
    }

    /// Index the repository by processing all discovered files in parallel
    pub fn index_repository(&self, config: &IndexingConfig) -> Result<RepositoryIndexingResult, String> {
        let start_time = Instant::now();
        info!("Starting repository indexing for: {}", self.name);

        if self.files.is_empty() {
            warn!("No files to process in repository: {}", self.name);
            return Ok(RepositoryIndexingResult {
                repository_name: self.name.clone(),
                repository_path: self.gitalisk_repo.path.clone(),
                file_results: Vec::new(),
                total_files_processed: 0,
                total_files_skipped: 0,
                total_files_errored: 0,
                total_processing_time: start_time.elapsed(),
                errors: Vec::new(),
            });
        }

        // Determine worker thread count
        let worker_count = if config.worker_threads == 0 {
            std::cmp::min(num_cpus::get(), DEFAULT_WORKER_THREADS)
        } else {
            config.worker_threads
        };

        let total_files = self.files.len();
        info!("Processing {} files using {} worker threads", total_files, worker_count);

        // Create progress tracker
        let progress = Arc::new(Mutex::new(IndexingProgress::new(total_files)));

        // Create channels for work distribution and result collection
        let (work_sender, work_receiver) = bounded::<WorkMessage>(WORK_QUEUE_CAPACITY.max(total_files));
        let (result_sender, result_receiver) = bounded::<ResultMessage>(RESULT_QUEUE_CAPACITY);

        // Spawn feeder thread to distribute work
        let files_to_process: Vec<String> = self.files.iter().map(|f| f.path().to_string()).collect();
        let feeder_work_sender = work_sender;
        let feeder_handle = thread::spawn(move || {
            info!("Feeder thread started, distributing {} files", files_to_process.len());
            for file_path in files_to_process {
                if feeder_work_sender.send(WorkMessage::ProcessFile(file_path)).is_err() {
                    error!("Work channel closed unexpectedly");
                    break;
                }
            }
            drop(feeder_work_sender);
            info!("Feeder thread finished");
        });

        // Spawn worker threads
        let mut worker_handles = Vec::with_capacity(worker_count);
        for worker_id in 0..worker_count {
            let worker_receiver = work_receiver.clone();
            let worker_sender = result_sender.clone();
            let repo_path = self.gitalisk_repo.path.clone();
            let max_file_size = config.max_file_size;

            let handle = thread::spawn(move || {
                debug!("Worker {} started", worker_id);
                Self::worker_task(worker_id, worker_receiver, worker_sender, repo_path, max_file_size);
                debug!("Worker {} finished", worker_id);
            });
            worker_handles.push(handle);
        }

        // Drop the original channels from main thread
        drop(work_receiver);
        drop(result_sender);

        // Collect results with progress tracking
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
                    
                    // Update progress
                    {
                        let mut prog = progress.lock().unwrap();
                        match &result_msg {
                            ResultMessage::Success(_) => {
                                prog.processed += 1;
                                total_files_processed += 1;
                            }
                            ResultMessage::Skipped(_, _) => {
                                prog.skipped += 1;
                                total_files_skipped += 1;
                            }
                            ResultMessage::Error(_, _) => {
                                prog.errored += 1;
                                total_files_errored += 1;
                            }
                        }

                        // Log progress every PROGRESS_UPDATE_INTERVAL messages
                        if messages_received % PROGRESS_UPDATE_INTERVAL == 0 {
                            info!(
                                "🔄 Progress: {:.1}% ({}/{} files) - {} processed, {} skipped, {} errors",
                                prog.progress_percentage(),
                                prog.completed(),
                                prog.total_files,
                                prog.processed,
                                prog.skipped,
                                prog.errored
                            );
                        }
                    }

                    // Process the result
                    match result_msg {
                        ResultMessage::Success(file_result) => {
                            file_results.push(file_result);
                        }
                        ResultMessage::Skipped(file_path, reason) => {
                            debug!("Skipped {}: {}", file_path, reason);
                        }
                        ResultMessage::Error(file_path, error_msg) => {
                            errors.push((file_path.clone(), error_msg.clone()));
                            error!("Error processing {}: {}", file_path, error_msg);
                        }
                    }

                    // Check if we've processed all files
                    if messages_received >= total_files {
                        info!("All {} files processed, finishing result collection", total_files);
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    warn!(
                        "Result collection timeout after {}s. Received {}/{} messages. Checking if workers are still alive...",
                        RESULT_TIMEOUT_SECS, messages_received, total_files
                    );
                    
                    // Check if any worker threads are still running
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
                        info!("{} workers still active, continuing to wait...", active_workers);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    info!("Result channel closed, all workers finished");
                    break;
                }
            }
        }

        // Wait for all threads to complete
        info!("Waiting for feeder thread to complete...");
        feeder_handle.join().map_err(|_| "Feeder thread panicked")?;
        
        info!("Waiting for {} worker threads to complete...", worker_handles.len());
        for (i, handle) in worker_handles.into_iter().enumerate() {
            handle.join().map_err(|_| format!("Worker thread {} panicked", i))?;
        }

        let total_processing_time = start_time.elapsed();
        
        // Final progress report
        let final_progress = progress.lock().unwrap();
        info!(
            "✅ Repository indexing completed for '{}' in {:?}",
            self.name, total_processing_time
        );
        info!(
            "📊 Final results: {:.1}% complete - {} processed, {} skipped, {} errors",
            final_progress.progress_percentage(),
            final_progress.processed,
            final_progress.skipped,
            final_progress.errored
        );

        Ok(RepositoryIndexingResult {
            repository_name: self.name.clone(),
            repository_path: self.gitalisk_repo.path.clone(),
            file_results,
            total_files_processed,
            total_files_skipped,
            total_files_errored,
            total_processing_time,
            errors,
        })
    }

    /// Worker thread task for processing files
    fn worker_task(
        worker_id: usize,
        work_receiver: Receiver<WorkMessage>,
        result_sender: Sender<ResultMessage>,
        repo_path: String,
        max_file_size: usize,
    ) {
        while let Ok(work_msg) = work_receiver.recv() {
            match work_msg {
                WorkMessage::ProcessFile(file_path) => {
                    let result = Self::process_single_file(&file_path, &repo_path, max_file_size);
                    
                    let result_msg = match result {
                        Ok(file_result) => ResultMessage::Success(file_result),
                        Err(ProcessingError::Skipped(reason)) => ResultMessage::Skipped(file_path, reason),
                        Err(ProcessingError::Error(error_msg)) => ResultMessage::Error(file_path, error_msg),
                    };

                    if result_sender.send(result_msg).is_err() {
                        error!("Worker {}: Result channel closed", worker_id);
                        break;
                    }
                }
            }
        }
    }

    /// Process a single file through the File processing logic
    fn process_single_file(
        file_path: &str,
        repo_path: &str,
        max_file_size: usize,
    ) -> Result<FileProcessingResult, ProcessingError> {
        // Construct full file path
        let full_path = if file_path.starts_with(repo_path) {
            file_path.to_string()
        } else {
            format!("{}/{}", repo_path, file_path)
        };

        // Check file size
        let metadata = std::fs::metadata(&full_path)
            .map_err(|e| ProcessingError::Error(format!("Failed to read metadata: {}", e)))?;
        
        if metadata.len() as usize > max_file_size {
            return Err(ProcessingError::Skipped(format!("File too large: {} bytes", metadata.len())));
        }

        // Read file content
        let content = std::fs::read_to_string(&full_path)
            .map_err(|e| ProcessingError::Error(format!("Failed to read file: {}", e)))?;

        // Use the file processing logic
        let file = File::new(file_path.to_string(), content);
        file.process().map_err(|e| ProcessingError::Error(e.to_string()))
    }

    /// Check if a file should be processed based on configuration
    fn should_process_file(&self, file_path: &str, config: &IndexingConfig) -> bool {
        // Check file extension
        let path_buf = PathBuf::from(file_path);
        if let Some(extension) = path_buf.extension().and_then(|ext| ext.to_str()) {
            if !config.file_extensions.iter().any(|ext| ext == extension) {
                return false;
            }
        } else {
            return false; // Skip files without extensions
        }

        // Additional filtering could be added here
        // (e.g., gitignore patterns, hidden files, etc.)
        
        true
    }
}

/// Internal error types for file processing
#[derive(Debug)]
enum ProcessingError {
    Skipped(String),
    Error(String),
}