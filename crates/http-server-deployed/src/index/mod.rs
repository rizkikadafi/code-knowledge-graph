use std::fs::File;
use std::path::{Path, PathBuf};

#[cfg(test)]
use std::sync::Arc;

use anyhow::{Context, Result};
use arrow::array::{Array, StringArray};
use gitaly::{GitalyClient, GitalyConfig};
use indexer::deployed::DeployedIndexingExecutor;
use indexer::indexer::IndexingConfig;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use tempfile::TempDir;
use tokio::fs;
use tracing::{info, warn};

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

    let project_full_path = match extract_project_full_path(&parquet_out) {
        Ok(value) => value,
        Err(err) => {
            warn!(
                ?err,
                parquet_dir = %parquet_out.display(),
                "Failed to extract project_full_path from branches parquet"
            );
            None
        }
    };

    Ok(ProjectIndexingOutcome { project_full_path })
}

fn extract_project_full_path(parquet_dir: &Path) -> Result<Option<String>> {
    let branches_file = parquet_dir.join("branches.parquet");
    if !branches_file.exists() {
        return Ok(None);
    }

    let file = File::open(&branches_file)
        .with_context(|| format!("opening {}", branches_file.display()))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let mut reader = builder.build()?;

    while let Some(batch) = reader.next() {
        let batch = batch?;
        if let Some(column) = batch.column_by_name("project_full_path") {
            if let Some(array) = column.as_any().downcast_ref::<StringArray>() {
                for idx in 0..array.len() {
                    if !array.is_null(idx) {
                        return Ok(Some(array.value(idx).to_string()));
                    }
                }
            }
        }
    }

    Ok(None)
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

    #[test]
    fn extract_project_full_path_reads_first_non_null_value() {
        let tmp_dir = tempdir().unwrap();
        let parquet_path = tmp_dir.path().join("branches.parquet");

        let batch = arrow::record_batch::RecordBatch::try_new(
            arrow::datatypes::Schema::new(vec![arrow::datatypes::Field::new(
                "project_full_path",
                arrow::datatypes::DataType::Utf8,
                true,
            )])
            .into(),
            vec![Arc::new(StringArray::from(vec![
                Some("group/my-project"),
                None,
            ]))],
        )
        .unwrap();

        {
            use parquet::arrow::arrow_writer::ArrowWriter;
            let file = File::create(&parquet_path).unwrap();
            let mut writer = ArrowWriter::try_new(file, batch.schema(), None).unwrap();
            writer.write(&batch).unwrap();
            writer.close().unwrap();
        }

        let result = super::extract_project_full_path(tmp_dir.path()).unwrap();
        assert_eq!(result.as_deref(), Some("group/my-project"));
    }
}
