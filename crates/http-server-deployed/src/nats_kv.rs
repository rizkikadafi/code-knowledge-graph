use std::time::Duration;

use anyhow::{Context, Result};
use async_nats::jetstream::{
    self,
    kv::{self, Store},
};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use futures::{StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use tracing::debug;

/// Bucket holding pending code indexing jobs keyed by namespace/project/branch.
pub const PENDING_BUCKET: &str = "kg_code_index_pending";
/// Bucket holding in-progress locks keyed by project/branch.
pub const LOCK_BUCKET: &str = "kg_code_index_locks";
/// Bucket holding last-known successful indexing state keyed by project/branch.
pub const STATE_BUCKET: &str = "kg_code_index_state";
/// Bucket holding lookups from project full path + branch to database metadata.
pub const PATH_STATE_BUCKET: &str = "kg_code_index_path_state";
/// Bucket tracking the active namespace graph database.
pub const NAMESPACE_GRAPH_BUCKET: &str = "kg_namespace_graph";
/// Fixed key used to publish namespace graph state updates.
pub const NAMESPACE_GRAPH_KEY: &str = "current";

/// Default TTL for lock entries. Indexing jobs must finish before this expires.
pub const DEFAULT_LOCK_TTL: Duration = Duration::from_secs(30 * 60);

/// Meta information describing a pending indexing job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingEntry {
    pub namespace_id: i64,
    pub project_id: i64,
    pub branch: String,
    pub event_id: i64,
    pub commit_to: Option<String>,
    pub enqueued_at: DateTime<Utc>,
}

impl PendingEntry {
    pub fn key(&self) -> String {
        pending_key(self.namespace_id, self.project_id, &self.branch)
    }
}

/// Details stored in the lock bucket for an active indexing job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockEntry {
    pub project_id: i64,
    pub branch: String,
    pub worker_id: String,
    pub acquired_at: DateTime<Utc>,
    pub ttl_secs: u64,
}

impl LockEntry {
    pub fn key(&self) -> String {
        lock_key(self.project_id, &self.branch)
    }
}

/// Details persisted after a successful indexing run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexState {
    pub project_id: i64,
    pub branch: String,
    pub last_event_id: i64,
    pub last_commit: Option<String>,
    pub indexed_at: DateTime<Utc>,
    #[serde(default)]
    pub database_path: Option<String>,
    #[serde(default)]
    pub project_full_path: Option<String>,
}

impl IndexState {
    pub fn key(&self) -> String {
        state_key(self.project_id, &self.branch)
    }
}

/// Current namespace graph database pointer metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamespaceGraphState {
    pub database_path: String,
    #[serde(default)]
    pub version: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// Mapping from project path -> database metadata for quick lookup.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectPathState {
    pub project_id: i64,
    pub branch: String,
    pub project_full_path: String,
    pub database_path: String,
    pub indexed_at: DateTime<Utc>,
}

/// Handle for interacting with the code-index specific KV buckets.
#[derive(Clone)]
pub struct CodeIndexKv {
    js: jetstream::Context,
}

impl CodeIndexKv {
    /// Ensure buckets exist and create a handle wrapping the provided JetStream context.
    pub async fn new(js: jetstream::Context) -> Result<Self> {
        ensure_bucket(
            &js,
            kv::Config {
                bucket: PENDING_BUCKET.to_string(),
                description: "Namespace graph pending code indexing jobs".to_string(),
                history: 1,
                max_value_size: 512 * 1024,
                ..Default::default()
            },
        )
        .await?;

        ensure_bucket(
            &js,
            kv::Config {
                bucket: LOCK_BUCKET.to_string(),
                description: "Namespace graph code indexing locks".to_string(),
                history: 5,
                max_value_size: 128 * 1024,
                max_age: DEFAULT_LOCK_TTL,
                ..Default::default()
            },
        )
        .await?;

        ensure_bucket(
            &js,
            kv::Config {
                bucket: STATE_BUCKET.to_string(),
                description: "Namespace graph code indexing last successful state".to_string(),
                history: 5,
                max_value_size: 256 * 1024,
                ..Default::default()
            },
        )
        .await?;

        ensure_bucket(
            &js,
            kv::Config {
                bucket: PATH_STATE_BUCKET.to_string(),
                description: "Namespace graph project path lookup for code indexing".to_string(),
                history: 5,
                max_value_size: 256 * 1024,
                ..Default::default()
            },
        )
        .await?;

        ensure_bucket(
            &js,
            kv::Config {
                bucket: NAMESPACE_GRAPH_BUCKET.to_string(),
                description: "Namespace graph active database pointer".to_string(),
                history: 5,
                max_value_size: 256 * 1024,
                ..Default::default()
            },
        )
        .await?;

        Ok(Self { js })
    }

    async fn pending_store(&self) -> Result<Store> {
        self.js
            .get_key_value(PENDING_BUCKET)
            .await
            .with_context(|| format!("opening KV bucket {PENDING_BUCKET}"))
    }

