use anyhow::{Context, Result};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use clap::Parser;
use crossbeam_channel::{bounded, Receiver, Sender};
use csv::Writer;
use gitlab_code_parser::{
    parser::{load_rules_from_yaml, parse_code, SupportedLang},
    ruby::{
        definitions::find_definitions,
        references::find_references,
    },
    rules::run_rules,
    RUBY_RULES,
};
use ignore::{DirEntry, WalkBuilder, WalkParallel, WalkState};
use log::{debug, error, info, warn};
use memmap2::Mmap;
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{atomic::{AtomicUsize, Ordering}, Arc},
    thread,
    time::Instant,
};
// Import MatchInfo from the parser
use gitlab_code_parser::rules::MatchInfo;

// --- Constants ---
const MAX_FILE_SIZE: usize = 5_000_000; // 5 MB limit
const MAX_LINE_COUNT: usize = 200_000; // 200k lines limit
const DEFAULT_WORKER_CAP: usize = 12; // Default cap for walker threads
const CHANNEL_CAPACITY: usize = 100; // Capacity for the results channel
const MIN_FILE_SIZE: usize = 10; // Skip files smaller than 10 bytes

// --- CLI Arguments ---
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Cli {
    /// Directory to scan
    #[arg(default_value = ".")]
    target_directory: PathBuf,

    /// Max depth for reference tracing
    #[arg(long, default_value_t = 5)]
    max_trace_depth: usize,

    /// Number of walker threads (0 means num_cpus capped at DEFAULT_WORKER_CAP)
    #[arg(short, long, default_value_t = 0)]
    threads: usize,

    /// Output CSV file for definitions
    #[arg(long, default_value = "definitions.csv")]
    definitions_output: PathBuf,

    /// Output CSV file for references
    #[arg(long, default_value = "references.csv")]
    references_output: PathBuf,

    /// Output file for skipped files
    #[arg(long, default_value = "skipped_files.log")]
    skipped_output: PathBuf,
}

// --- Data Structures ---

// Restore structure to hold definition and reference data (owned)
#[derive(Debug)]
struct FileAnalysisResult {
    file_path: String,
    definitions: Vec<(String, String)>, // (FQN, rule_id)
    references: Vec<(String, String, String)>, // (matched_text, origin_fqn, rule_id)
}

// Messages for communication
enum WorkerMessage {
    Result(FileAnalysisResult),
    Skipped(PathBuf, String),
    Error(PathBuf, String),
}

// --- Statistics Tracking ---
#[derive(Default)]
struct ScanStats {
    files_discovered: AtomicUsize,
    files_sent_to_process: AtomicUsize,
    files_processed_ok: AtomicUsize,
    files_skipped_size: AtomicUsize,
    files_skipped_lines: AtomicUsize,
    files_skipped_empty: AtomicUsize,
    files_skipped_nomatch: AtomicUsize,
    files_errored: AtomicUsize,
    definitions_found: AtomicUsize,
    references_found: AtomicUsize,
}

