use std::env;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::Context as AnyhowContext;
use async_nats::jetstream;
use tokio::time::{interval, sleep};
use tracing::{debug, error, info, warn};

use crate::gitlab_client::GitLabClient;
use crate::project_code_index::{fetch_and_index_branch, DataRoot};
use crate::namespace_graph::builder::build_namespace_graph;
use crate::nats_kv::{
    CodeIndexKv, IndexState, LockEntry, LockResult, LockToken, NamespaceGraphState, PendingEntry,
    DEFAULT_LOCK_TTL,
};
use crate::DATABASE_PATH;
use chrono::Utc;
use gitaly::GitalyConfig;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct NamespaceIndexerConfig {
    pub delta_lake_root: PathBuf,
    pub parquet_output_dir: Option<PathBuf>,
    pub kuzu_database_path: Option<PathBuf>,
    pub interval: Duration,
    pub reconnect_delay: Duration,
    pub nats_url: Option<String>,
    pub worker_id: String,
    pub namespace_graph_path: Option<Arc<RwLock<PathBuf>>>,
}

impl Default for NamespaceIndexerConfig {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
        let delta_root = home.join(".gkg").join("delta");
        let kuzu_db_path = Some(home.join(".gkg").join("namespace_graph.kz"));
        let parquet_output_dir = Some(
            env::var("GKG_PARQUET_OUTPUT_DIR").map_or(home.join(".gkg").join("parquet"), |path| {
                PathBuf::from(path)
            }),
        );
        info!(
            parquet_output_dir = %parquet_output_dir.as_ref().unwrap().display(),
            "Parquet output directory"
        );

        Self {
            delta_lake_root: delta_root,
            parquet_output_dir: parquet_output_dir,
            kuzu_database_path: kuzu_db_path,
            interval: Duration::from_secs(60), // 1 minute
            reconnect_delay: Duration::from_secs(5),
            nats_url: None,
            worker_id: Uuid::new_v4().to_string(),
            namespace_graph_path: None,
        }
    }
}

/// Spawns a background task that runs the namespace indexer on a periodic interval
pub fn spawn_namespace_indexer_scheduler(config: NamespaceIndexerConfig) {
    let cfg = Arc::new(config);
    tokio::spawn(async move {
        loop {
            match run_scheduler_loop(cfg.clone()).await {
                Ok(()) => {
                    info!("Namespace indexer scheduler exited cleanly");
                    break;
                }
                Err(err) => {
                    warn!(?err, "Namespace indexer scheduler error, retrying");
                    sleep(cfg.reconnect_delay).await;
                }
            }
        }
    });
}

async fn run_scheduler_loop(config: Arc<NamespaceIndexerConfig>) -> anyhow::Result<()> {
    info!(
        interval_secs = config.interval.as_secs(),
        delta_root = %config.delta_lake_root.display(),
        "Starting namespace indexer scheduler"
    );

    let mut ticker = interval(config.interval);

    loop {
        ticker.tick().await;

        info!("Running scheduled namespace indexer");
        match run_indexer_cycle(&config).await {
            Ok(()) => {
                info!("Namespace indexer cycle completed successfully");
            }
            Err(err) => {
                error!(?err, "Namespace indexer cycle failed");
                // Continue running despite errors
            }
        }
    }
}

