use anyhow::{Result, Context};
use crossbeam_channel::{unbounded, Receiver, Sender};
use gitlab_code_parser::{
    parser::{parse_code, SupportedLang, load_rules_from_yaml},
    ruby::{
        definitions::{find_definitions, DefinitionMatch},
        references::{find_references, ReferenceMatch},
    },
    rules::{run_rules, MatchInfo},
    RUBY_RULES,
};
use ignore::{DirEntry, WalkBuilder, WalkParallel, WalkState};
use log::{debug, error, info, warn};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}},
    thread,
    time::Instant,
};
// Need these imports because DefinitionMatch/ReferenceMatch contain Nodes which use these types
use ast_grep_core::StrDoc;
use ast_grep_language::SupportLang;
// Import RuleConfig
use ast_grep_config::RuleConfig;

// Define a struct to hold results from file processing - improved to hold only what's needed
#[derive(Debug)]
struct FileAnalysisResult {
    file_path: PathBuf,
    // Store FQNs as owned strings to avoid lifetime issues and improve thread safety
    definitions: Vec<(String, String)>, // (FQN, rule_id)
    references: Vec<(String, String, String)>, // (matched_text, origin_fqn, rule_id)
}

// Define worker message type
enum WorkerMessage {
    FileResult(FileAnalysisResult),
    Error(PathBuf, String),
}

// Global stats counters
struct ScanStats {
    files_processed: AtomicUsize,
    files_skipped: AtomicUsize,
    files_errored: AtomicUsize,
    definitions_found: AtomicUsize,
    references_found: AtomicUsize,
}

impl ScanStats {
    fn new() -> Self {
        Self {
            files_processed: AtomicUsize::new(0),
            files_skipped: AtomicUsize::new(0),
            files_errored: AtomicUsize::new(0),
            definitions_found: AtomicUsize::new(0),
            references_found: AtomicUsize::new(0),
        }
    }
}

fn main() -> Result<()> {
    env_logger::init();
    let start_time = Instant::now();

    // --- Configuration ---
    let target_directory = PathBuf::from("/Users/angelo.rivera/gitlab/gdk/gitlab");
    let max_trace_depth = 5;
    // Limit the number of worker threads for the walker
    let num_workers = num_cpus::get().saturating_sub(1).max(1); 
    
    info!(
        "Starting scan in '{}' using {} walker threads",
        target_directory.display(),
        num_workers
    );

    // Create channel for results
    let (result_sender, result_receiver) = unbounded();
    
    // Initialize shared statistics
    let stats = Arc::new(ScanStats::new());
    
    // --- Load Rules Once ---
    info!("Loading Ruby rules...");
    let lang = SupportedLang::Ruby; // Assuming Ruby for now
    let rules = Arc::new(load_rules_from_yaml(&RUBY_RULES, lang));
    info!("Loaded {} Ruby rules.", rules.len());
    // ---------------------

    // Build the walker
    let walker = build_walker(&target_directory, num_workers)?;
    
    // Clone stats for the walker thread
    let stats_clone = Arc::clone(&stats);
    
    // Clone result sender for walker thread
    let sender_clone = result_sender.clone();
    // Clone rules Arc for walker thread
    let rules_clone = Arc::clone(&rules);

    // --- Start File Discovery and Processing ---
    let walker_handle = thread::spawn(move || {
        run_parallel_walker(walker, sender_clone, stats_clone, rules_clone, max_trace_depth);
        // Drop sender when done to signal end of processing
        drop(result_sender);
    });

    // --- In-Memory Storage for Results ---
    let mut all_definitions = Vec::new();
    let mut all_references = Vec::new();
    
    // --- Process Results ---
    info!("Main thread processing results...");
    for message in result_receiver {
        match message {
            WorkerMessage::FileResult(result) => {
                debug!("Adding results from: {}", result.file_path.display());
                all_definitions.extend(result.definitions);
                all_references.extend(result.references);
            }
            WorkerMessage::Error(path, err_msg) => {
                error!("Error processing file {}: {}", path.display(), err_msg);
            }
        }
    }

    // --- Wait for Walker ---
    walker_handle.join().expect("Walker thread panicked");

    // --- Final Stats ---
    let duration = start_time.elapsed();
    let files_processed = stats.files_processed.load(Ordering::Relaxed);
    let files_skipped = stats.files_skipped.load(Ordering::Relaxed);
    let files_errored = stats.files_errored.load(Ordering::Relaxed);
    let all_defs = stats.definitions_found.load(Ordering::Relaxed);
    let all_refs = stats.references_found.load(Ordering::Relaxed);
    
    info!("----------------------------------------");
    info!("Scan Complete!");
    info!("Processed: {} files, Skipped: {}, Errors: {}", 
        files_processed, files_skipped, files_errored);
    info!("Found {} definitions and {} references", all_defs, all_refs);
    info!("Total scan time: {:.2?}", duration);
    
    // Calculate processing rate
    if duration.as_secs() > 0 {
        let files_per_sec = files_processed as f64 / duration.as_secs_f64();
        info!("Processing rate: {:.1} files/second", files_per_sec);
    }
    info!("----------------------------------------");

    // Print some sample results
    if !all_definitions.is_empty() {
        info!("Sample Definitions (up to 5):");
        for (fqn, rule_id) in all_definitions.iter().take(5) {
            info!("  - FQN: {}, Rule: {}", fqn, rule_id);
        }
    }
    if !all_references.is_empty() {
        info!("Sample References (up to 5):");
        for (matched, origin, rule_id) in all_references.iter().take(5) {
            info!("  - Match: '{}', Origin: {}, Rule: {}", 
                 matched, origin, rule_id);
        }
    }

    Ok(())
}

