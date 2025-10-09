//! Hot-reload mechanism for namespace graph database
//!
//! This module provides a NATS-based hot-reload system that allows the webserver
//! to pick up new database files without downtime when the indexer completes.
//!
//! ## Architecture
//!
//! 1. **Indexer Side**: After building a new graph, publishes to `gkg.namespace_graph.reload`
//! 2. **Webserver Side**: Subscribes to reload events and atomically swaps database connection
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
//! ```rust
//! // Start reload subscriber (webserver mode)
//! let reload_service = ReloadService::new(database.clone(), db_path);
//! reload_service.start_subscriber("nats://127.0.0.1:4222").await?;
//!
//! // Publish reload event (indexer mode)
//! ReloadService::publish_reload_event("nats://127.0.0.1:4222", &db_path).await?;
//! ```

use anyhow::{Context, Result};
use async_nats::Subject;
use database::kuzu::database::KuzuDatabase;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;
use tracing::{error, info, warn};

const RELOAD_SUBJECT: &str = "gkg.namespace_graph.reload";
const DRAIN_TIMEOUT_SECS: u64 = 30;
const DRAIN_CHECK_INTERVAL_MS: u64 = 100;

/// Reload event published when namespace graph indexing completes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReloadEvent {
    /// Path to the database that was updated
    pub database_path: String,
    /// Timestamp of the event
    pub timestamp: i64,
    /// Optional version identifier
    pub version: Option<String>,
}

/// Service for managing hot-reloads of the namespace graph database
pub struct ReloadService {
    database: Arc<KuzuDatabase>,
    database_path: PathBuf,
    in_flight_requests: Arc<AtomicUsize>,
    is_reloading: Arc<AtomicBool>,
}

/// Get the latest versioned database path, or the base path if no versioned files exist
pub fn get_latest_database_path(base_path: &PathBuf) -> PathBuf {
    use std::fs;

    let parent = base_path.parent().unwrap_or_else(|| std::path::Path::new("."));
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
    pub fn new(database: Arc<KuzuDatabase>, database_path: PathBuf) -> Self {
        Self {
            database,
            database_path,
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

        info!(subject = RELOAD_SUBJECT, "Subscribing to reload events");

        let mut subscriber = client.subscribe(RELOAD_SUBJECT.to_string()).await?;

        while let Some(msg) = subscriber.next().await {
            match serde_json::from_slice::<ReloadEvent>(&msg.payload) {
                Ok(event) => {
                    info!(
                        database_path = %event.database_path,
                        version = ?event.version,
                        "Received reload event"
                    );

                    // Only reload if this event is for our database
                    if event.database_path == self.database_path.to_string_lossy() {
                        if let Err(e) = self.handle_reload(&event).await {
                            error!(?e, "Failed to handle reload");
                        }
                    } else {
                        info!(
                            expected = %self.database_path.display(),
                            received = %event.database_path,
                            "Ignoring reload event for different database"
                        );
                    }
                }
                Err(e) => {
                    warn!(?e, "Failed to parse reload event");
                }
            }
        }

        Ok(())
    }

    /// Handle a reload event by draining requests and reloading the database
    async fn handle_reload(&self, event: &ReloadEvent) -> Result<()> {
        info!("Starting database reload");
        self.is_reloading.store(true, Ordering::SeqCst);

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
        let old_path = self.database_path.to_string_lossy().to_string();
        let new_path = event.database_path.clone();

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
            version = ?event.version,
            "Database reload complete - will use new versioned path"
        );

        self.is_reloading.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Publish a reload event to NATS
    ///
    /// This should be called by the indexer after successfully building a new graph.
    pub async fn publish_reload_event(
        nats_url: &str,
        database_path: &str,
        version: Option<String>,
    ) -> Result<()> {
        let client = async_nats::connect(nats_url)
            .await
            .with_context(|| format!("connecting to NATS at {}", nats_url))?;

        let event = ReloadEvent {
            database_path: database_path.to_string(),
            timestamp: chrono::Utc::now().timestamp(),
            version,
        };

        let payload = serde_json::to_vec(&event)?;

        info!(
            subject = RELOAD_SUBJECT,
            database_path = %database_path,
            version = ?event.version,
            "Publishing reload event"
        );

        client
            .publish(Subject::from(RELOAD_SUBJECT), payload.into())
            .await?;

        // Flush to ensure delivery
        client.flush().await?;

        info!("Reload event published successfully");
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
        let service = ReloadService::new(database, PathBuf::from("/tmp/test.db"));

        assert!(!service.is_reloading());
        assert!(service.is_ready());

        service.is_reloading.store(true, Ordering::SeqCst);
        assert!(service.is_reloading());
        assert!(!service.is_ready());
    }

    #[tokio::test]
    async fn test_reload_event_serialization() {
        let event = ReloadEvent {
            database_path: "/tmp/test.db".to_string(),
            timestamp: 1234567890,
            version: Some("v1".to_string()),
        };

        let serialized = serde_json::to_vec(&event).unwrap();
        let deserialized: ReloadEvent = serde_json::from_slice(&serialized).unwrap();

        assert_eq!(event.database_path, deserialized.database_path);
        assert_eq!(event.timestamp, deserialized.timestamp);
        assert_eq!(event.version, deserialized.version);
    }
}
