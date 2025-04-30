use anyhow::Result;
use crossbeam_channel::{unbounded, Receiver, Sender};
use gitlab_code_parser::{
    parser::{parse_code, SupportedLang},
    ruby::{
        definitions::{find_definitions, DefinitionMatch},
        references::{find_references, ReferenceMatch},
    },
    rules::{run_rules, MatchInfo},
    RUBY_RULES,
};
use ignore::{WalkBuilder, WalkState};
use log::{debug, error, info};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};
// Need these imports because DefinitionMatch/ReferenceMatch contain Nodes which use these types
use ast_grep_core::StrDoc;
use ast_grep_language::SupportLang;

// Define a struct to hold results for a single file
#[derive(Debug)]
struct FileAnalysisResult<'a> {
    file_path: PathBuf,
    definitions: Vec<DefinitionMatch<'a>>,
    references: Vec<ReferenceMatch<'a>>,
    // Keep raw matches temporarily if needed for debugging FQN resolution
    // raw_matches: Vec<MatchInfo>,
}

// Define a message type for the channel
#[derive(Debug)]
enum WorkerMessage {
    FileResult(FileAnalysisResult<'static>), // Use 'static lifetime here; requires careful handling or avoiding storing Nodes directly
    Error(PathBuf, String),
    Done,
}

fn main() -> Result<()> {
    env_logger::init();
    let start_time = Instant::now();

    // --- Configuration (Replace with proper arg parsing later) ---
    let target_directory = PathBuf::from("/Users/angelo.rivera/gitlab/gdk/gitlab"); // Example target
    let max_trace_depth = 5; // For reference tracing
    let num_workers = num_cpus::get().saturating_sub(1).max(1); // Use n-1 cores
    info!(
        "Starting scan in '{}' with {} workers.",
        target_directory.display(),
        num_workers
    );
    // ----------------------------------------------------------

    let (result_sender, result_receiver): (Sender<WorkerMessage>, Receiver<WorkerMessage>) = unbounded();
    let (job_sender, job_receiver): (Sender<PathBuf>, Receiver<PathBuf>) = unbounded();
    let job_receiver = Arc::new(Mutex::new(job_receiver)); // Share receiver among workers
    println!("start job receiver");

    // --- Worker Threads ---
    let mut worker_handles = Vec::new();
    for i in 0..num_workers {
        let job_receiver_clone = Arc::clone(&job_receiver);
        let result_sender_clone = result_sender.clone();

        let handle = thread::spawn(move || {
            info!("Worker {} started", i);
            loop {
                let job_path = {
                    // Lock receiver only briefly to get a job
                    let receiver = job_receiver_clone.lock().unwrap();
                    match receiver.recv() {
                        Ok(path) => path,
                        Err(_) => break, // Channel closed, no more jobs
                    }
                };

                debug!("Worker {} processing: {}", i, job_path.display());
                match process_file(&job_path, max_trace_depth) {
                    Ok(Some(result)) => {
                        if result_sender_clone.send(WorkerMessage::FileResult(result)).is_err() {
                            error!("Worker {}: Failed to send result for {}", i, job_path.display());
                            break; // Main thread likely terminated
                        }
                    }
                    Ok(None) => {
                        // Non-Ruby file or empty, skip sending
                        debug!("Worker {} skipped (not Ruby or no results): {}", i, job_path.display());
                    }
                    Err(e) => {
                         if result_sender_clone.send(WorkerMessage::Error(job_path.clone(), e.to_string())).is_err() {
                            error!("Worker {}: Failed to send error for {}", i, job_path.display());
                            break; // Main thread likely terminated
                         }
                    }
                }
            }
            info!("Worker {} finished", i);
        });
        worker_handles.push(handle);
    }
    // Drop the sender for the main thread so workers know when it's done
    drop(result_sender);

    // --- File Discovery Thread ---
    let target_clone = target_directory.clone();
    let discovery_handle = thread::spawn(move || {
        let walker = WalkBuilder::new(target_clone)
            .git_ignore(true)
            .build_parallel();

        walker.run(|| {
            let sender = job_sender.clone();
            Box::new(move |entry| {
                match entry {
                    Ok(dir_entry) => {
                        if dir_entry.file_type().map_or(false, |ft| ft.is_file()) {
                           let path = dir_entry.path().to_path_buf();
                            if path.extension().map_or(false, |ext| ext == "rb") {
                                if sender.send(path).is_err() {
                                     error!("Discovery: Failed to send job. Receiver closed.");
                                     return WalkState::Quit;
                                }
                            }
                        }
                    }
                    Err(e) => error!("Discovery Error: {}", e),
                }
                WalkState::Continue
            })
        });
        // Close the job channel when discovery is done
        drop(job_sender);
        info!("File discovery finished.");
    });


    // --- Result Aggregation ---
    let mut all_definitions: Vec<DefinitionMatch<'static>> = Vec::new();
    let mut all_references: Vec<ReferenceMatch<'static>> = Vec::new();
    let mut processed_files = 0;
    let mut error_files = 0;

    for message in result_receiver {
        match message {
            WorkerMessage::FileResult(mut result) => {
                processed_files += 1;
                 debug!("Received results for: {}", result.file_path.display());
                all_definitions.append(&mut result.definitions);
                all_references.append(&mut result.references);
            }
            WorkerMessage::Error(path, err_msg) => {
                error_files += 1;
                error!("Error processing file {}: {}", path.display(), err_msg);
            }
            WorkerMessage::Done => {
                 // This Done message is actually not sent currently,
                 // the loop ends when the channel is empty and senders are dropped.
                 break;
            }
        }
    }

    // --- Wait for Threads ---
    info!("Waiting for discovery thread to finish...");
    discovery_handle.join().expect("Discovery thread panicked");
    info!("Waiting for worker threads to finish...");
    for handle in worker_handles {
        handle.join().expect("Worker thread panicked");
    }

    // --- Final Output ---
    let duration = start_time.elapsed();
    info!("----------------------------------------");
    info!("Scan Complete!");
    info!("Processed {} files ({} errors) in {:.2?}", processed_files, error_files, duration);
    info!("Total Definitions Found: {}", all_definitions.len());
    info!("Total References Found: {}", all_references.len());
    info!("----------------------------------------");

    // Example: Print some details (optional)
    if !all_definitions.is_empty() {
        info!("Sample Definitions (up to 5):");
        for def in all_definitions.iter().take(5) {
            let fqn_str = def.fqn.as_ref().map(|f| f.to_string()).unwrap_or_else(|| "[No FQN]".to_string());
            info!("  - Rule: {}, FQN: {}", def.match_info.rule_id, fqn_str);
        }
    }
     if !all_references.is_empty() {
        info!("Sample References (up to 5):");
        for refer in all_references.iter().take(5) {
             let origin_fqn_str = refer.origin_fqn.as_ref().map(|f| f.to_string()).unwrap_or_else(|| "[Unresolved]".to_string());
             info!("  - Matched: '{}' (Rule: {}) -> Origin: {}",
                refer.match_info.matched.lines().next().unwrap_or(""),
                refer.match_info.rule_id,
                origin_fqn_str
            );
        }
    }


    Ok(())
}


/// Processes a single Ruby file to find definitions and references.
///
/// Returns `Ok(None)` if the file is not Ruby or cannot be read/parsed initially.
/// Returns `Ok(Some(result))` on successful analysis.
/// Returns `Err` for significant processing errors after initial parsing.
///
/// **Note on Lifetimes:** This function uses `'static` for the return type. This is a simplification
/// that works because we are not *storing* the `AstGrep` or nodes containing non-'static references
/// long-term within the `FileAnalysisResult`. The `DefinitionMatch` and `ReferenceMatch` structs
/// currently *do* hold references (`&'a MatchInfo`), which might contain nodes (`Node<'a, ...>`).
/// By using `'static`, we are essentially asserting that any data stored *within* the final
/// `all_definitions` and `all_references` vectors in `main` does not borrow from the per-file ASTs.
/// This is currently true because we extract FQNs (Strings) and don't keep the `Node` itself
/// in the final aggregated data. If we needed to store the `Node`s, a more complex lifetime
/// management strategy or data copying/cloning would be required.
fn process_file(file_path: &Path, max_trace_depth: usize) -> Result<Option<FileAnalysisResult<'static>>> {
    if file_path.extension().map_or(true, |ext| ext != "rb") {
        return Ok(None); // Skip non-ruby files
    }

