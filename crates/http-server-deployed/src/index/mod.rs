use std::path::PathBuf;

use anyhow::Result;
use tokio::fs;

use gitaly::{GitalyClient, GitalyConfig};
use indexer::deployed::DeployedIndexingExecutor;
use indexer::indexer::IndexingConfig;
use tempfile::TempDir;
use tracing::info;

use crate::nats_kv::encode_branch_component;
use crate::DATABASE_PATH;

#[derive(Clone, Debug)]
pub struct DataRoot {
    pub root: PathBuf,
}

impl DataRoot {
    pub fn system_default() -> Self {
        let home = dirs::home_dir().unwrap_or(std::env::temp_dir());
        let root = home.join(".gkg");
        Self { root }
    }

    pub async fn ensure_exists(&self) -> Result<()> {
        fs::create_dir_all(self.root.join("repos")).await?;
        Ok(())
    }

    pub fn nested_repo_base(&self, repo_id: u64) -> PathBuf {
        let nested = nested_path_for_id(repo_id);
        self.root.join("repos").join(nested)
    }

    pub fn branch_repo_base(&self, repo_id: u64, branch: &str) -> PathBuf {
        let safe_branch = encode_branch_component(branch);
        self.nested_repo_base(repo_id)
            .join("branches")
            .join(safe_branch)
    }
}

pub fn nested_path_for_id(repo_id: u64) -> PathBuf {
    // Format to at least 9 digits; pad with leading zeros
    let id_str = format!("{repo_id:09}");
    let mut parts = Vec::with_capacity(id_str.len().div_ceil(3));
    let bytes = id_str.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let end = (i + 3).min(bytes.len());
        parts.push(std::str::from_utf8(&bytes[i..end]).unwrap());
        i += 3;
    }
    parts.iter().collect::<PathBuf>()
}

/// Fetch a specific branch (optionally pinned to a commit), index, and persist outputs beneath
/// the branch-scoped directory under the DataRoot.
pub async fn fetch_and_index_branch(
    cfg: &GitalyConfig,
    repo_id: u64,
    branch: &str,
    commit: Option<&str>,
    root: &DataRoot,
) -> Result<()> {
    let temp_dir = TempDir::new()?;
    let checkout_dir = temp_dir.path().join("repo");
    fs::create_dir_all(&checkout_dir).await?;

    let client = GitalyClient::connect(cfg).await?;
    let revision = commit.unwrap_or(branch);
    client
        .pull_and_extract_repository(cfg, &checkout_dir, Some(revision))
        .await?;

    root.ensure_exists().await?;
    let branch_root = root.branch_repo_base(repo_id, branch);

    if branch_root.exists() {
        if let Err(err) = fs::remove_dir_all(&branch_root).await {
            info!(
                ?err,
                project_id = repo_id,
                branch,
                "Failed to clear existing branch directory"
            );
        } else {
            info!(
                project_id = repo_id,
                branch, "Cleared existing branch directory"
            );
        }
    }

    fs::create_dir_all(&branch_root).await?;

    let parquet_out = branch_root.join("parquet");
    let db_out = branch_root.join(DATABASE_PATH);

    if parquet_out.exists() {
        let _ = fs::remove_dir_all(&parquet_out).await;
    }
    if db_out.exists() {
        let _ = fs::remove_dir_all(&db_out).await;
    }

    fs::create_dir_all(&parquet_out).await?;
    fs::create_dir_all(&db_out).await?;

    let executor = DeployedIndexingExecutor::new(
        checkout_dir.clone(),
        db_out.clone(),
        parquet_out.clone(),
        IndexingConfig::default(),
    );

    executor.execute().await.map_err(anyhow::Error::msg)?;

    info!(
        project_id = repo_id,
        branch, revision, "Indexed branch successfully"
    );

    Ok(())
}