    async fn lock_store(&self) -> Result<Store> {
        self.js
            .get_key_value(LOCK_BUCKET)
            .await
            .with_context(|| format!("opening KV bucket {LOCK_BUCKET}"))
    }

    async fn state_store(&self) -> Result<Store> {
        self.js
            .get_key_value(STATE_BUCKET)
            .await
            .with_context(|| format!("opening KV bucket {STATE_BUCKET}"))
    }

    pub async fn namespace_graph_store(&self) -> Result<Store> {
        self.js
            .get_key_value(NAMESPACE_GRAPH_BUCKET)
            .await
            .with_context(|| format!("opening KV bucket {NAMESPACE_GRAPH_BUCKET}"))
    }

    /// Update or insert a pending job entry.
    pub async fn upsert_pending(&self, entry: &PendingEntry) -> Result<()> {
        let store = self.pending_store().await?;
        let payload = serde_json::to_vec(entry)?;
        store
            .put(entry.key(), payload.into())
            .await
            .with_context(|| format!("storing pending entry under key {}", entry.key()))?;
        Ok(())
    }

    /// Fetch a single pending entry by identifiers.
    pub async fn get_pending(
        &self,
        namespace_id: i64,
        project_id: i64,
        branch: &str,
    ) -> Result<Option<PendingEntry>> {
        let store = self.pending_store().await?;
        let key = pending_key(namespace_id, project_id, branch);
        Ok(read_entry::<PendingEntry>(&store, &key).await?)
    }

    /// Return all pending entries across namespaces.
    pub async fn list_all_pending(&self) -> Result<Vec<(String, PendingEntry)>> {
        let store = self.pending_store().await?;
        let mut keys = store.keys().await?.boxed();
        let mut items = Vec::new();

        while let Some(key) = keys.try_next().await? {
            if let Some(value) = read_entry::<PendingEntry>(&store, &key).await? {
                items.push((key, value));
            }
        }

        items.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(items)
    }

    /// Remove a pending key (after successful indexing or cancellation).
    pub async fn delete_pending_key(&self, key: &str) -> Result<()> {
        let store = self.pending_store().await?;
        store
            .delete(key)
            .await
            .with_context(|| format!("deleting pending key {key}"))?;
        Ok(())
    }

    /// Attempt to acquire a lock for the given project/branch.
    pub async fn try_acquire_lock(
        &self,
        lock: &LockEntry,
        ttl: Option<Duration>,
    ) -> Result<LockResult> {
        let store = self.lock_store().await?;
        let key = lock.key();
        let ttl = ttl.unwrap_or(DEFAULT_LOCK_TTL);
        let payload = serde_json::to_vec(lock)?;
        match store
            .create_with_ttl(key.clone(), payload.into(), ttl)
            .await
        {
            Ok(revision) => {
                debug!(
                    project_id = lock.project_id,
                    branch = %lock.branch,
                    revision,
                    "acquired indexing lock"
                );
                Ok(LockResult::Acquired(LockToken { key, revision }))
            }
            Err(err) if err.kind() == kv::CreateErrorKind::AlreadyExists => {
                Ok(LockResult::AlreadyLocked)
            }
            Err(err) => Err(err).context("acquiring lock entry"),
        }
    }

    /// Release a previously acquired lock if the revision still matches.
    pub async fn release_lock(&self, token: LockToken) -> Result<()> {
        let store = self.lock_store().await?;
        store
            .delete_expect_revision(&token.key, Some(token.revision))
            .await
            .with_context(|| format!("releasing lock {}", token.key))?;
        Ok(())
    }

    /// Record the last successful indexing state.
    pub async fn put_state(&self, state: &IndexState) -> Result<()> {
        let store = self.state_store().await?;
        let payload = serde_json::to_vec(state)?;
        store
            .put(state.key(), payload.into())
            .await
            .with_context(|| format!("updating state key {}", state.key()))?;
        self.put_path_state_if_present(state).await?;
        Ok(())
    }

    /// Fetch previously recorded indexing state, if any.
    pub async fn get_state(&self, project_id: i64, branch: &str) -> Result<Option<IndexState>> {
        let store = self.state_store().await?;
        let key = state_key(project_id, branch);
        Ok(read_entry::<IndexState>(&store, &key).await?)
    }

    /// List all stored indexing states across projects/branches.
    pub async fn list_all_states(&self) -> Result<Vec<(String, IndexState)>> {
        let store = self.state_store().await?;
        let mut keys = store.keys().await?.boxed();
        let mut items = Vec::new();

        while let Some(key) = keys.try_next().await? {
            if let Some(value) = read_entry::<IndexState>(&store, &key).await? {
                items.push((key, value));
            }
        }

        items.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(items)
    }

    /// Record the latest namespace graph database pointer.
    pub async fn put_namespace_graph_state(&self, state: &NamespaceGraphState) -> Result<()> {
        let store = self.namespace_graph_store().await?;
        let payload = serde_json::to_vec(state)?;
        store
            .put(NAMESPACE_GRAPH_KEY, payload.into())
            .await
            .with_context(|| "storing namespace graph state")?;
        Ok(())
    }

