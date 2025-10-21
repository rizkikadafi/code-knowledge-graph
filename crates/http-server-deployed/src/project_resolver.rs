use crate::GitalyConnectionInfo;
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
}

