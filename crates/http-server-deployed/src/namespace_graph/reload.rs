//! Hot-reload mechanism for namespace graph database
//!
//! This module provides a NATS-based hot-reload system that allows the webserver
//! to pick up new database files without downtime when the indexer completes.
//!
//! ## Architecture
//!
//! 1. **Indexer Side**: After building a new graph, writes the path to JetStream KV
//! 2. **Webserver Side**: Watches the KV entry and atomically swaps database connection
//! 3. **Request Draining**: Tracks in-flight requests and waits for completion before reload
//! 4. **Health Checks**: Reports readiness during reload
//!
//! ## Safety
//!
//! This addresses the Kuzu file swap issue documented in KUZU_DATABASE_FILE_BEHAVIOR.md:
//! - We never swap files while connections are open
//! - We drop the old Database instance completely before accessing new files
//! - The next query creates a fresh Database instance with the new files
//!
//! ## Usage
//!
//! ```ignore
//! // Start reload subscriber (webserver mode)
//! let reload_service = ReloadService::new(database.clone(), Arc::new(RwLock::new(db_path)));
//! reload_service.start_subscriber("nats://127.0.0.1:4222").await?;
//!
//! // Publish namespace state (indexer mode)
//! let kv = CodeIndexKv::new(async_nats::jetstream::new(async_nats::connect("nats://127.0.0.1:4222").await?)).await?;
//! kv.put_namespace_graph_state(&NamespaceGraphState {
//!     database_path: db_path,
//!     version: None,
//!     updated_at: chrono::Utc::now(),
//! }).await?;
//! ```

use anyhow::{Context, Result};
use async_nats::jetstream;
use database::kuzu::database::KuzuDatabase;
use futures::TryStreamExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::time::sleep;
use tracing::{error, info, warn};

use crate::nats_kv::{
    CodeIndexKv, NamespaceGraphState, NAMESPACE_GRAPH_BUCKET, NAMESPACE_GRAPH_KEY,
};
use async_nats::jetstream::kv::Operation;

const DRAIN_TIMEOUT_SECS: u64 = 30;
const DRAIN_CHECK_INTERVAL_MS: u64 = 100;

/// Service for managing hot-reloads of the namespace graph database
pub struct ReloadService {
    database: Arc<KuzuDatabase>,
    namespace_graph_path: Arc<RwLock<PathBuf>>,
    in_flight_requests: Arc<AtomicUsize>,
    is_reloading: Arc<AtomicBool>,
}

/// Get the latest versioned database path, or the base path if no versioned files exist
pub fn get_latest_database_path(base_path: &PathBuf) -> PathBuf {
    use std::fs;

    let parent = base_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let filename = base_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("namespace_graph.kz");

    // Remove extension if present
    let base_name = if let Some(pos) = filename.rfind('.') {
        &filename[..pos]
    } else {
        filename
    };
    let extension = if let Some(pos) = filename.rfind('.') {
        &filename[pos..]
    } else {
        ""
    };

    let pattern = format!("{}_v", base_name);
    let mut version_files: Vec<(i64, PathBuf)> = Vec::new();

    if let Ok(entries) = fs::read_dir(parent) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(filename) = path.file_name().and_then(|n| n.to_str()) {
                if filename.starts_with(&pattern) && filename.ends_with(extension) {
                    // Extract version number
                    let version_part = &filename[pattern.len()..filename.len() - extension.len()];
                    if let Ok(version) = version_part.parse::<i64>() {
                        version_files.push((version, path));
                    }
                }
            }
        }
    }

    // Sort by version (newest first)
    version_files.sort_by(|a, b| b.0.cmp(&a.0));

    // Return the latest version if available, otherwise base path
    version_files
        .first()
        .map(|(_, path)| path.clone())
        .unwrap_or_else(|| base_path.clone())
}