    /// Fetch the current namespace graph state, if any.
    pub async fn get_namespace_graph_state(&self) -> Result<Option<NamespaceGraphState>> {
        let store = self.namespace_graph_store().await?;
        Ok(read_entry::<NamespaceGraphState>(&store, NAMESPACE_GRAPH_KEY).await?)
    }

    /// Retrieve the current lock metadata and revision, if any.
    pub async fn lock_info(
        &self,
        project_id: i64,
        branch: &str,
    ) -> Result<Option<(LockEntry, LockToken)>> {
        let store = self.lock_store().await?;
        let key = lock_key(project_id, branch);
        match store.entry(&key).await {
            Ok(Some(entry)) if entry.operation == kv::Operation::Put => {
                let lock: LockEntry = serde_json::from_slice(&entry.value)
                    .with_context(|| format!("deserialising lock entry {key}"))?;
                let token = LockToken {
                    key,
                    revision: entry.revision,
                };
                Ok(Some((lock, token)))
            }
            Ok(Some(_)) | Ok(None) => Ok(None),
            Err(err) => Err(err).with_context(|| format!("reading lock entry {key}")),
        }
    }

    /// Check if a branch is currently locked.
    pub async fn has_lock(&self, project_id: i64, branch: &str) -> Result<bool> {
        Ok(self.lock_info(project_id, branch).await?.is_some())
    }

    async fn path_store(&self) -> Result<Store> {
        self.js
            .get_key_value(PATH_STATE_BUCKET)
            .await
            .with_context(|| format!("opening KV bucket {PATH_STATE_BUCKET}"))
    }

    async fn put_path_state_if_present(&self, state: &IndexState) -> Result<()> {
        let Some(project_path) = state.project_full_path.as_deref() else {
            return Ok(());
        };
        let Some(database_path) = state.database_path.as_deref() else {
            return Ok(());
        };
        let store = self.path_store().await?;
        let payload = serde_json::to_vec(&ProjectPathState {
            project_id: state.project_id,
            branch: state.branch.clone(),
            project_full_path: project_path.to_string(),
            database_path: database_path.to_string(),
            indexed_at: state.indexed_at,
        })?;

        store
            .put(path_state_key(project_path, &state.branch), payload.into())
            .await
            .with_context(|| {
                format!(
                    "updating path state for {project_path} branch {}",
                    state.branch
                )
            })?;

        Ok(())
    }

    pub async fn get_state_by_path(
        &self,
        project_path: &str,
        branch: &str,
    ) -> Result<Option<ProjectPathState>> {
        let store = self.path_store().await?;
        let key = path_state_key(project_path, branch);
        read_entry::<ProjectPathState>(&store, &key).await
    }
}

/// Result returned when attempting to acquire a lock.
#[derive(Debug)]
pub enum LockResult {
    Acquired(LockToken),
    AlreadyLocked,
}

/// Token used to release a lock safely.
#[derive(Debug)]
pub struct LockToken {
    pub key: String,
    pub revision: u64,
}

pub fn encode_branch_component(branch: &str) -> String {
    URL_SAFE_NO_PAD.encode(branch)
}

pub fn pending_key(namespace_id: i64, project_id: i64, branch: &str) -> String {
    format!(
        "{namespace_id}/{project_id}/{}",
        encode_branch_component(branch)
    )
}

pub fn lock_key(project_id: i64, branch: &str) -> String {
    format!("{project_id}/{}", encode_branch_component(branch))
}

pub fn state_key(project_id: i64, branch: &str) -> String {
    format!("{project_id}/{}", encode_branch_component(branch))
}

pub fn path_state_key(project_path: &str, branch: &str) -> String {
    format!(
        "{}/{}",
        encode_branch_component(project_path),
        encode_branch_component(branch)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_state_key_encodes_components() {
        let key = path_state_key("group/project", "feature/new");
        assert_eq!(
            key,
            format!(
                "{}/{}",
                encode_branch_component("group/project"),
                encode_branch_component("feature/new")
            )
        );
    }
}

async fn ensure_bucket(js: &jetstream::Context, config: kv::Config) -> Result<()> {
    match js.get_key_value(&config.bucket).await {
        Ok(_) => Ok(()),
        Err(_) => {
            js.create_key_value(config)
                .await
                .with_context(|| "creating key-value bucket")?;
            Ok(())
        }
    }
}

async fn read_entry<T>(store: &Store, key: &str) -> Result<Option<T>>
where
    T: for<'de> Deserialize<'de>,
{
    match store.get(key).await {
        Ok(Some(value)) => {
            let entry = serde_json::from_slice::<T>(&value)
                .with_context(|| format!("deserialising value for key {key}"))?;
            Ok(Some(entry))
        }
        Ok(None) => Ok(None),
        Err(err) => Err(err).with_context(|| format!("reading key {key}")),
    }
}