// --- Main Logic ---
fn main() -> Result<()> {
    env_logger::init();
    let start_time = Instant::now();
    let cli = Cli::parse();

    // Determine number of walker threads
    let num_workers = if cli.threads == 0 {
        num_cpus::get().min(DEFAULT_WORKER_CAP)
    } else {
        cli.threads
    };

    info!(
        "Starting full scan in '{}' using {} walker threads",
        cli.target_directory.display(),
        num_workers
    );

    // Load rules once
    info!("Loading Ruby rules...");
    let lang = SupportedLang::Ruby;
    let rules: Arc<Vec<RuleConfig<SupportLang>>> = Arc::new(load_rules_from_yaml(&RUBY_RULES, lang));
    info!("Loaded {} Ruby rules.", rules.len());

    // Create bounded channel
    let (result_sender, result_receiver) = bounded(CHANNEL_CAPACITY);

    // Initialize shared statistics
    let stats = Arc::new(ScanStats::default());

    // --- Clone Sender for Walker BEFORE moving original to Writer ---
    let walker_sender = result_sender.clone();

    // --- CSV Writer Thread ---
    let writer_stats = Arc::clone(&stats);
    let writer_defs_path = cli.definitions_output.clone();
    let writer_refs_path = cli.references_output.clone();
    let writer_skipped_path = cli.skipped_output.clone();
    let writer_handle = thread::spawn(move || -> Result<()> {
        info!("Writer thread started.");
        let mut def_writer = Writer::from_path(&writer_defs_path)
            .with_context(|| format!("Failed to create definitions CSV writer for {}", writer_defs_path.display()))?;
        let mut ref_writer = Writer::from_path(&writer_refs_path)
             .with_context(|| format!("Failed to create references CSV writer for {}", writer_refs_path.display()))?;
        let skipped_file = File::create(&writer_skipped_path)
             .with_context(|| format!("Failed to create skipped files log at {}", writer_skipped_path.display()))?;
        let mut skipped_writer = BufWriter::new(skipped_file);

        // Write CSV Headers
        def_writer.write_record(["file_path", "fqn", "rule_id"])?;
        ref_writer.write_record(["file_path", "matched_text", "origin_fqn", "rule_id"])?;

        let mut processed_count = 0; // Local counter for flushing & logging
        let mut current_processed = 0; // Track count for logging

        for message in result_receiver {
            match message {
                WorkerMessage::Result(result) => {
                    processed_count += 1;
                    current_processed = writer_stats.files_processed_ok.fetch_add(1, Ordering::Relaxed) + 1; // Update count
                    let def_count = result.definitions.len();
                    let ref_count = result.references.len();
                    writer_stats.definitions_found.fetch_add(def_count, Ordering::Relaxed);
                    writer_stats.references_found.fetch_add(ref_count, Ordering::Relaxed);

                    debug!("Writer received results for {} (Defs: {}, Refs: {})", result.file_path, def_count, ref_count);

                    for (fqn, rule_id) in result.definitions {
                        def_writer.write_record([&result.file_path, &fqn, &rule_id])?;
                    }
                    for (matched, origin, rule_id) in result.references {
                        ref_writer.write_record([&result.file_path, &matched, &origin, &rule_id])?;
                    }
                }
                WorkerMessage::Skipped(path, reason) => {
                     writeln!(skipped_writer, "SKIPPED,{}: {}", reason, path.display())?;
                }
                WorkerMessage::Error(path, err_msg) => {
                    writer_stats.files_errored.fetch_add(1, Ordering::Relaxed);
                    writeln!(skipped_writer, "ERROR,{}: {}", path.display(), err_msg)?;
                }
            }
             // Flush periodically and log progress more frequently
            if processed_count % 100 == 0 { // Log every 100 files processed by writer
                info!("Writer processed {} files so far... (Defs: {}, Refs: {})",
                    current_processed,
                    writer_stats.definitions_found.load(Ordering::Relaxed),
                    writer_stats.references_found.load(Ordering::Relaxed)
                );
                def_writer.flush()?;
                ref_writer.flush()?;
                skipped_writer.flush()?;
            }
        }
        // Final flush
        def_writer.flush()?;
        ref_writer.flush()?;
        skipped_writer.flush()?;
        info!("Writer thread finished. Processed a total of {} files.", current_processed);
        Ok(())
    });

    // --- File Walker Thread ---
    let walker_stats = Arc::clone(&stats);
    let walker_rules = Arc::clone(&rules);
    let walker_target = cli.target_directory.clone();
    let walker_max_depth = cli.max_trace_depth;

    let walker_handle = thread::spawn(move || {
        info!("Walker thread started.");
        let walker = build_walker(&walker_target, num_workers);
        run_parallel_walker(walker, walker_sender, walker_stats, walker_rules, walker_max_depth);
        info!("Walker thread finished processing.");
    });

    // --- Wait for Threads --- 
    // Walker finishes first, closing the channel
    walker_handle.join().expect("Walker thread panicked");
    info!("Walker thread joined.");
    // Writer finishes when the channel is empty and closed
    match writer_handle.join().expect("CSV Writer thread panicked") {
        Ok(_) => info!("CSV writer finished successfully."),
        Err(e) => error!("CSV writer failed: {}", e),
    }
    info!("CSV Writer thread joined.");

    // --- Final Stats ---
    let duration = start_time.elapsed();
    info!("----------------------------------------");
    info!("Scan Complete!");
    info!("Discovered: {} files", stats.files_discovered.load(Ordering::Relaxed));
    info!("Sent for Processing: {} files", stats.files_sent_to_process.load(Ordering::Relaxed));
    info!("Successfully Processed: {} files", stats.files_processed_ok.load(Ordering::Relaxed));
    info!("Skipped (Too Large Size): {} files", stats.files_skipped_size.load(Ordering::Relaxed));
    info!("Skipped (Too Many Lines): {} files", stats.files_skipped_lines.load(Ordering::Relaxed));
    info!("Skipped (Empty): {} files", stats.files_skipped_empty.load(Ordering::Relaxed));
    info!("Skipped (No Matches): {} files", stats.files_skipped_nomatch.load(Ordering::Relaxed));
    info!("Errored: {} files", stats.files_errored.load(Ordering::Relaxed));
    info!("Found {} definitions and {} references",
        stats.definitions_found.load(Ordering::Relaxed),
        stats.references_found.load(Ordering::Relaxed));
    info!("Total scan time: {:.2?}", duration);

    if duration.as_secs_f64() > 0.0 {
        let files_per_sec = stats.files_processed_ok.load(Ordering::Relaxed) as f64 / duration.as_secs_f64();
        info!("Processing rate: {:.1} files/second", files_per_sec);
    }
    info!("Results written to {} and {}", cli.definitions_output.display(), cli.references_output.display());
    info!("Skipped/Errored file details in {}", cli.skipped_output.display());
    info!("----------------------------------------");

    Ok(())
}