impl ReloadService {
    /// Create a new reload service
    pub fn new(database: Arc<KuzuDatabase>, namespace_graph_path: Arc<RwLock<PathBuf>>) -> Self {
        Self {
            database,
            namespace_graph_path,
            in_flight_requests: Arc::new(AtomicUsize::new(0)),
            is_reloading: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Get a request guard that tracks in-flight requests
    pub fn request_guard(&self) -> RequestGuard {
        self.in_flight_requests.fetch_add(1, Ordering::SeqCst);
        RequestGuard {
            counter: self.in_flight_requests.clone(),
        }
    }

    /// Check if the service is currently reloading
    pub fn is_reloading(&self) -> bool {
        self.is_reloading.load(Ordering::SeqCst)
    }

    /// Check if the service is ready to serve requests
    pub fn is_ready(&self) -> bool {
        !self.is_reloading()
    }

    /// Start subscribing to reload events from NATS
    ///
    /// This should be called in webserver mode to listen for reload notifications
    /// from the indexer.
    pub async fn start_subscriber(self: Arc<Self>, nats_url: &str) -> Result<()> {
        let nats_url = nats_url.to_string();

        tokio::spawn(async move {
            loop {
                match self.run_subscriber_once(&nats_url).await {
                    Ok(()) => {
                        info!("Reload subscriber exited cleanly");
                        break;
                    }
                    Err(err) => {
                        error!(?err, "Reload subscriber error, retrying in 5s");
                        sleep(Duration::from_secs(5)).await;
                    }
                }
            }
        });

        Ok(())
    }

    async fn run_subscriber_once(&self, nats_url: &str) -> Result<()> {
        let client = async_nats::connect(nats_url)
            .await
            .with_context(|| format!("connecting to NATS at {}", nats_url))?;
        let js = jetstream::new(client);
        let kv = CodeIndexKv::new(js).await?;

        let initial_state = kv.get_namespace_graph_state().await?;
        let state = initial_state.ok_or_else(|| {
            anyhow::anyhow!(
                "Namespace graph state not found in KV bucket {}; webserver cannot serve queries",
                NAMESPACE_GRAPH_BUCKET
            )
        })?;

        self.apply_namespace_state(&state).await?;

        let store = kv.namespace_graph_store().await?;
        let mut watch = store.watch(NAMESPACE_GRAPH_KEY).await?;

        while let Some(entry) = watch.try_next().await? {
            if entry.key != NAMESPACE_GRAPH_KEY {
                continue;
            }

            match entry.operation {
                Operation::Put => {
                    if entry.value.is_empty() {
                        continue;
                    }
                    match serde_json::from_slice::<NamespaceGraphState>(&entry.value) {
                        Ok(state) => {
                            if let Err(err) = self.apply_namespace_state(&state).await {
                                error!(?err, "Failed to apply namespace graph state update");
                            }
                        }
                        Err(err) => warn!(?err, "Failed to deserialize namespace graph state"),
                    }
                }
                Operation::Delete | Operation::Purge => {
                    warn!("Namespace graph state entry removed; waiting for next update");
                }
            }
        }

        Ok(())
    }

    async fn apply_namespace_state(&self, state: &NamespaceGraphState) -> Result<()> {
        info!(
            database_path = %state.database_path,
            version = ?state.version,
            "Applying namespace graph state update"
        );
        self.reload_from_path(&state.database_path, state.version.as_deref())
            .await
    }

    async fn reload_from_path(&self, database_path: &str, version: Option<&str>) -> Result<()> {
        info!("Starting database reload");
        self.is_reloading.store(true, Ordering::SeqCst);

        if !Path::new(database_path).exists() {
            self.is_reloading.store(false, Ordering::SeqCst);
            anyhow::bail!("Namespace graph database not found at {}", database_path);
        }

        // Wait for in-flight requests to complete
        let drain_start = std::time::Instant::now();
        loop {
            let in_flight = self.in_flight_requests.load(Ordering::SeqCst);
            if in_flight == 0 {
                info!("All in-flight requests drained");
                break;
            }

            if drain_start.elapsed() > Duration::from_secs(DRAIN_TIMEOUT_SECS) {
                warn!(
                    in_flight = in_flight,
                    timeout_secs = DRAIN_TIMEOUT_SECS,
                    "Drain timeout reached, forcing reload"
                );
                break;
            }

            info!(
                in_flight = in_flight,
                elapsed_ms = drain_start.elapsed().as_millis(),
                "Waiting for in-flight requests to complete"
            );

            sleep(Duration::from_millis(DRAIN_CHECK_INTERVAL_MS)).await;
        }

        // Drop all cached database instances
        // This ensures we pick up the new versioned file on next query
        let old_path = self
            .namespace_graph_path
            .read()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| database_path.to_string());
        let new_path = database_path.to_string();

        info!(
            old_path = %old_path,
            new_path = %new_path,
            "Dropping old database instances"
        );

        // Drop the old unversioned path (if it exists)
        self.database.drop_database(&old_path);

        // Also drop any previously loaded versioned paths
        let all_keys = self.database.get_database_keys();
        for key in all_keys {
            if key.starts_with(&old_path) || key.contains("_v") {
                info!(key = %key, "Dropping cached database");
                self.database.drop_database(&key);
            }
        }

        // The next query will use the new versioned path and create a fresh Database instance
        info!(
            new_path = %new_path,
            version = ?version,
            "Database reload complete - will use new versioned path"
        );

        if let Ok(mut guard) = self.namespace_graph_path.write() {
            *guard = PathBuf::from(&new_path);
        }

        self.is_reloading.store(false, Ordering::SeqCst);
        Ok(())
    }
}

/// RAII guard that tracks in-flight requests
///
/// Increments the counter on creation, decrements on drop.
pub struct RequestGuard {
    counter: Arc<AtomicUsize>,
}

impl Drop for RequestGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_request_guard() {
        let counter = Arc::new(AtomicUsize::new(0));

        assert_eq!(counter.load(Ordering::SeqCst), 0);

        {
            let _guard = RequestGuard {
                counter: counter.clone(),
            };
            counter.fetch_add(1, Ordering::SeqCst);
            assert_eq!(counter.load(Ordering::SeqCst), 1);
        }

        assert_eq!(counter.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn test_reload_service_readiness() {
        let database = Arc::new(KuzuDatabase::new());
        let path = Arc::new(RwLock::new(PathBuf::from("/tmp/test.db")));
        let service = ReloadService::new(database, path);

        assert!(!service.is_reloading());
        assert!(service.is_ready());

        service.is_reloading.store(true, Ordering::SeqCst);
        assert!(service.is_reloading());
        assert!(!service.is_ready());
    }
}
