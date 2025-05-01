use anyhow::{Context, Result};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use clap::Parser;
use crossbeam_channel::{bounded, Receiver, Sender};
use csv::Writer;
use gitlab_code_parser::rules::MatchInfo;
use gitlab_code_parser::{
    parser::{load_rules_from_yaml, parse_code, SupportedLang},
    rules::run_rules,
    RubyAnalysisResult,
    RUBY_RULES,
};
use ignore::{DirEntry, WalkBuilder};
use log::{debug, error, info, warn};
use memmap2::Mmap;
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

// --- Constants ---
const MAX_FILE_SIZE: usize = 5_000_000; // 5 MB limit
const MAX_LINE_COUNT: usize = 2_000_000; // 2M lines limit
const DEFAULT_WORKER_CAP: usize = 100; // Default cap for worker threads
const WORK_QUEUE_CAPACITY: usize = 10000; // Capacity for the work distribution channel
const RESULT_CHANNEL_CAPACITY: usize = 10000; // Capacity for the results channel
const MIN_FILE_SIZE: usize = 1; // Skip files smaller than 10 bytes

// --- CLI Arguments ---
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Cli {
    /// Directory to scan
    #[arg(default_value = ".")]
    target_directory: PathBuf,

    /// Max depth for reference tracing
    #[arg(long, default_value_t = 2)]
    max_trace_depth: usize,

    /// Number of worker threads (0 means num_cpus capped at DEFAULT_WORKER_CAP)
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
    definitions: Vec<(String, String)>,        // (FQN, rule_id)
    references: Vec<(String, String, String)>, // (matched_text, origin_fqn, rule_id)
}

// Messages for communication (results channel)
enum WorkerMessage {
    Result(FileAnalysisResult),
    Skipped(PathBuf, String),
    Error(PathBuf, String),
}

// --- Statistics Tracking ---
#[derive(Default)]
struct ScanStats {
    files_discovered: AtomicUsize,
    files_collected: AtomicUsize,
    files_sent_to_process: AtomicUsize, // Incremented by worker before processing file from queue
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

    // Determine number of worker threads
    let num_workers = if cli.threads == 0 {
        num_cpus::get().min(DEFAULT_WORKER_CAP)
    } else {
        cli.threads
    };

    info!(
        "Starting scan in '{}' using {} worker threads",
        cli.target_directory.display(),
        num_workers
    );

    // Load rules once
    info!("Loading Ruby rules...");
    let lang = SupportedLang::Ruby;
    let rules: Arc<Vec<RuleConfig<SupportLang>>> =
        Arc::new(load_rules_from_yaml(&RUBY_RULES, lang));
    info!("Loaded {} Ruby rules.", rules.len());

    // Initialize shared statistics
    let stats = Arc::new(ScanStats::default());

    // --- 1. Collect Files ---
    info!("Collecting Ruby files to process...");
    let collection_start = Instant::now();
    let files_to_process = match collect_ruby_files(&cli.target_directory, &stats) {
        Ok(files) => files,
        Err(e) => {
            error!("Failed during file collection: {}", e);
            return Err(e);
        }
    };
    let collection_duration = collection_start.elapsed();
    let collected_count = files_to_process.len(); // Store count before moving
    info!(
        "Collected {} Ruby files in {:.2?}. Discovered: {} total.",
        collected_count,
        collection_duration,
        stats.files_discovered.load(Ordering::Relaxed)
    );

    if collected_count == 0 {
        warn!("No Ruby files found to process in the target directory.");
        print_final_stats(&stats, start_time.elapsed(), &cli);
        return Ok(());
    }

    // --- Create Channels ---
    // Channel for distributing work (file paths) to workers
    let (work_sender, work_receiver) = bounded::<PathBuf>(WORK_QUEUE_CAPACITY.max(collected_count));
    // Channel for collecting results from workers
    let (result_sender, result_receiver) = bounded::<WorkerMessage>(RESULT_CHANNEL_CAPACITY);

    // --- 2. Feeder Thread ---
    // This thread sends all collected file paths to the work channel
    let feeder_handle = {
        // Clone sender for the feeder thread
        let feeder_work_sender = work_sender;
        thread::spawn(move || {
            info!(
                "Feeder thread started, sending {} files to work queue.",
                files_to_process.len()
            );
            for file_path in files_to_process {
                if feeder_work_sender.send(file_path).is_err() {
                    error!("Feeder: Work channel closed unexpectedly. Stopping.");
                    break;
                }
            }
            // Crucially drop the sender when done to signal completion to workers
            drop(feeder_work_sender);
            info!("Feeder thread finished sending files.");
        })
    };

