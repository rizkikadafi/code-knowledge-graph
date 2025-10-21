use crate::project_resolver::ProjectLocator;
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use gitaly::{GitalyClient, GitalyConfig};
use std::path::PathBuf;
use tokio::fs;

/// Abstraction for reading repository files - works with both local filesystem and Gitaly
#[async_trait]
pub trait RepositoryFileProvider: Send + Sync {
    /// Read a file from the repository
    async fn read_file(&self, rel_path: &str) -> Result<String>;

    /// Read specific lines from a file
    async fn read_file_lines(
        &self,
        rel_path: &str,
        start_line: Option<u32>,
        end_line: Option<u32>,
    ) -> Result<String>;

    /// List entries in a directory
    async fn list_directory(&self, rel_path: &str) -> Result<Vec<DirectoryEntry>>;

    /// Check if a path exists
    async fn exists(&self, rel_path: &str) -> Result<bool>;
}

#[derive(Debug, Clone)]
pub struct DirectoryEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

/// Local filesystem provider (for desktop/local mode)
pub struct LocalFileProvider {
    root: PathBuf,
}

impl LocalFileProvider {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn resolve_path(&self, rel_path: &str) -> PathBuf {
        self.root.join(rel_path)
    }
}

#[async_trait]
impl RepositoryFileProvider for LocalFileProvider {
    async fn read_file(&self, rel_path: &str) -> Result<String> {
        let path = self.resolve_path(rel_path);
        fs::read_to_string(&path)
            .await
            .map_err(|e| anyhow!("Failed to read file {}: {}", path.display(), e))
    }

    async fn read_file_lines(
        &self,
        rel_path: &str,
        start_line: Option<u32>,
        end_line: Option<u32>,
    ) -> Result<String> {
        let content = self.read_file(rel_path).await?;

        if start_line.is_none() && end_line.is_none() {
            return Ok(content);
        }

        let lines: Vec<&str> = content.lines().collect();
        let start = start_line.unwrap_or(1).saturating_sub(1) as usize;
        let end = end_line.unwrap_or(lines.len() as u32) as usize;

        Ok(lines
            .iter()
            .skip(start)
            .take(end.saturating_sub(start))
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join("\n"))
    }

    async fn list_directory(&self, rel_path: &str) -> Result<Vec<DirectoryEntry>> {
        let path = self.resolve_path(rel_path);
        let mut entries = Vec::new();
        let mut read_dir = fs::read_dir(&path)
            .await
            .map_err(|e| anyhow!("Failed to read directory {}: {}", path.display(), e))?;

        while let Some(entry) = read_dir
            .next_entry()
            .await
            .map_err(|e| anyhow!("Failed to read directory entry: {}", e))?
        {
            let metadata = entry.metadata().await?;
            let name = entry.file_name().to_string_lossy().to_string();
            let entry_path = if rel_path.is_empty() {
                name.clone()
            } else {
                format!("{}/{}", rel_path, name)
            };

            entries.push(DirectoryEntry {
                name,
                path: entry_path,
                is_dir: metadata.is_dir(),
            });
        }

        Ok(entries)
    }

    async fn exists(&self, rel_path: &str) -> Result<bool> {
        let path = self.resolve_path(rel_path);
        Ok(path.exists())
    }
}

/// Gitaly-backed provider (for server mode)
pub struct GitalyFileProvider {
    client: GitalyClient,
    config: GitalyConfig,
    revision: String,
}

impl GitalyFileProvider {
    pub async fn new(config: GitalyConfig, revision: String) -> Result<Self> {
        let client = GitalyClient::connect(&config).await?;
        Ok(Self {
            client,
            config,
            revision,
        })
    }
}

#[async_trait]
impl RepositoryFileProvider for GitalyFileProvider {
    async fn read_file(&self, rel_path: &str) -> Result<String> {
        let bytes = self
            .client
            .get_file_at_revision(&self.config, &self.revision, rel_path, None)
            .await
            .map_err(|e| anyhow!("Failed to read file {} from Gitaly: {}", rel_path, e))?;

        Ok(String::from_utf8_lossy(&bytes).to_string())
    }

    async fn read_file_lines(
        &self,
        rel_path: &str,
        start_line: Option<u32>,
        end_line: Option<u32>,
    ) -> Result<String> {
        let content = self.read_file(rel_path).await?;

        if start_line.is_none() && end_line.is_none() {
            return Ok(content);
        }

        let lines: Vec<&str> = content.lines().collect();
        let start = start_line.unwrap_or(1).saturating_sub(1) as usize;
        let end = end_line.unwrap_or(lines.len() as u32) as usize;

        Ok(lines
            .iter()
            .skip(start)
            .take(end.saturating_sub(start))
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join("\n"))
    }

    async fn list_directory(&self, rel_path: &str) -> Result<Vec<DirectoryEntry>> {
        let entries = self
            .client
            .list_directory_entries(&self.config, &self.revision, rel_path)
            .await
            .map_err(|e| anyhow!("Failed to list directory {} from Gitaly: {}", rel_path, e))?;

        Ok(entries
            .into_iter()
            .map(|entry| {
                let full_path_from_gitaly = String::from_utf8_lossy(&entry.path).to_string();

                // Extract just the filename from the Gitaly path
                // Gitaly returns the full path, so we need to get the last component
                let name = std::path::Path::new(&full_path_from_gitaly)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or(full_path_from_gitaly.clone());

                // Construct the full relative path from repository root
                let entry_path = if rel_path.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", rel_path, name)
                };

                DirectoryEntry {
                    name,
                    path: entry_path,
                    is_dir: entry.r#type() == gitaly::proto::tree_entry::EntryType::Tree,
                }
            })
            .collect())
    }

    async fn exists(&self, rel_path: &str) -> Result<bool> {
        // Try to read the file; if it succeeds, it exists
        match self.read_file(rel_path).await {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    }
}

/// Factory for creating file providers from project locators
pub async fn create_file_provider(
    locator: &ProjectLocator,
) -> Result<Box<dyn RepositoryFileProvider>> {
    if let Some(local_root) = &locator.local_root {
        Ok(Box::new(LocalFileProvider::new(local_root.clone())))
    } else if let Some(gitaly_info) = &locator.gitaly {
        let config = GitalyConfig {
            address: gitaly_info.address.clone(),
            storage_name: gitaly_info.storage.clone(),
            relative_path: gitaly_info.path.clone(),
            token: gitaly_info.token.clone(),
        };
        let provider = GitalyFileProvider::new(config, locator.branch.clone()).await?;
        Ok(Box::new(provider))
    } else {
        Err(anyhow!(
            "ProjectLocator must have either local_root or gitaly configured"
        ))
    }
}
