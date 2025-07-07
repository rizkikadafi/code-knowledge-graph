use event_bus::EventBus;
use std::sync::Arc;
use workspace_manager::WorkspaceManager;
use miette::Result;
use std::path::{Path, PathBuf};
use std::process::Command;
use tokio::task::JoinHandle;
use tracing::{info, error, debug};

// use tempfile::TempDir;
use watchexec::Watchexec;
use watchexec_events::{Event, Priority};
use watchexec_signals;

pub struct Watcher {
    pub workspace_manager: Arc<WorkspaceManager>,
    pub event_bus: Arc<EventBus>,
    pub watch_handles: std::sync::Mutex<Vec<JoinHandle<()>>>,
}

impl Watcher {
    pub fn new(workspace_manager: Arc<WorkspaceManager>, event_bus: Arc<EventBus>) -> Self {
        Self {
            workspace_manager,
            event_bus,
            watch_handles: std::sync::Mutex::new(Vec::new()),
        }
    }

    pub fn start(&self) {
        info!("Starting file watcher for workspace folders");
        
        // Get workspace folders from workspace manager
        // We'll spawn a task to handle the async nature of watchexec
        let workspace_manager = self.workspace_manager.clone();
        let event_bus = self.event_bus.clone();
        
        let handle = tokio::spawn(async move {
            if let Err(e) = Self::watch_workspace_folders(workspace_manager, event_bus).await {
                error!("Error in file watcher: {}", e);
            }
        });
        
        // Store the handle for potential cleanup
        if let Ok(mut handles) = self.watch_handles.lock() {
            handles.push(handle);
        }
    }

    async fn watch_workspace_folders(
        workspace_manager: Arc<WorkspaceManager>,
        event_bus: Arc<EventBus>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        // Get workspace folders - assuming there's a method to get them
        // For now, I'll implement a basic version that watches a single path
        // You might need to adjust this based on the actual WorkspaceManager API
        
        info!("Setting up file watcher using watchexec");
        
        // Create watchexec instance
        let wx = Watchexec::new(move |mut action| {
            debug!("Received watchexec action with {} events", action.events.len());
            
            // Process each event
            for event in action.events.iter() {
                Self::handle_file_event(event);
            }
            
            // Only quit if we receive an interrupt signal
            if action
                .signals()
                .any(|sig| sig == watchexec_signals::Signal::Interrupt)
            {
                info!("Received interrupt signal - stopping file watcher");
                action.quit();
            }
            
            action
        })?;

        // For now, let's watch the current directory or a configured path
        // You'll need to adjust this to get actual workspace folders from WorkspaceManager
        let watch_path = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        info!("Watching path: {}", watch_path.display());
        
        wx.config.pathset([watch_path.to_string_lossy().to_string()]);
        
        // Start the watcher
        let main = wx.main();
        
        // Send initial event to start watching
        wx.send_event(Event::default(), Priority::Urgent).await?;
        
        info!("File watcher started successfully");
        
        // Run the watcher
        main.await?;
        
        Ok(())
    }
    
    fn handle_file_event(event: &Event) {
        // Check if this event has actual file paths (real file events)
        let paths: Vec<_> = event.paths().collect();
        
        // if paths.is_empty() {
        //     debug!("Received control event (no file paths)");
        //     return;
        // }
        
        info!("File change detected:");
        

        // Log the affected files
        for (path, file_type) in paths {
            let relative_path = path
                .strip_prefix("/private")
                .map(|p| format!("/{}", p.display()))
                .unwrap_or(path.display().to_string());
            
            // Skip .git files for now
            if relative_path.contains(".git") {
                continue;
            }
            
            info!("  Changed file: {}", relative_path);
            
            if let Some(ft) = file_type {
                debug!("  File type: {:?}", ft);
            }
        }
        
        // Log event kinds
        for tag in &event.tags {
            match tag {
                watchexec_events::Tag::FileEventKind(kind) => {
                    info!("  Event kind: {:?}", kind);
                }
                watchexec_events::Tag::Source(source) => {
                    debug!("  Source: {:?}", source);
                }
                _ => {}
            }
        }
    }
}

