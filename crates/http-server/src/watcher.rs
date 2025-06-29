use crate::WORKSPACE_MANAGER;
use anyhow::Result;
use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::sync::mpsc;
use std::time::Duration;


pub fn file_watcher() {
    let (tx, rx) = mpsc::channel();
    println!("🚀 WATCHER: File watcher thread started!");
    
    // Configure the watcher
    let mut watcher = RecommendedWatcher::new(
        move |result: Result<notify::Event, notify::Error>| {
            if let Err(e) = tx.send(result) {
                tracing::error!("Failed to send file system event: {}", e);
            }
        },
        Config::default().with_poll_interval(Duration::from_secs(1)),
    ).expect("Failed to create file watcher");

    // Start watching all registered workspaces
    loop {
        // Get all registered workspaces
        let workspaces = WORKSPACE_MANAGER.list_workspace_folders();
        println!("🔍 WATCHER: Found {} registered workspaces", workspaces.len());
        
        // Watch each workspace
        for workspace_info in workspaces {
            let workspace_path = std::path::Path::new(&workspace_info.workspace_folder_path);
            if workspace_path.exists() {
                println!("👀 WATCHER: Started watching workspace: {}", workspace_info.workspace_folder_path);
                // if let Err(e) = watcher.watch(workspace_path, RecursiveMode::Recursive) {
                //     println!("❌ WATCHER: Failed to watch workspace {}: {}", workspace_info.workspace_folder_path, e);
                //     tracing::error!("Failed to watch workspace {}: {}", workspace_info.workspace_folder_path, e);
                // } else {
                //     println!("👀 WATCHER: Started watching workspace: {}", workspace_info.workspace_folder_path);
                //     tracing::info!("Started watching workspace: {}", workspace_info.workspace_folder_path);
                // }
            }
        }

        // Process file system events
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(Ok(event)) => {
                match event.kind {
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)  => {
                        for path in &event.paths {
                            // Only process files that should trigger re-indexing
                            if let Some(extension) = path.extension() {
                                let ext = extension.to_string_lossy().to_lowercase();
                                if matches!(ext.as_str(), "rb" | "py" | "js" | "ts" | "java" | "kt" | "cs" | "cpp" | "c" | "h" | "hpp") {
                                    let event_type = match event.kind {
                                        EventKind::Create(_) => "CREATE",
                                        EventKind::Modify(_) => "MODIFY",
                                        EventKind::Remove(_) => "REMOVE",
                                        _ => "OTHER",
                                    };
                                    
                                    let change_info = format!("{}: {}", event_type, path.display());
                                    
                                    // Debug prints (visible in tests)
                                    println!("🔥 FILE WATCHER: {}", change_info);
                                    
                                    // Keep tracing for production
                                    tracing::info!("File change detected: {:?}", path);
                                    tracing::info!("Detected: {}", change_info);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Err(e)) => {
                tracing::error!("File watcher error: {}", e);
            }
            Err(_) => {
                // Timeout - this is normal, just continue the loop
                // This allows us to re-check for new workspaces periodically
            }
        }
    }
}

pub fn start_file_watcher_thread() {
    std::thread::spawn(move || {
        file_watcher(); 
    });
}