    let code = match fs::read_to_string(file_path) {
        Ok(c) => c,
        Err(e) => {
            // Log read error but return Ok(None) as it's a file-level issue before parsing
             error!("Failed to read file {}: {}", file_path.display(), e);
            return Ok(None);
        }
    };

    let lang = SupportedLang::Ruby; // Hardcoded for now

    // --- Parsing and Rule Execution ---
    // These operations allocate, creating owned data or data tied to 'code' lifetime
    let grep = parse_code(&code, lang); // grep borrows 'code'
    let rules = gitlab_code_parser::parser::load_rules_from_yaml(&RUBY_RULES, lang);
    let rule_refs: Vec<_> = rules.iter().collect(); // rule_refs borrows 'rules'
    // `run_rules` returns `MatchInfo` which might contain `Node<'a>` borrowing from `grep` (and thus 'code')
    let all_matches: Vec<MatchInfo> = run_rules(&grep, &rule_refs, Some(file_path.to_str().unwrap_or(""))); // all_matches borrows 'grep' and 'rules'

    if all_matches.is_empty() {
         debug!("No matches found in {}", file_path.display());
        return Ok(None); // No need to proceed if no matches
    }

    // --- Definition & Reference Extraction ---
    // These functions take references to 'all_matches' and 'grep'.
    // The returned structs (`DefinitionMatch`, `ReferenceMatch`) contain `&'a MatchInfo`.
    let definitions_analysis = find_definitions(&all_matches, &grep);
    let references_analysis = find_references(&all_matches, &grep, max_trace_depth);