async fn run_indexer_cycle(config: &NamespaceIndexerConfig) -> anyhow::Result<()> {
    // Create temporary directory for parquet outputs
    let temp_dir = tempfile::tempdir()?;
    let parquet_output = config
        .parquet_output_dir
        .clone()
        .unwrap_or_else(|| temp_dir.path().to_path_buf());

    info!(
    parquet_dir = %parquet_output.display(),
        "Created temporary directory for parquet files"
    );

    // Generate version for this build
    let version = chrono::Utc::now().timestamp();
    let version_str = format!("v{}", version);

    // Build to versioned path
    let base_path = config.kuzu_database_path.as_ref().unwrap();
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

    let versioned_path = parent.join(format!("{}_{}{}", base_name, version_str, extension));

    info!(
        versioned_path = %versioned_path.display(),
        version = %version_str,
        "Building namespace graph to versioned path"
    );

    // Build the namespace graph in Kuzu at the versioned path
    build_namespace_graph(&config.delta_lake_root, &parquet_output, &versioned_path).await?;

    if let Some(path_handle) = &config.namespace_graph_path {
        if let Ok(mut guard) = path_handle.write() {
            *guard = versioned_path.clone();
        }
    }

    info!(
        versioned_path = %versioned_path.display(),
        "Built namespace graph in versioned Kuzu database"
    );

    if let Some(nats_url) = &config.nats_url {
        let client = async_nats::connect(nats_url)
            .await
            .with_context(|| format!("connecting to NATS at {nats_url}"))?;
        let js = jetstream::new(client);
        let kv = CodeIndexKv::new(js).await?;

        if let Err(err) = kv
            .put_namespace_graph_state(&NamespaceGraphState {
                database_path: versioned_path.to_string_lossy().to_string(),
                version: Some(version_str.clone()),
                updated_at: Utc::now(),
            })
            .await
        {
            error!(?err, "Failed to update namespace graph state in KV");
        }

        if let Err(err) = process_code_index_queue(&kv, &config.worker_id).await {
            error!(?err, "Failed to process code indexing queue");
        }
    } else {
        info!(
            "NATS URL not configured; skipping code indexing queue and namespace graph state publish"
        );
    }

    // Clean up old versioned files (keep last 2 versions)
    cleanup_old_versions(parent, base_name, extension, 2)?;

    Ok(())
}

async fn process_code_index_queue(kv: &CodeIndexKv, worker_id: &str) -> anyhow::Result<()> {
    let pending: Vec<(String, PendingEntry)> = kv.list_all_pending().await?;

    if pending.is_empty() {
        info!("No pending code indexing jobs");
        return Ok(());
    }

    info!(count = pending.len(), "Found pending code indexing jobs");

    let gitlab_client =
        GitLabClient::from_env().context("initializing GitLab client for code indexing")?;
    let data_root = DataRoot::system_default();
    data_root
        .ensure_exists()
        .await
        .context("ensuring data root exists")?;

    for (key, entry) in pending {
        let lock_entry = LockEntry {
            project_id: entry.project_id,
            branch: entry.branch.clone(),
            worker_id: worker_id.to_string(),
            acquired_at: Utc::now(),
            ttl_secs: DEFAULT_LOCK_TTL.as_secs(),
        };

        match kv.try_acquire_lock(&lock_entry, None).await? {
            LockResult::AlreadyLocked => {
                debug!(
                    project_id = entry.project_id,
                    branch = %entry.branch,
                    "Branch already locked; skipping pending entry"
                );
                continue;
            }
            LockResult::Acquired(token) => {
                if let Err(err) =
                    process_pending_entry(kv, &gitlab_client, &data_root, &key, entry, token).await
                {
                    error!(?err, project_id = lock_entry.project_id, branch = %lock_entry.branch, "Failed to process code indexing job");
                }
            }
        }
    }

    Ok(())
}