// --- Helper Functions ---

/// Builds the directory walker
fn build_walker(target_directory: &Path, num_threads: usize) -> WalkParallel {
    info!("Building walker with {} threads for {}", num_threads, target_directory.display());
    WalkBuilder::new(target_directory)
        .hidden(false)
        .git_global(true)
        .git_ignore(true)
        .git_exclude(true)
        .threads(num_threads)
        .build_parallel()
}

/// Runs the parallel walker, sending files/errors to the result channel
fn run_parallel_walker(
    walker: WalkParallel,
    result_sender: Sender<WorkerMessage>,
    stats: Arc<ScanStats>,
    rules: Arc<Vec<RuleConfig<SupportLang>>>,
    max_trace_depth: usize,
) {
    walker.run(|| {
        // Clone necessary Arcs and sender for the closure
        let result_sender = result_sender.clone();
        let stats = Arc::clone(&stats);
        let rules = Arc::clone(&rules);

        Box::new(move |entry: Result<DirEntry, ignore::Error>| {
            match entry {
                Ok(entry) => {
                    stats.files_discovered.fetch_add(1, Ordering::Relaxed);
                    let path = entry.path();
                    if !entry.file_type().map_or(false, |ft| ft.is_file()) {
                        return WalkState::Continue;
                    }

                    let path_buf = path.to_path_buf();
                    if path_buf.extension().map_or(false, |ext| ext == "rb") {
                        stats.files_sent_to_process.fetch_add(1, Ordering::Relaxed);
                        debug!("Processing Ruby file: {}", path_buf.display());
                        match process_file(&path_buf, &rules, &stats, max_trace_depth) {
                            Ok(ProcessOutcome::Success(result)) => {
                                if result_sender.send(WorkerMessage::Result(result)).is_err() {
                                    error!("Result channel closed unexpectedly.");
                                    return WalkState::Quit;
                                }
                            }
                            Ok(ProcessOutcome::Skipped(reason)) => {
                                if result_sender.send(WorkerMessage::Skipped(path_buf, reason)).is_err() {
                                     error!("Result channel closed unexpectedly.");
                                    return WalkState::Quit;
                                }
                            }
                            Err(e) => {
                                error!("Error in process_file for {}: {}", path_buf.display(), e);
                                if result_sender.send(WorkerMessage::Error(path_buf, e.to_string())).is_err() {
                                    error!("Result channel closed unexpectedly.");
                                    return WalkState::Quit;
                                }
                            }
                        }
                    } // else: ignore non-ruby files silently
                }
                Err(err) => {
                    error!("Error during directory walk: {}", err);
                    // Attempt to send error, but don't quit walker if channel closed
                    let _ = result_sender.send(WorkerMessage::Error(PathBuf::from("WALK_ERROR"), err.to_string()));
                    stats.files_errored.fetch_add(1, Ordering::Relaxed);
                }
            }
            WalkState::Continue
        })
    });
}