/// Builds an optimized directory walker
fn build_walker(target_directory: &Path, num_threads: usize) -> Result<WalkParallel> {
    info!("Building walker with {} threads", num_threads);
    let walker = WalkBuilder::new(target_directory)
        .hidden(false) // Process hidden files
        .git_global(true) // Use global gitignore
        .git_ignore(true) // Use .gitignore
        .git_exclude(true) // Use .git/info/exclude
        .threads(num_threads) // Set number of threads explicitly
        .build_parallel();
    
    Ok(walker)
}

/// Runs the parallel walker with ast-grep's approach
fn run_parallel_walker(
    walker: WalkParallel,
    result_sender: Sender<WorkerMessage>,
    stats: Arc<ScanStats>,
    rules: Arc<Vec<RuleConfig<SupportLang>>>,
    max_trace_depth: usize
) {
    info!("Walker thread started.");
    walker.run(|| {
        let result_sender = result_sender.clone();
        let stats = Arc::clone(&stats);
        let rules = Arc::clone(&rules);
        
        Box::new(move |entry: Result<DirEntry, ignore::Error>| {
            match entry {
                Ok(entry) => {
                    let path = entry.path();
                    debug!("Walker examining: {}", path.display());
                    if !entry.file_type().map_or(false, |ft| ft.is_file()) {
                        return WalkState::Continue;
                    }
                    
                    let path_buf = path.to_path_buf();
                    if path_buf.extension().map_or(false, |ext| ext == "rb") {
                        debug!("Identified Ruby file: {}", path_buf.display());
                        match process_file_optimized(&path_buf, &rules, max_trace_depth) {
                            Ok(Some(result)) => {
                                debug!("Successfully processed: {}", path_buf.display());
                                stats.files_processed.fetch_add(1, Ordering::Relaxed);
                                stats.definitions_found.fetch_add(result.definitions.len(), Ordering::Relaxed);
                                stats.references_found.fetch_add(result.references.len(), Ordering::Relaxed);
                                
                                if result_sender.send(WorkerMessage::FileResult(result)).is_err() {
                                    error!("Failed to send result. Receiver dropped.");
                                    return WalkState::Quit;
                                }
                            }
                            Ok(None) => {
                                debug!("Skipped (no matches/empty): {}", path_buf.display());
                                stats.files_skipped.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(e) => {
                                error!("Error processing {}: {}", path_buf.display(), e);
                                stats.files_errored.fetch_add(1, Ordering::Relaxed);
                                if result_sender.send(WorkerMessage::Error(path_buf, e.to_string())).is_err() {
                                    error!("Failed to send error. Receiver dropped.");
                                    return WalkState::Quit;
                                }
                            }
                        }
                    } else {
                        stats.files_skipped.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Err(err) => {
                    error!("Error walking directory: {}", err);
                    stats.files_errored.fetch_add(1, Ordering::Relaxed);
                }
            }
            WalkState::Continue
        })
    });
    info!("Walker thread finished.");
}

/// Optimized file processing function
/// - Avoids lifetimes by immediately extracting owned data
/// - Reduces memory usage by processing data in smaller chunks
fn process_file_optimized(
    file_path: &Path, 
    rules: &Arc<Vec<RuleConfig<SupportLang>>>,
    max_trace_depth: usize
) -> Result<Option<FileAnalysisResult>> {
    debug!("Starting process_file_optimized for {}", file_path.display());
    // Skip non-Ruby files
    if file_path.extension().map_or(true, |ext| ext != "rb") {
        debug!("Exiting process_file_optimized (not Ruby): {}", file_path.display());
        return Ok(None);
    }
    
    // Read file with better error handling
    let code = fs::read_to_string(file_path)
        .with_context(|| format!("Failed to read file {}", file_path.display()))?;
    
    // Skip empty files early
    if code.trim().is_empty() {
        return Ok(None);
    }
    
    let lang = SupportedLang::Ruby;
    
    // Parse and run rules
    let grep = parse_code(&code, lang);
    let rule_refs: Vec<_> = rules.iter().collect();
    let all_matches = run_rules(&grep, &rule_refs, Some(file_path.to_str().unwrap_or("")));
    
    // If no matches, return early
    if all_matches.is_empty() {
        return Ok(None);
    }
    
    // Extract definitions and references
    let definitions_analysis = find_definitions(&all_matches, &grep);
    let references_analysis = find_references(&all_matches, &grep, max_trace_depth);
    
    // Convert to owned data immediately to avoid lifetime issues
    let mut definitions = Vec::with_capacity(definitions_analysis.len());
    let mut references = Vec::with_capacity(references_analysis.len());
    
    // Extract only what we need from definitions
    for def in definitions_analysis {
        let fqn_str = def.fqn.as_ref()
            .map(|f| f.to_string())
            .unwrap_or_else(|| "[No FQN]".to_string());
        
        let rule_id = def.match_info.rule_id.clone();
        definitions.push((fqn_str, rule_id));
    }
    
    // Extract only what we need from references
    for refer in references_analysis {
        let matched_text = refer.match_info.matched
            .lines().next().unwrap_or("")
            .trim().to_string();
            
        let origin_fqn = refer.origin_fqn.as_ref()
            .map(|f| f.to_string())
            .unwrap_or_else(|| "[Unresolved]".to_string());
            
        let rule_id = refer.match_info.rule_id.clone();
        references.push((matched_text, origin_fqn, rule_id));
    }
    
    // Create result with owned data
    let result = FileAnalysisResult {
        file_path: file_path.to_path_buf(),
        definitions,
        references,
    };
    
    debug!("Finished process_file_optimized successfully for {}", file_path.display());
    Ok(Some(result))
}
