use anyhow::Result;
use http_server_deployed::file_provider::RepositoryFileProvider;
use http_server_deployed::local_project_resolver::LocalProjectResolver;
use http_server_deployed::project_resolution_trait::ProjectResolver;
use http_server_deployed::project_resolver::ProjectResolverParams;
use rmcp::model::JsonObject;
use std::path::PathBuf;
use std::sync::Arc;
use workspace_manager::WorkspaceManager;

/// Helper for MCP tools to resolve project parameters and access files
///
/// This provides a unified interface for tools to work in both local and server modes
pub struct ProjectResolutionHelper {
    resolver: Arc<dyn ProjectResolver>,
}

impl ProjectResolutionHelper {
    /// Create a helper for local mode using WorkspaceManager
    pub fn new_local(workspace_manager: Arc<WorkspaceManager>) -> Self {
        Self {
            resolver: Arc::new(LocalProjectResolver::new(workspace_manager)),
        }
    }

    /// Extract project resolution parameters from JSON input
    pub fn extract_params(&self, json_params: &JsonObject) -> Result<ProjectResolverParams> {
        let project_id = json_params
            .get("project_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let branch = json_params
            .get("branch")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let project_absolute_path = json_params
            .get("project_absolute_path")
            .and_then(|v| v.as_str())
            .map(PathBuf::from);

        let workspace_path = json_params
            .get("workspace_path")
            .and_then(|v| v.as_str())
            .map(PathBuf::from);

        Ok(ProjectResolverParams {
            project_id,
            branch,
            project_absolute_path,
            workspace_path,
        })
    }

    /// Get database path for a project
    pub async fn get_database_path(&self, params: &ProjectResolverParams) -> Result<PathBuf> {
        self.resolver.get_database_path(params).await
    }

    /// Create a file provider for accessing repository files
    pub async fn create_file_provider(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<Box<dyn RepositoryFileProvider>> {
        self.resolver.create_file_provider(params).await
    }

    /// Convenience method: extract params from JSON and get database path
    pub async fn get_database_path_from_json(&self, json_params: &JsonObject) -> Result<PathBuf> {
        let params = self.extract_params(json_params)?;
        self.get_database_path(&params).await
    }

    /// Convenience method: extract params from JSON and create file provider
    pub async fn create_file_provider_from_json(
        &self,
        json_params: &JsonObject,
    ) -> Result<Box<dyn RepositoryFileProvider>> {
        let params = self.extract_params(json_params)?;
        self.create_file_provider(&params).await
    }
}
