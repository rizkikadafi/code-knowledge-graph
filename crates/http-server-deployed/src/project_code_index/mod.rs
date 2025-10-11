use std::path::PathBuf;

#[cfg(test)]
use std::sync::Arc;

use anyhow::{Context, Result};
use deltalake::datafusion::prelude::SessionContext;
use deltalake::DeltaTableBuilder;
use gitaly::{GitalyClient, GitalyConfig};
use indexer::deployed::DeployedIndexingExecutor;
use indexer::indexer::IndexingConfig;
use tempfile::TempDir;
use tokio::fs;
use tracing::{info, warn};

use crate::namespace_graph::path_builder::build_path_lookup;
use crate::nats_kv::encode_branch_component;
use crate::DATABASE_PATH;

#[derive(Clone, Debug)]
pub struct DataRoot {
    pub root: PathBuf,
}

impl DataRoot {
    pub fn system_default() -> Self {
        let root = std::env::var("GKG_DATA_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                let home = dirs::home_dir().unwrap_or(std::env::temp_dir());
                home.join(".gkg")
            });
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

pub struct ProjectIndexingOutcome {
    pub project_full_path: Option<String>,
}

/// Fetch a specific branch (optionally pinned to a commit), index, and persist outputs beneath
/// the branch-scoped directory under the DataRoot.
pub async fn fetch_and_index_branch(
    cfg: &GitalyConfig,
    repo_id: u64,
    branch: &str,
    commit: Option<&str>,
    root: &DataRoot,
) -> Result<ProjectIndexingOutcome> {
    let temp_dir = TempDir::new()?;
    let checkout_dir = temp_dir.path().join("repo");
    tracing::info!(address = %cfg.address, token = ?cfg.token, ?checkout_dir, "fetch_and_index_branch preparing checkout");
    tracing::info!(address = %cfg.address, token = ?cfg.token, ?checkout_dir, "Fetching repository from Gitaly");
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

    let project_full_path = match fetch_project_full_path_from_delta(repo_id as i64).await {
        Ok(value) => value,
        Err(err) => {
            warn!(
                ?err,
                project_id = repo_id,
                "Failed to fetch project_full_path from Delta Lake"
            );
            None
        }
    };

    Ok(ProjectIndexingOutcome { project_full_path })
}

async fn fetch_project_full_path_from_delta(project_id: i64) -> Result<Option<String>> {
    let delta_root = std::env::var("DELTA_LAKE_ROOT").unwrap_or_else(|_| {
        let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
        home.join(".gkg")
            .join("delta")
            .to_string_lossy()
            .to_string()
    });

    let ctx = std::sync::Arc::new(SessionContext::new());

    let projects_path = PathBuf::from(&delta_root).join("projects");
    if !projects_path.exists() {
        return Ok(None);
    }

    let projects_table = DeltaTableBuilder::from_uri(projects_path.to_str().unwrap())
        .load()
        .await
        .context("Failed to open projects Delta table")?;

    ctx.register_table("projects", std::sync::Arc::new(projects_table))
        .context("Failed to register projects table")?;

    let namespaces_path = PathBuf::from(&delta_root).join("namespaces");
    if !namespaces_path.exists() {
        return Ok(None);
    }

    let namespaces_table = DeltaTableBuilder::from_uri(namespaces_path.to_str().unwrap())
        .load()
        .await
        .context("Failed to open namespaces Delta table")?;

    ctx.register_table("namespaces", std::sync::Arc::new(namespaces_table))
        .context("Failed to register namespaces table")?;

    let path_lookup = build_path_lookup(ctx)
        .await
        .context("Failed to build path lookup from Delta Lake")?;

    Ok(path_lookup.project_paths.get(&project_id).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use tempfile::tempdir;

    struct EnvGuard {
        key: &'static str,
        original: Option<String>,
    }

    impl EnvGuard {
        fn new(key: &'static str) -> Self {
            let original = env::var(key).ok();
            env::remove_var(key);
            Self { key, original }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            if let Some(value) = &self.original {
                env::set_var(self.key, value);
            } else {
                env::remove_var(self.key);
            }
        }
    }

    #[test]
    fn data_root_uses_env_override() {
        let guard = EnvGuard::new("GKG_DATA_ROOT");
        let tmp = tempdir().unwrap();
        env::set_var("GKG_DATA_ROOT", tmp.path());

        let root = DataRoot::system_default();

        assert_eq!(root.root, tmp.path());

        drop(guard);
    }
}