async fn process_pending_entry(
    kv: &CodeIndexKv,
    gitlab_client: &GitLabClient,
    data_root: &DataRoot,
    key: &str,
    entry: PendingEntry,
    token: LockToken,
) -> anyhow::Result<()> {
    let project_id = entry.project_id;
    let branch = entry.branch.clone();
    info!(project_id, branch = %branch, "Starting code indexing job");

    let branch_root = data_root.branch_repo_base(project_id as u64, &branch);
    let database_path = branch_root
        .join(DATABASE_PATH)
        .to_string_lossy()
        .to_string();

    let result = async {
        tracing::info!(project_id, branch = %branch, "Requesting Gitaly connection info");
        let gitaly_info = gitlab_client
            .get_gitaly_connection_info(project_id)
            .await
            .with_context(|| format!("fetching Gitaly connection info for project {project_id}"))?;

        let gitaly_cfg = GitalyConfig {
            address: gitaly_info.address,
            storage_name: gitaly_info.storage,
            relative_path: gitaly_info.path,
            token: gitaly_info.token,
        };

        tracing::info!(project_id, branch = %branch, address = %gitaly_cfg.address, token = ?gitaly_cfg.token, "Invoking fetch_and_index_branch");
        let outcome = fetch_and_index_branch(
            &gitaly_cfg,
            project_id as u64,
            &branch,
            entry.commit_to.as_deref(),
            data_root,
        )
        .await
        .with_context(|| format!("indexing project {project_id} branch {branch}"))?;

        kv.put_state(&IndexState {
            project_id,
            branch: branch.clone(),
            last_event_id: entry.event_id,
            last_commit: entry.commit_to.clone(),
            indexed_at: Utc::now(),
            database_path: Some(database_path.clone()),
            project_full_path: outcome.project_full_path.clone(),
        })
        .await
        .with_context(|| {
            format!("updating index state for project {project_id} branch {branch}")
        })?;

        kv.delete_pending_key(key)
            .await
            .with_context(|| format!("removing pending key {key}"))?;

        info!(project_id, branch = %branch, "Completed code indexing job");

        Ok(())
    }
    .await;

    match result {
        Ok(()) => {
            if let Err(err) = kv.release_lock(token).await {
                warn!(?err, project_id, branch = %branch, "Failed to release indexing lock");
            }
            Ok(())
        }
        Err(err) => {
            if is_transient_error(&err) {
                warn!(?err, project_id, branch = %branch, "Transient error during indexing, will retry later");
            } else {
                warn!(?err, project_id, branch = %branch, "Permanent error during indexing, removing from queue");
                if let Err(delete_err) = kv.delete_pending_key(key).await {
                    warn!(?delete_err, project_id, branch = %branch, "Failed to remove failed job from pending queue");
                }
            }
            
            if let Err(lock_err) = kv.release_lock(token).await {
                warn!(?lock_err, project_id, branch = %branch, "Failed to release indexing lock");
            }
            
            Err(err)
        }
    }
}

fn is_transient_error(err: &anyhow::Error) -> bool {
    let err_str = err.to_string().to_lowercase();
    
    err_str.contains("delta") && err_str.contains("not found")
        || err_str.contains("projects delta table")
        || err_str.contains("namespaces delta table")
        || err_str.contains("failed to open projects delta table")
        || err_str.contains("failed to open namespaces delta table")
}

