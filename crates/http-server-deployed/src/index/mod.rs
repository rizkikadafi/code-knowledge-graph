use std::path::{Path, PathBuf};

use anyhow::Result;
use tokio::fs;

use gitaly::{GitalyClient, GitalyConfig};
use indexer::deployed::executor::DeployedIndexingExecutor;
use indexer::indexer::IndexingConfig;
use tempfile::TempDir;
use tracing::info;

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
}

pub fn nested_path_for_id(repo_id: u64) -> PathBuf {
    // Format to at least 9 digits; pad with leading zeros
    let id_str = format!("{repo_id:09}");
    let mut parts = Vec::with_capacity((id_str.len() + 2) / 3);
    let bytes = id_str.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let end = (i + 3).min(bytes.len());
        parts.push(std::str::from_utf8(&bytes[i..end]).unwrap());
        i += 3;
    }
    parts.iter().collect::<PathBuf>()
}

/// Fetch into a temporary directory, run a full index, then clean up the temp directory.
/// Output DB/parquet are written under the permanent DataRoot.
pub async fn fetch_and_index_full(
    cfg: &GitalyConfig,
    repo_id: u64,
    commit: Option<&str>,
    root: &DataRoot,
) -> Result<()> {
    // Create ephemeral temp dir for repository checkout
    let temp_dir = TempDir::new()?;
    let checkout_dir = temp_dir.path().join("repo");
    fs::create_dir_all(&checkout_dir).await?;

    // Pull repository into temp location
    let client = GitalyClient::connect(cfg).await?;
    client
        .pull_and_extract_repository(cfg, &checkout_dir, commit)
        .await?;

    // Prepare output locations under ~/.gkg (persistent)
    root.ensure_exists().await?;
    let parquet_out = root.nested_repo_base(repo_id).join("parquet");
    let db_out = root.nested_repo_base(repo_id).join(DATABASE_PATH);
    // check if the database directory exists
    if db_out.exists() {
        fs::remove_file(&db_out).await?;
        fs::remove_dir_all(&parquet_out).await?;
        info!("Removed existing database file: {:?}", db_out);
        info!("Removed existing parquet directory: {:?}", parquet_out);
    }
    fs::create_dir_all(&parquet_out).await?;
    fs::create_dir_all(&db_out).await?;

    // Run full indexing via deployed executor
    let executor = DeployedIndexingExecutor::new(
        checkout_dir.clone(),
        db_out.clone(),
        parquet_out.clone(),
        IndexingConfig::default(),
    );
    // Execute and ignore returned stats here; errors will bubble up
    let _stats = executor.execute().await.map_err(anyhow::Error::msg)?;

    // Temp dir is cleaned automatically when TempDir drops
    Ok(())
}


