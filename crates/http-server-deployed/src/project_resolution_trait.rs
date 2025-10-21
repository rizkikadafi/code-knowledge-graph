use crate::file_provider::RepositoryFileProvider;
use crate::project_resolver::{ProjectLocator, ProjectResolverParams};
use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;

/// Unified project information returned by resolvers
#[derive(Clone)]
pub struct ResolvedProject {
    pub project_id: u64,
    pub branch: String,
    pub database_path: PathBuf,
    pub locator: ProjectLocator,
    /// File provider for reading repository files (local or remote)
    pub file_provider: Arc<dyn RepositoryFileProvider>,
}

/// Unified interface for resolving project information in both local and server modes
#[async_trait::async_trait]
pub trait ProjectResolver: Send + Sync {
    /// Resolve project location and metadata from input parameters
    async fn resolve_project(&self, params: &ProjectResolverParams) -> Result<ResolvedProject>;

    /// Get database path for a project
    async fn get_database_path(&self, params: &ProjectResolverParams) -> Result<PathBuf> {
        let resolved = self.resolve_project(params).await?;
        Ok(resolved.database_path)
    }

    /// Create a file provider for accessing repository files
    async fn create_file_provider(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<Box<dyn RepositoryFileProvider>>;
}