fn cleanup_old_versions(
    dir: &std::path::Path,
    base_name: &str,
    extension: &str,
    keep_count: usize,
) -> anyhow::Result<()> {
    use std::fs;

    let pattern = format!("{}_v", base_name);

    let mut version_files: Vec<(i64, std::path::PathBuf)> = Vec::new();

    if let Ok(entries) = fs::read_dir(dir) {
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

    // Delete old versions beyond keep_count
    for (version, path) in version_files.iter().skip(keep_count) {
        info!(
            path = %path.display(),
            version = version,
            "Deleting old versioned database"
        );

        if path.is_dir() {
            if let Err(e) = fs::remove_dir_all(path) {
                warn!(?e, path = %path.display(), "Failed to delete old version directory");
            }
        } else if let Err(e) = fs::remove_file(path) {
            warn!(?e, path = %path.display(), "Failed to delete old version file");
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitlab_lake::delta_writer::{ColumnValue, DeltaLakeWriter, RawChange, TableKind};
    use std::time::Duration;
    use tempfile::TempDir;
    use uuid::Uuid;

    #[tokio::test]
    async fn scheduler_runs_indexer_cycle() -> anyhow::Result<()> {
        let delta_dir = TempDir::new()?;
        let kuzu_dir = TempDir::new()?;
        let parquet_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let config = NamespaceIndexerConfig {
            delta_lake_root: delta_dir.path().to_path_buf(),
            kuzu_database_path: Some(kuzu_dir.path().join("namespace_graph.db")),
            parquet_output_dir: Some(parquet_dir.path().to_path_buf()),
            interval: Duration::from_secs(1),
            reconnect_delay: Duration::from_secs(1),
            nats_url: None,
            worker_id: Uuid::new_v4().to_string(),
            namespace_graph_path: None,
        };

        // Run one cycle directly (not via spawn, to keep test synchronous)
        run_indexer_cycle(&config).await?;

        // Verify a versioned Kuzu database was created
        let parent = config
            .kuzu_database_path
            .as_ref()
            .expect("kuzu_database_path should be set")
            .parent()
            .expect("kuzu path should have parent");
        let filename = config
            .kuzu_database_path
            .as_ref()
            .expect("kuzu_database_path should be set")
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("namespace_graph.db");
        let base_name = if let Some(pos) = filename.rfind('.') {
            &filename[..pos]
        } else {
            filename
        };

        let mut found_versioned_file = false;
        if let Ok(entries) = std::fs::read_dir(parent) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if name.starts_with(&format!("{}_v", base_name)) {
                        found_versioned_file = true;
                        break;
                    }
                }
            }
        }

        assert!(
            found_versioned_file,
            "Expected to find a versioned database file matching pattern {}_v*",
            base_name
        );

        Ok(())
    }

    #[tokio::test]
    async fn scheduler_continues_on_error() -> anyhow::Result<()> {
        // Use an empty delta directory without seeding it to trigger an error
        let delta_dir = TempDir::new()?;
        let kuzu_dir = TempDir::new()?;
        let parquet_dir = TempDir::new()?;

        let config = NamespaceIndexerConfig {
            delta_lake_root: delta_dir.path().to_path_buf(),
            kuzu_database_path: Some(kuzu_dir.path().join("namespace_graph.db")),
            parquet_output_dir: Some(parquet_dir.path().to_path_buf()),
            interval: Duration::from_millis(100),
            reconnect_delay: Duration::from_millis(50),
            nats_url: None,
            worker_id: Uuid::new_v4().to_string(),
            namespace_graph_path: None,
        };

        // Spawn the scheduler and verify it doesn't panic even with errors
        spawn_namespace_indexer_scheduler(config);

        // Let it run for a brief moment (should log errors but continue)
        tokio::time::sleep(Duration::from_millis(300)).await;

        // If we reach here without panic, the test passes
        Ok(())
    }

    async fn seed_delta(temp_dir: &TempDir) -> anyhow::Result<()> {
        let writer = DeltaLakeWriter::new(temp_dir.path().to_path_buf());

        let namespaces = vec![RawChange::upsert(1)
            .set("name", Some(ColumnValue::String("Root".into())))
            .set("path", Some(ColumnValue::String("root".into())))
            .set(
                "description",
                Some(ColumnValue::String("Root group".into())),
            )
            .set("type", Some(ColumnValue::String("Group".into())))
            .set("visibility_level", Some(ColumnValue::Int64(20)))
            .set("traversal_ids", Some(ColumnValue::Int64List(vec![1])))
            .set("parent_id", None)
            .set("organization_id", Some(ColumnValue::Int64(1)))
            .set("created_at", Some(ColumnValue::String("2024-01-01".into())))
            .set("updated_at", Some(ColumnValue::String("2024-01-02".into())))];
        writer
            .apply_changes(TableKind::Namespaces, namespaces)
            .await?;

        let projects = vec![RawChange::upsert(10)
            .set("name", Some(ColumnValue::String("Root Project".into())))
            .set("path", Some(ColumnValue::String("root/project".into())))
            .set(
                "description",
                Some(ColumnValue::String("Root project".into())),
            )
            .set("namespace_id", Some(ColumnValue::Int64(1)))
            .set("visibility_level", Some(ColumnValue::Int64(20)))
            .set("archived", Some(ColumnValue::Boolean(false)))
            .set("created_at", Some(ColumnValue::String("2024-02-01".into())))
            .set("updated_at", Some(ColumnValue::String("2024-02-02".into())))
            .set(
                "last_activity_at",
                Some(ColumnValue::String("2024-02-03".into())),
            )];
        writer.apply_changes(TableKind::Projects, projects).await?;

        // Seed minimal users and members tables to satisfy indexer requirements
        let users = vec![RawChange::upsert(100)
            .set("username", Some(ColumnValue::String("testuser".into())))
            .set("name", Some(ColumnValue::String("Test User".into())))
            .set("state", Some(ColumnValue::String("active".into())))
            .set(
                "email",
                Some(ColumnValue::String("test@example.com".into())),
            )
            .set("created_at", Some(ColumnValue::String("2024-01-01".into())))
            .set("updated_at", Some(ColumnValue::String("2024-01-02".into())))];
        writer.apply_changes(TableKind::Users, users).await?;

        let members = vec![RawChange::upsert(1)
            .set("user_id", Some(ColumnValue::Int64(100)))
            .set("source_id", Some(ColumnValue::Int64(10)))
            .set("source_type", Some(ColumnValue::String("Project".into())))
            .set("access_level", Some(ColumnValue::Int64(40)))
            .set("state", Some(ColumnValue::Int64(0)))
            .set("notification_level", Some(ColumnValue::Int64(3)))
            .set("created_at", Some(ColumnValue::String("2024-03-01".into())))];
        writer.apply_changes(TableKind::Members, members).await?;

        // Seed minimal issues table
        let issues = vec![RawChange::upsert(1000)
            .set("title", Some(ColumnValue::String("Test Issue".into())))
            .set("project_id", Some(ColumnValue::Int64(10)))
            .set("namespace_id", Some(ColumnValue::Int64(1)))
            .set("author_id", Some(ColumnValue::Int64(100)))
            .set("state_id", Some(ColumnValue::Int64(1)))
            .set("iid", Some(ColumnValue::Int64(1)))
            .set("created_at", Some(ColumnValue::String("2024-04-01".into())))];
        writer.apply_changes(TableKind::Issues, issues).await?;

        // Seed minimal merge_requests table
        let merge_requests = vec![RawChange::upsert(2000)
            .set("title", Some(ColumnValue::String("Test MR".into())))
            .set("target_project_id", Some(ColumnValue::Int64(10)))
            .set("source_project_id", Some(ColumnValue::Int64(10)))
            .set("author_id", Some(ColumnValue::Int64(100)))
            .set("state_id", Some(ColumnValue::Int64(1)))
            .set("iid", Some(ColumnValue::Int64(1)))
            .set("created_at", Some(ColumnValue::String("2024-05-01".into())))];
        writer
            .apply_changes(TableKind::MergeRequests, merge_requests)
            .await?;

        // Seed minimal issue_assignees table
        let issue_assignees = vec![RawChange::upsert(1000)
            .with_composite_key("issue_id", 1000)
            .with_composite_key("user_id", 100)
            .set("namespace_id", Some(ColumnValue::Int64(1)))];
        writer
            .apply_changes(TableKind::IssueAssignees, issue_assignees)
            .await?;

        // Seed minimal merge_request_assignees table
        let mr_assignees = vec![RawChange::upsert(1)
            .set("merge_request_id", Some(ColumnValue::Int64(2000)))
            .set("user_id", Some(ColumnValue::Int64(100)))
            .set("created_at", Some(ColumnValue::String("2024-05-01".into())))];
        writer
            .apply_changes(TableKind::MergeRequestAssignees, mr_assignees)
            .await?;

        let mr_reviewers = vec![RawChange::upsert(1)
            .set("merge_request_id", Some(ColumnValue::Int64(2000)))
            .set("user_id", Some(ColumnValue::Int64(100)))
            .set("state", Some(ColumnValue::Int64(3)))
            .set("created_at", Some(ColumnValue::String("2024-05-02".into())))
            .set("updated_at", Some(ColumnValue::String("2024-05-03".into())))];
        writer
            .apply_changes(TableKind::MergeRequestReviewers, mr_reviewers)
            .await?;

        // Seed minimal issue_links table
        let issue_links = vec![RawChange::upsert(1)
            .set("source_id", Some(ColumnValue::Int64(1000)))
            .set("target_id", Some(ColumnValue::Int64(1000)))
            .set("link_type", Some(ColumnValue::Int64(0)))
            .set("namespace_id", Some(ColumnValue::Int64(1)))
            .set("created_at", Some(ColumnValue::String("2024-04-01".into())))];
        writer
            .apply_changes(TableKind::IssueLinks, issue_links)
            .await?;

        // Seed minimal merge_requests_closing_issues table
        let mr_closes_issues = vec![RawChange::upsert(1)
            .set("merge_request_id", Some(ColumnValue::Int64(2000)))
            .set("issue_id", Some(ColumnValue::Int64(1000)))
            .set("project_id", Some(ColumnValue::Int64(10)))
            .set("created_at", Some(ColumnValue::String("2024-05-01".into())))];
        writer
            .apply_changes(TableKind::MergeRequestsClosingIssues, mr_closes_issues)
            .await?;

        // Seed minimal epics tables
        let epics = vec![RawChange::upsert(4000)
            .set("iid", Some(ColumnValue::Int64(1)))
            .set("title", Some(ColumnValue::String("Scheduler Epic".into())))
            .set("description", Some(ColumnValue::String("Test epic".into())))
            .set("state_id", Some(ColumnValue::Int64(1)))
            .set("group_id", Some(ColumnValue::Int64(1)))
            .set("author_id", Some(ColumnValue::Int64(100)))
            .set("assignee_id", Some(ColumnValue::Int64(100)))
            .set("confidential", Some(ColumnValue::Boolean(false)))
            .set("color", Some(ColumnValue::String("#1068bf".into())))
            .set("start_date", Some(ColumnValue::String("2024-06-01".into())))
            .set("end_date", Some(ColumnValue::String("2024-06-10".into())))
            .set("created_at", Some(ColumnValue::String("2024-06-01".into())))
            .set("updated_at", Some(ColumnValue::String("2024-06-02".into())))];
        writer.apply_changes(TableKind::Epics, epics).await?;

        let epic_issues = vec![RawChange::upsert(1)
            .set("epic_id", Some(ColumnValue::Int64(4000)))
            .set("issue_id", Some(ColumnValue::Int64(1000)))
            .set("relative_position", Some(ColumnValue::Int64(10)))
            .set("namespace_id", Some(ColumnValue::Int64(1)))];
        writer
            .apply_changes(TableKind::EpicIssues, epic_issues)
            .await?;

        let related_epics = vec![RawChange::upsert(1)
            .set("source_id", Some(ColumnValue::Int64(4000)))
            .set("target_id", Some(ColumnValue::Int64(4000)))
            .set("link_type", Some(ColumnValue::Int64(0)))
            .set("group_id", Some(ColumnValue::Int64(1)))
            .set("created_at", Some(ColumnValue::String("2024-06-05".into())))
            .set("updated_at", Some(ColumnValue::String("2024-06-05".into())))];
        writer
            .apply_changes(TableKind::RelatedEpicLinks, related_epics)
            .await?;

        // Seed empty notes table (required by indexer but no notes in this test)
        let notes: Vec<RawChange> = vec![];
        writer.apply_changes(TableKind::Notes, notes).await?;

        Ok(())
    }
}