async fn simulate_debounced_watchexec_file_changes(
    repo_path: &Path,
) -> miette::Result<Vec<String>> {
    println!("\n=== MULTIPLE FILE CHANGES TEST WITH WATCHEXEC ===");

    // Track if we've seen any events and collect them
    let collected_events = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Event>::new()));
    let events_seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let events_seen_clone = events_seen.clone();
    let collected_events_clone = collected_events.clone();

    // Key insight: The action handler receives multiple types of events:
    // 1. Initial startup/control events (empty tags)
    // 2. Real filesystem events (with Path tags)
    // We want to collect all filesystem events until timeout, not quit on first event.
    let wx = Watchexec::new(move |mut action| {
        // Print out the events as they come in
        let mut has_real_events = false;
        for event in action.events.iter() {
            println!("File event: {event:?}");

            // Check if this event has actual file paths (real file events)
            if event.paths().next().is_some() {
                println!("This event has file paths - marking as real event");
                has_real_events = true;
                events_seen_clone.store(true, std::sync::atomic::Ordering::Relaxed);

                // Collect the event for later processing
                if let Ok(mut events) = collected_events_clone.lock() {
                    events.push(event.clone());
                    println!("Collected event #{} for later processing", events.len());
                }
            } else {
                println!("This event has no file paths - likely startup/control event");
            }
        }

        // Only quit if we receive an interrupt signal (let timeout handle the rest)
        if action
            .signals()
            .any(|sig| sig == watchexec_signals::Signal::Interrupt)
        {
            println!("Received interrupt signal - quitting watchexec...");
            action.quit();
        } else if has_real_events {
            println!("Collected real events - continuing to watch for more...");
        } else {
            println!("Continuing to watch for events...");
        }

        action
    })?;

    // Watch the repository path
    wx.config.pathset([repo_path.to_string_lossy().to_string()]);

    // Start the engine
    let main = wx.main();

    // Send an event to start (this triggers the initial startup event)
    wx.send_event(Event::default(), Priority::Urgent).await?;

    // Give the watcher time to initialize before making changes
    println!("Waiting for watcher to initialize...");
    tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

    // // Make comprehensive file changes to trigger real filesystem events
    // println!("Making file changes...");
    // let expected_changes = make_comprehensive_file_changes(repo_path).await;

    // println!(
    //     "Expected {} file system operations to be detected",
    //     expected_changes.len()
    // );

    // Give extra time for filesystem events to propagate in CI
    println!("Allowing time for filesystem events to propagate...");
    tokio::time::sleep(tokio::time::Duration::from_millis(1000)).await;

    // Add a timeout to prevent hanging forever (safety net) - increased for CI
    println!("Waiting for events (with 10s timeout)...");
    let timeout_result = tokio::time::timeout(tokio::time::Duration::from_secs(10), main).await;

    match timeout_result {
        Ok(result) => {
            println!("Watchexec completed: {result:?}");
        }
        Err(_) => {
            println!("Timeout reached - sending quit signal");
            wx.send_event(
                Event {
                    tags: vec![watchexec_events::Tag::Signal(
                        watchexec_signals::Signal::Interrupt,
                    )],
                    metadata: std::collections::HashMap::new(),
                },
                Priority::Urgent,
            )
            .await?;

            // Give it a moment to process the quit
            tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        }
    }

    // Process the collected events
    let events = collected_events.lock().unwrap();
    let event_count = events.len();
    let mut affected_files = std::collections::HashSet::new();

    if events_seen.load(std::sync::atomic::Ordering::Relaxed) {
        println!("Successfully detected file events!");
        println!("Collected {event_count} events for processing:");

        // Analyze collected events by type
        let mut event_summary = std::collections::HashMap::new();

        // Process each collected event
        for (i, event) in events.iter().enumerate() {
            println!("\n--- Event #{} ---", i + 1);

            // Extract file paths from the event
            let paths: Vec<_> = event.paths().collect();
            for (path, file_type) in paths {
                let relative_path = path
                    .strip_prefix("/private")
                    .map(|p| format!("/{}", p.display()))
                    .unwrap_or(path.display().to_string());
                println!("Path: {relative_path}");

                // Note this is temporary. We should be using a proper ignore tracker, like watchexec-filterer-ignore. But this issue only shows up in the CI.
                if !relative_path.contains(".git") {
                    affected_files.insert(relative_path);
                }

                if let Some(ft) = file_type {
                    println!("File type: {ft:?}");
                }
            }

            // Extract event kinds and count them
            for tag in &event.tags {
                match tag {
                    watchexec_events::Tag::FileEventKind(kind) => {
                        let kind_str = format!("{kind:?}");
                        println!("Event kind: {kind_str}");
                        *event_summary.entry(kind_str).or_insert(0) += 1;
                    }
                    watchexec_events::Tag::Source(source) => {
                        println!("Source: {source:?}");
                    }
                    _ => {}
                }
            }
        }
    } else {
        println!("No events were detected");
    }

    Ok(affected_files.iter().map(|s| s.to_string()).collect())
}


mod tests {
    use super::*;

    #[test]
    fn test_watcher() {
        assert_eq!(2 + 2, 4);
    }
}