    // --- 3. CSV Writer Thread ---
    let writer_stats = Arc::clone(&stats);
    let writer_defs_path = cli.definitions_output.clone();
    let writer_refs_path = cli.references_output.clone();
    let writer_skipped_path = cli.skipped_output.clone();
    let writer_handle = thread::spawn(move || -> Result<()> {
        info!("Writer thread started.");
        let mut def_writer = Writer::from_path(&writer_defs_path).with_context(|| {
            format!(
                "Failed to create definitions CSV writer for {}",
                writer_defs_path.display()
            )
        })?;
        let mut ref_writer = Writer::from_path(&writer_refs_path).with_context(|| {
            format!(
                "Failed to create references CSV writer for {}",
                writer_refs_path.display()
            )
        })?;
        let skipped_file = File::create(&writer_skipped_path).with_context(|| {
            format!(
                "Failed to create skipped files log at {}",
                writer_skipped_path.display()
            )
        })?;
        let mut skipped_writer = BufWriter::new(skipped_file);

        // Write CSV Headers
        def_writer.write_record(["file_path", "fqn", "rule_id"])?;
        ref_writer.write_record(["file_path", "matched_text", "origin_fqn", "rule_id"])?;

        let mut processed_count = 0; // Local counter for flushing & logging
        let mut current_processed_ok = 0; // Track OK count for logging

        // This loop automatically ends when all result_senders are dropped
        for message in result_receiver {
            processed_count += 1; // Count messages received by writer
            match message {
                WorkerMessage::Result(result) => {
                    current_processed_ok = writer_stats
                        .files_processed_ok
                        .fetch_add(1, Ordering::Relaxed)
                        + 1; // Update OK count
                    let def_count = result.definitions.len();
                    let ref_count = result.references.len();
                    writer_stats
                        .definitions_found
                        .fetch_add(def_count, Ordering::Relaxed);
                    writer_stats
                        .references_found
                        .fetch_add(ref_count, Ordering::Relaxed);

                    debug!(
                        "Writer received results for {} (Defs: {}, Refs: {})",
                        result.file_path, def_count, ref_count
                    );

                    for (fqn, rule_id) in result.definitions {
                        def_writer.write_record([&result.file_path, &fqn, &rule_id])?;
                    }
                    for (matched, origin, rule_id) in result.references {
                        ref_writer.write_record([
                            &result.file_path,
                            &matched,
                            &origin,
                            &rule_id,
                        ])?;
                    }
                }
                WorkerMessage::Skipped(path, reason) => {
                    // Update specific skip counters happens in process_file
                    writeln!(skipped_writer, "SKIPPED,{}: {}", reason, path.display())?;
                }
                WorkerMessage::Error(path, err_msg) => {
                    writer_stats.files_errored.fetch_add(1, Ordering::Relaxed); // Increment error count here
                    writeln!(skipped_writer, "ERROR,{}: {}", path.display(), err_msg)?;
                }
            }
            // Flush periodically and log progress more frequently
            if processed_count % 100 == 0 {
                // Log every 100 messages processed by writer
                info!(
                    "Writer processed {} messages ({} files OK) so far... (Defs: {}, Refs: {})",
                    processed_count,
                    current_processed_ok, // Log the specific OK count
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
        info!(
            "Writer thread finished. Processed a total of {} messages ({} files OK).",
            processed_count, current_processed_ok
        );
        Ok(())
    });

    // --- 4. Worker Threads ---
    info!(
        "Spawning {} workers to process files from the queue...",
        num_workers
    );
    let mut worker_handles = Vec::with_capacity(num_workers);

    for i in 0..num_workers {
        // Clone necessary resources for each worker
        let worker_stats = Arc::clone(&stats);
        let worker_rules = Arc::clone(&rules);
        let worker_result_sender = result_sender.clone(); // Sender for results
        let worker_work_receiver = work_receiver.clone(); // Receiver for work items
        let worker_max_depth = cli.max_trace_depth;

        let handle = thread::spawn(move || {
            info!("Worker {} started.", i);
            // Pass the work receiver to the task function
            worker_task(
                worker_work_receiver,
                worker_rules,
                worker_stats,
                worker_result_sender, // Pass the result sender
                worker_max_depth,
            );
            info!("Worker {} finished.", i);
            // result sender is implicitly dropped when worker_task finishes
        });
        worker_handles.push(handle);
    }

    // Drop the original receivers and senders from the main thread
    // that were cloned for the workers/feeder.
    drop(work_receiver); // No longer needed in main
    drop(result_sender); // Crucial: allows writer thread to finish when workers are done

    info!("Main thread waiting for feeder and workers...");

    // --- 5. Wait for Threads ---
    feeder_handle.join().expect("Feeder thread panicked");
    info!("Feeder thread joined.");

    for handle in worker_handles {
        handle.join().expect("Worker thread panicked");
    }
    info!("All worker threads joined.");

    // Writer finishes when the result channel is empty and closed by all worker senders
    match writer_handle.join().expect("CSV Writer thread panicked") {
        Ok(_) => info!("CSV writer finished successfully."),
        Err(e) => error!("CSV writer failed: {}", e),
    }
    info!("CSV Writer thread joined.");

    // --- 6. Final Stats ---
    print_final_stats(&stats, start_time.elapsed(), &cli);

    Ok(())
}

// --- Helper Functions ---

/// Collects all Ruby (.rb) file paths using a sequential walk.
fn collect_ruby_files(target_directory: &Path, stats: &Arc<ScanStats>) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let walker = WalkBuilder::new(target_directory)
        .hidden(false)
        .git_global(true)
        .git_ignore(true)
        .git_exclude(true)
        .build(); // Build a sequential walker

    for result in walker {
        match result {
            Ok(entry) => {
                stats.files_discovered.fetch_add(1, Ordering::Relaxed);
                let path = entry.path();

                if !entry.file_type().map_or(false, |ft| ft.is_file()) {
                    continue; // Skip directories, symlinks, etc.
                }

                if path.extension().map_or(false, |ext| ext == "rb") {
                    debug!("Collected Ruby file candidate: {}", path.display());
                    stats.files_collected.fetch_add(1, Ordering::Relaxed); // Increment collected count
                    files.push(path.to_path_buf());
                } else {
                    // debug!("Skipping non-Ruby file: {}", path.display());
                }
            }
            Err(err) => {
                // Log the error but continue walking if possible
                error!("Error walking directory: {}", err);
                stats.files_errored.fetch_add(1, Ordering::Relaxed); // Count walk error here
                                                                     // Extract path if available in the error
                if let ignore::Error::WithPath { path, .. } = &err {
                    warn!("Error occurred at path: {}", path.display());
                } else if let ignore::Error::Io(io_err) = &err {
                    warn!("I/O error during walk: {}", io_err);
                } else {
                    warn!("Non-path specific error during walk: {}", err);
                }
                continue; // Option: Log and continue
            }
        }
    }
    Ok(files)
}

/// Task executed by each worker thread. Pulls files from work_receiver.
fn worker_task(
    work_receiver: Receiver<PathBuf>, // Receive work items
    rules: Arc<Vec<RuleConfig<SupportLang>>>,
    stats: Arc<ScanStats>,
    result_sender: Sender<WorkerMessage>, // Send results/errors
    max_trace_depth: usize,
) {
    // Loop continues as long as work_receiver has items and the sender is not dropped
    while let Ok(file_path) = work_receiver.recv() {
        stats.files_sent_to_process.fetch_add(1, Ordering::Relaxed); // Increment before attempting process
        debug!("Worker processing: {}", file_path.display());

        let outcome_message = match process_file(&file_path, &rules, &stats, max_trace_depth) {
            Ok(ProcessOutcome::Success(result)) => WorkerMessage::Result(result),
            Ok(ProcessOutcome::Skipped(reason)) => {
                debug!("Worker skipped {}: {}", file_path.display(), reason);
                WorkerMessage::Skipped(file_path.clone(), reason)
            }
            Err(e) => {
                error!("Worker error processing {}: {}", file_path.display(), e);
                WorkerMessage::Error(file_path.clone(), e.to_string())
            }
        };

        // Send the outcome (result, skip, or error) to the writer thread
        if result_sender.send(outcome_message).is_err() {
            error!(
                "Worker: Result channel closed unexpectedly for {}. Stopping worker.",
                file_path.display()
            );
            break; // Stop processing if result channel is broken
        }
    }
    // Implicitly drops result_sender for this worker when the loop finishes
}

// Enum to represent outcomes of processing a file
enum ProcessOutcome {
    Success(FileAnalysisResult),
    Skipped(String),
}

/// Processes a single file: opens, checks metadata, maps, parses, runs rules.
fn process_file(
    file_path: &Path,
    rules: &Arc<Vec<RuleConfig<SupportLang>>>,
    stats: &Arc<ScanStats>, // Keep stats for incrementing skip reasons
    max_trace_depth: usize,
) -> Result<ProcessOutcome> {
    let func_start = Instant::now();

    // --- 1 & 2: Open & Check metadata --- //
    let check_start = Instant::now();
    let file = match File::open(file_path) {
        Ok(f) => f,
        // Explicitly convert to anyhow::Error before adding context
        Err(e) => {
            return Err(anyhow::Error::from(e))
                .context(format!("Failed to open file {}", file_path.display()))
        }
    };
    let metadata = match file.metadata() {
        Ok(m) => m,
        // Explicitly convert to anyhow::Error before adding context
        Err(e) => {
            return Err(anyhow::Error::from(e)).context(format!(
                "Failed to get metadata for {}",
                file_path.display()
            ))
        }
    };
    let file_size = metadata.len() as usize;

    if file_size < MIN_FILE_SIZE {
        // Check minimum size
        stats.files_skipped_empty.fetch_add(1, Ordering::Relaxed);
        debug!(
            "[{}] Skipped (Too Small). Size: {}. Time: {:?}",
            file_path.display(),
            file_size,
            func_start.elapsed()
        );
        return Ok(ProcessOutcome::Skipped(format!(
            "File size {} < {}",
            file_size, MIN_FILE_SIZE
        )));
    }
    if file_size > MAX_FILE_SIZE {
        stats.files_skipped_size.fetch_add(1, Ordering::Relaxed);
        debug!(
            "[{}] Skipped (Too Large). Size: {}. Time: {:?}",
            file_path.display(),
            file_size,
            func_start.elapsed()
        );
        return Ok(ProcessOutcome::Skipped(format!(
            "File size {} > {}",
            file_size, MAX_FILE_SIZE
        )));
    }

    // --- 3. Memory Map ---
    let mmap = match unsafe { Mmap::map(&file) } {
        Ok(m) => m,
        // Explicitly convert to anyhow::Error before adding context
        Err(e) => {
            return Err(anyhow::Error::from(e))
                .context(format!("Failed to mmap file {}", file_path.display()))
        }
    };

    // --- 4. UTF-8 Check & Line Count ---
    let code: &str = match std::str::from_utf8(&mmap) {
        Ok(s) => s,
        Err(e) => {
            warn!(
                "File {} is not valid UTF-8: {}. Skipping.",
                file_path.display(),
                e
            );
            debug!(
                "[{}] Skipped (Invalid UTF-8). Time: {:?}",
                file_path.display(),
                func_start.elapsed()
            );
            return Ok(ProcessOutcome::Skipped("Invalid UTF-8".to_string()));
        }
    };
    let line_count = code.lines().count(); // Can be expensive for huge files, but checked after size
    if line_count > MAX_LINE_COUNT {
        stats.files_skipped_lines.fetch_add(1, Ordering::Relaxed);
        debug!(
            "[{}] Skipped (Too Many Lines). Lines: {}. Time: {:?}",
            file_path.display(),
            line_count,
            func_start.elapsed()
        );
        return Ok(ProcessOutcome::Skipped(format!(
            "Line count {} > {}",
            line_count, MAX_LINE_COUNT
        )));
    }
    let check_duration = check_start.elapsed();

    // --- 5. Parse and run rules --- //
    let parse_start = Instant::now();
    let lang = SupportedLang::Ruby; // Assuming only Ruby for now based on collection logic
    // let grep = parse_code(code, lang); // parse_code likely handles empty string gracefully
    // let parse_duration = parse_start.elapsed();

    // let match_start = Instant::now();
    // let rule_refs: Vec<_> = rules.iter().collect(); // Collect refs to rules
    // let file_path_str = file_path.to_string_lossy(); // Get lossy string for matching if needed
    // let all_matches = run_rules(&grep, &rule_refs, Some(&file_path_str));
    // let match_duration = match_start.elapsed();

    // if all_matches.is_empty() {
    //     stats.files_skipped_nomatch.fetch_add(1, Ordering::Relaxed);
    //     debug!(
    //         "[{}] Skipped (No matches). Time: {:?}. Check: {:?}, Parse: {:?}, Match: {:?}",
    //         file_path.display(),
    //         func_start.elapsed(),
    //         check_duration,
    //         parse_duration,
    //         match_duration
    //     );
    //     return Ok(ProcessOutcome::Skipped("No matches found".to_string()));
    // }

    // --- 6. Analyze using the library --- //
    let analysis_start = Instant::now();
    // Create the analysis object (owns ast and matches implicitly via code)
    // Note: We re-parse here. Ideally, we'd reuse the `grep` object if `analyze` accepted it.
    // For now, stick to the public API.
    // TODO: Explore passing `AstGrep` or `&[MatchInfo]` to `RubyAnalysisResult::analyze` if performance dictates.
    let analysis = RubyAnalysisResult::analyze(code, lang);

    // Get definitions and node index
    let definitions_matches = analysis.get_definitions(); // Returns Vec<DefinitionMatch>
    let node_index = analysis.get_node_index();           // Get NodeIndex separately

    // Get references using the node index
    let references_matches = analysis.get_references(&node_index, max_trace_depth);

    let analysis_duration = analysis_start.elapsed();

    let total_duration = func_start.elapsed();
    debug!(
        "[{}] Successfully processed. Total: {:?}, Check: {:?}, Analyze: {:?}",
        file_path.display(),
        total_duration,
        check_duration,
        analysis_duration // Log analysis time
    );

    // --- 7. Format and Return Result --- //
    Ok(ProcessOutcome::Success(FileAnalysisResult {
        file_path: file_path.to_string_lossy().into_owned(),
        // Map DefinitionMatch results
        definitions: definitions_matches
            .iter()
            .map(|d| {
                (
                    d.fqn
                        .as_ref()
                        .map_or_else(|| "None".to_string(), |fqn| fqn.to_string()),
                    d.match_info.rule_id.to_string(),
                )
            })
            .collect(),
        // Map ReferenceMatch results
        references: references_matches
            .iter()
            .map(|r| {
                (
                    r.match_info.matched.to_string(),
                    r.origin_fqn
                        .as_ref()
                        .map_or_else(|| "None".to_string(), |fqn| fqn.to_string()),
                    r.match_info.rule_id.to_string(),
                )
            })
            .collect(),
    }))
}

/// Prints the final statistics summary.
fn print_final_stats(stats: &ScanStats, duration: Duration, cli: &Cli) {
    info!("----------------------------------------");
    info!("Scan Complete!");
    info!(
        "Discovered: {} files",
        stats.files_discovered.load(Ordering::Relaxed)
    );
    info!(
        "Collected for processing: {} files",
        stats.files_collected.load(Ordering::Relaxed)
    );
    info!(
        "Attempted Processing (pulled from queue): {} files",
        stats.files_sent_to_process.load(Ordering::Relaxed)
    );
    info!(
        "Successfully Processed: {} files",
        stats.files_processed_ok.load(Ordering::Relaxed)
    );
    info!(
        "Skipped (Too Small/Empty): {} files",
        stats.files_skipped_empty.load(Ordering::Relaxed)
    );
    info!(
        "Skipped (Too Large Size): {} files",
        stats.files_skipped_size.load(Ordering::Relaxed)
    );
    info!(
        "Skipped (Too Many Lines): {} files",
        stats.files_skipped_lines.load(Ordering::Relaxed)
    );
    info!(
        "Skipped (No Matches): {} files",
        stats.files_skipped_nomatch.load(Ordering::Relaxed)
    );
    // Note: Other skips like Invalid UTF-8 are counted in the writer log but not separate atomic counters yet.
    info!(
        "Errored (Walk/Process): {} files",
        stats.files_errored.load(Ordering::Relaxed)
    );
    info!(
        "Found {} definitions and {} references", // These will be 0 until analysis is re-enabled
        stats.definitions_found.load(Ordering::Relaxed),
        stats.references_found.load(Ordering::Relaxed)
    );
    info!("Total scan time: {:.2?}", duration);

    let processed_ok = stats.files_processed_ok.load(Ordering::Relaxed);
    if duration.as_secs_f64() > 0.0 && processed_ok > 0 {
        let files_per_sec = processed_ok as f64 / duration.as_secs_f64();
        info!(
            "Processing rate (OK files): {:.1} files/second",
            files_per_sec
        );
    }
    info!(
        "Results written to {} and {}",
        cli.definitions_output.display(),
        cli.references_output.display()
    );
    info!(
        "Skipped/Errored file details in {}",
        cli.skipped_output.display()
    );
    info!("----------------------------------------");
}
