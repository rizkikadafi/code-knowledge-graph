/// Test utilities for MCP tools
///
/// Provides mock implementations of ProjectResolver and RepositoryFileProvider
/// for testing without requiring real filesystem or GitLab access.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use server_common::file_provider::{DirectoryEntry, RepositoryFileProvider};
use server_common::project_resolution_trait::{ProjectResolver, ResolvedProject};
use server_common::project_resolver::{ProjectLocator, ProjectResolverParams};

/// Mock file provider that returns predefined file contents from an in-memory HashMap
pub struct MockFileProvider {
    files: Arc<Mutex<HashMap<String, String>>>,
}

impl MockFileProvider {
    pub fn new() -> Self {
        Self {
            files: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Add a file to the mock provider
    pub fn add_file(&self, path: impl Into<String>, content: impl Into<String>) {
        let mut files = self.files.lock().unwrap();
        files.insert(path.into(), content.into());
    }

    /// Add multiple files at once
    pub fn add_files<I, S1, S2>(&self, files: I)
    where
        I: IntoIterator<Item = (S1, S2)>,
        S1: Into<String>,
        S2: Into<String>,
    {
        let mut file_map = self.files.lock().unwrap();
        for (path, content) in files {
            file_map.insert(path.into(), content.into());
        }
    }
}

#[async_trait]
impl RepositoryFileProvider for MockFileProvider {
    async fn read_file(&self, rel_path: &str) -> Result<String> {
        let files = self.files.lock().unwrap();
        files
            .get(rel_path)
            .cloned()
            .ok_or_else(|| anyhow!("File not found: {}", rel_path))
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
        use std::collections::HashSet;

        let files = self.files.lock().unwrap();
        let mut entries = HashSet::new();

        // Normalize the directory path
        let dir_path = if rel_path.is_empty() || rel_path == "." {
            ""
        } else {
            rel_path.trim_end_matches('/')
        };

        for file_path in files.keys() {
            // Check if file is in this directory
            let file_path = file_path.trim_start_matches('/');

            if dir_path.is_empty() {
                // Root directory - get first component
                if let Some(first_component) = file_path.split('/').next() {
                    if first_component != file_path {
                        // This is a directory
                        entries.insert((first_component.to_string(), true));
                    } else {
                        // This is a file in root
                        entries.insert((file_path.to_string(), false));
                    }
                }
            } else {
                // Subdirectory
                if let Some(rest) = file_path.strip_prefix(&format!("{}/", dir_path)) {
                    if let Some(first_component) = rest.split('/').next() {
                        let is_dir = first_component != rest;
                        entries.insert((first_component.to_string(), is_dir));
                    }
                }
            }
        }

        let mut result: Vec<DirectoryEntry> = entries
            .into_iter()
            .map(|(name, is_dir)| {
                let path = if dir_path.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", dir_path, name)
                };
                DirectoryEntry {
                    name,
                    path,
                    is_dir,
                }
            })
            .collect();

        result.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(result)
    }

    async fn exists(&self, rel_path: &str) -> Result<bool> {
        let files = self.files.lock().unwrap();
        Ok(files.contains_key(rel_path))
    }
}

/// Mock ProjectResolver that returns predefined project information
pub struct MockProjectResolver {
    projects: Arc<Mutex<HashMap<(String, String), ResolvedProject>>>,
    file_provider: Arc<MockFileProvider>,
}

impl MockProjectResolver {
    pub fn new() -> Self {
        Self {
            projects: Arc::new(Mutex::new(HashMap::new())),
            file_provider: Arc::new(MockFileProvider::new()),
        }
    }

    /// Register a project with the mock resolver
    pub fn add_project(
        &self,
        project_id: impl Into<String>,
        branch: impl Into<String>,
        database_path: PathBuf,
        local_root: Option<PathBuf>,
    ) {
        let project_id = project_id.into();
        let branch = branch.into();
        let project_id_u64 = project_id.parse::<u64>().unwrap_or(1);

        let locator = if let Some(root) = local_root {
            ProjectLocator::local(project_id_u64, branch.clone(), database_path.clone(), root)
        } else {
            // For server mode, we don't have local_root
            ProjectLocator {
                project_id: project_id_u64,
                branch: branch.clone(),
                database_path: database_path.clone(),
                gitaly: None,
                local_root: None,
            }
        };

        let resolved = ResolvedProject {
            project_id: project_id_u64,
            branch: branch.clone(),
            database_path,
            locator,
            file_provider: Arc::clone(&self.file_provider) as Arc<dyn RepositoryFileProvider>,
        };

        let mut projects = self.projects.lock().unwrap();
        projects.insert((project_id, branch), resolved);
    }

    /// Get the file provider for adding test files
    pub fn file_provider(&self) -> &MockFileProvider {
        &self.file_provider
    }
}

#[async_trait]
impl ProjectResolver for MockProjectResolver {
    async fn resolve_project(&self, params: &ProjectResolverParams) -> Result<ResolvedProject> {
        let project_id = params
            .project_id
            .as_ref()
            .ok_or_else(|| anyhow!("project_id is required"))?;
        let branch = params
            .branch
            .as_ref()
            .map(|s| s.as_str())
            .unwrap_or("main");

        let projects = self.projects.lock().unwrap();
        projects
            .get(&(project_id.clone(), branch.to_string()))
            .cloned()
            .ok_or_else(|| anyhow!("Project not found: {} @ {}", project_id, branch))
    }

    async fn create_file_provider(
        &self,
        _params: &ProjectResolverParams,
    ) -> Result<Box<dyn RepositoryFileProvider>> {
        Ok(Box::new(MockFileProvider {
            files: Arc::clone(&self.file_provider.files),
        }))
    }
}
