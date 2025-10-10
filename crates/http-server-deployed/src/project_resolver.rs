use crate::types::GitalyConnectionInfo;
use anyhow::{anyhow, Result};
use std::path::PathBuf;

/// Complete project location info including database path and file access method
#[derive(Debug, Clone)]
pub struct ProjectLocator {
    pub project_id: u64,
    pub branch: String,
    pub database_path: PathBuf,
    /// If Some, use Gitaly for file access (server mode)
    pub gitaly: Option<GitalyConnectionInfo>,
    /// If Some, use local filesystem (desktop mode)
    pub local_root: Option<PathBuf>,
}

impl ProjectLocator {
    pub fn local(
        project_id: u64,
        branch: String,
        database_path: PathBuf,
        local_root: PathBuf,
    ) -> Self {
        Self {
            project_id,
            branch,
            database_path,
            gitaly: None,
            local_root: Some(local_root),
        }
    }

    pub fn remote(
        project_id: u64,
        branch: String,
        database_path: PathBuf,
        gitaly: GitalyConnectionInfo,
    ) -> Self {
        Self {
            project_id,
            branch,
            database_path,
            gitaly: Some(gitaly),
            local_root: None,
        }
    }

    pub fn is_local(&self) -> bool {
        self.local_root.is_some()
    }

    pub fn is_remote(&self) -> bool {
        self.gitaly.is_some()
    }
}

/// Parameters for resolving a project location
#[derive(Debug, Clone)]
pub struct ProjectResolverParams {
    /// GitLab project ID (numeric or "namespace/project" path)
    pub project_id: Option<String>,
    /// Branch name (required in server mode)
    pub branch: Option<String>,
    /// Local project path (deprecated, for backward compatibility)
    pub project_absolute_path: Option<PathBuf>,
    /// Local workspace path (for desktop mode)
    pub workspace_path: Option<PathBuf>,
}

impl ProjectResolverParams {
    pub fn from_local(workspace_path: PathBuf, project_absolute_path: PathBuf) -> Self {
        Self {
            project_id: None,
            branch: None,
            project_absolute_path: Some(project_absolute_path),
            workspace_path: Some(workspace_path),
        }
    }

    pub fn from_remote(project_id: String, branch: String) -> Self {
        Self {
            project_id: Some(project_id),
            branch: Some(branch),
            project_absolute_path: None,
            workspace_path: None,
        }
    }

    pub fn is_server_mode(&self) -> bool {
        self.project_id.is_some() && self.branch.is_some()
    }

    pub fn is_local_mode(&self) -> bool {
        self.project_absolute_path.is_some() || self.workspace_path.is_some()
    }

    pub fn validate(&self) -> Result<()> {
        if !self.is_server_mode() && !self.is_local_mode() {
            return Err(anyhow!(
                "Must provide either (project_id + branch) or (project_absolute_path)"
            ));
        }
        Ok(())
    }
}