// Enum to represent outcomes of processing a file
enum ProcessOutcome {
    Success(FileAnalysisResult),
    Skipped(String),
}

/// Processes a file fully using memory mapping
fn process_file(
    file_path: &Path,
    rules: &Arc<Vec<RuleConfig<SupportLang>>>,
    stats: &Arc<ScanStats>,
    max_trace_depth: usize,
) -> Result<ProcessOutcome> {
    debug!("Attempting full processing for file: {}", file_path.display());

    // 1. Open the file
    let file = File::open(file_path)
        .with_context(|| format!("Failed to open file {}", file_path.display()))?;

    // 2. Check metadata (size)
    let metadata = file.metadata()
        .with_context(|| format!("Failed to get metadata for {}", file_path.display()))?;
    let file_size = metadata.len() as usize;

    if file_size < MIN_FILE_SIZE { // Check minimum size
        stats.files_skipped_empty.fetch_add(1, Ordering::Relaxed);
        return Ok(ProcessOutcome::Skipped("File too small".to_string()));
    }
    if file_size > MAX_FILE_SIZE {
        stats.files_skipped_size.fetch_add(1, Ordering::Relaxed);
        return Ok(ProcessOutcome::Skipped(format!("File size {} > {}", file_size, MAX_FILE_SIZE)));
    }

    // 3. Memory map the file
    // Using unsafe is required by mmap, but it's generally safe for read-only access.
    let mmap = unsafe { Mmap::map(&file)? };

    // Treat the mmap slice as a string slice - POTENTIAL ISSUE if not valid UTF-8
    // For robustness, consider UTF-8 validation or lossy conversion if necessary.
    // Tree-sitter itself often handles raw bytes, but our subsequent processing might expect UTF-8.
    let code: &str = match std::str::from_utf8(&mmap) {
        Ok(s) => s,
        Err(e) => {
            warn!("File {} is not valid UTF-8: {}. Skipping.", file_path.display(), e);
            stats.files_errored.fetch_add(1, Ordering::Relaxed); // Count as error
            return Ok(ProcessOutcome::Skipped("Invalid UTF-8".to_string()));
        }
    };

    // 4. Check line count (more expensive)
    let line_count = code.lines().count();
    if line_count > MAX_LINE_COUNT {
        stats.files_skipped_lines.fetch_add(1, Ordering::Relaxed);
        return Ok(ProcessOutcome::Skipped(format!("Line count {} > {}", line_count, MAX_LINE_COUNT)));
    }

    // 5. Parse and run rules (passing the &str slice from mmap)
    let lang = SupportedLang::Ruby;
    let grep = parse_code(code, lang); // parse_code takes &str
    let rule_refs: Vec<_> = rules.iter().collect();
    let file_path_str = file_path.to_string_lossy();
    let all_matches = run_rules(&grep, &rule_refs, Some(&file_path_str));

    if all_matches.is_empty() {
        stats.files_skipped_nomatch.fetch_add(1, Ordering::Relaxed);
        return Ok(ProcessOutcome::Skipped("No matches found".to_string()));
    }

    // 6. Extract definitions and references
    let definitions_analysis = find_definitions(&all_matches, &grep);
    let references_analysis = find_references(&all_matches, &grep, max_trace_depth);

    // 7. Convert to owned data (remains the same)
    let mut definitions = Vec::with_capacity(definitions_analysis.len());
    for def in definitions_analysis {
        let fqn_str = def.fqn.as_ref().map(|f| f.to_string()).unwrap_or_else(|| "[No FQN]".to_string());
        definitions.push((fqn_str, def.match_info.rule_id.clone()));
    }
    let mut references = Vec::with_capacity(references_analysis.len());
    for refer in references_analysis {
        let matched_text = refer.match_info.matched.lines().next().unwrap_or("").trim().to_string();
        let origin_fqn = refer.origin_fqn.as_ref().map(|f| f.to_string()).unwrap_or_else(|| "[Unresolved]".to_string());
        references.push((matched_text, origin_fqn, refer.match_info.rule_id.clone()));
    }

    debug!("Successfully extracted defs/refs from {}", file_path.display());
    Ok(ProcessOutcome::Success(FileAnalysisResult {
        file_path: file_path_str.into_owned(),
        definitions,
        references,
    }))
}