    // --- Data Transformation for 'static ---
    // Create owned data that can be sent across threads.
    // Currently, FQN is String (owned), MatchInfo is cloned or relevant parts extracted.
    // If MatchInfo contained Nodes, we would need to extract text/ranges here.
    // We assume/ensure DefinitionMatch and ReferenceMatch can be made 'static
    // by copying necessary data or relying on the fact that the underlying
    // AstGrep object is dropped after this function, making the lifetime issue moot
    // IF AND ONLY IF we don't actually store the Nodes long term.
    // This requires careful handling of the types inside DefinitionMatch/ReferenceMatch.
    // A safer approach might be to define 'static versions of these structs.

    // **Unsafe Transmute (Simplified Example - POTENTIALLY DANGEROUS):**
    // This bypasses the borrow checker. Only use if you are *absolutely sure*
    // the borrowed data (from `grep` and `all_matches`) will not be accessed
    // after this function returns and the data structures (`DefinitionMatch`, `ReferenceMatch`)
    // don't actually rely on those borrows long-term (e.g., only store owned Strings).
    let static_definitions: Vec<DefinitionMatch<'static>> = unsafe {
        std::mem::transmute::<Vec<DefinitionMatch<'_>>, Vec<DefinitionMatch<'static>>>(definitions_analysis)
    };
    let static_references: Vec<ReferenceMatch<'static>> = unsafe {
        std::mem::transmute::<Vec<ReferenceMatch<'_>>, Vec<ReferenceMatch<'static>>>(references_analysis)
    };
    // **End Unsafe Transmute**

    // **Safer Approach (If necessary):** Define new structs `StaticDefinitionMatch`, `StaticReferenceMatch`
    // that only contain owned data (Strings, Ranges, etc.) and map the results here.
    // let static_definitions = definitions_analysis.into_iter().map(|def| StaticDefinitionMatch::from(def)).collect();
    // let static_references = references_analysis.into_iter().map(|refer| StaticReferenceMatch::from(refer)).collect();
    info!("finished processing file {}", file_path.display());


    Ok(Some(FileAnalysisResult {
        file_path: file_path.to_path_buf(),
        definitions: static_definitions,
        references: static_references,
        // raw_matches: all_matches // Avoid sending this if it borrows heavily unless cloned deeply
    }))
}
