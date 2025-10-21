/// Local project resolver that wraps WorkspaceManager for desktop mode
///
/// This provides a ProjectResolver implementation for local/desktop mode
/// where projects are managed by WorkspaceManager and files are read from
/// the local filesystem.

use crate::file_provider::{create_file_provider, RepositoryFileProvider};
use crate::project_resolution_trait::{ProjectResolver, ResolvedProject};
use crate::project_resolver::{ProjectLocator, ProjectResolverParams};
use anyhow::{anyhow, Result};
use std::sync::Arc;
use workspace_manager::WorkspaceManager;

pub struct LocalProjectResolver {
    workspace_manager: Arc<WorkspaceManager>,
}

impl LocalProjectResolver {
    pub fn new(workspace_manager: Arc<WorkspaceManager>) -> Self {
        Self { workspace_manager }
    }
}

#[async_trait::async_trait]
impl ProjectResolver for LocalProjectResolver {
    async fn resolve_project(&self, params: &ProjectResolverParams) -> Result<ResolvedProject> {
        // For local mode, we need either:
        // 1. project_id as a path to the project
        // 2. A combination that workspace_manager can resolve

        let project_info = if let Some(project_id) = &params.project_id {
            // Try to find project by path (project_id is used as path in local mode)
            self.workspace_manager
                .get_project_for_path(project_id)
                .ok_or_else(|| anyhow!("Project not found: {}", project_id))?
        } else {
            return Err(anyhow!("project_id is required"));
        };

        let branch = params
            .branch
            .as_ref()
            .map(|s| s.as_str())
            .unwrap_or("main");

        // Extract project ID from path (use a hash or the path itself)
        let project_id_u64 = project_info
            .project_path
            .as_bytes()
            .iter()
            .fold(0u64, |acc, &b| acc.wrapping_mul(31).wrapping_add(b as u64));

        let locator = ProjectLocator::local(
            project_id_u64,
            branch.to_string(),
            project_info.database_path.clone(),
            project_info.project_path.clone().into(),
        );

        // Create file provider for this project
        let file_provider = create_file_provider(&locator)
            .await
            .map_err(|e| anyhow!("Failed to create file provider: {}", e))?;

        Ok(ResolvedProject {
            project_id: project_id_u64,
            branch: branch.to_string(),
            database_path: project_info.database_path.clone(),
            locator,
            file_provider: Arc::from(file_provider),
        })
    }

    async fn create_file_provider(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<Box<dyn RepositoryFileProvider>> {
        let resolved = self.resolve_project(params).await?;
        create_file_provider(&resolved.locator).await
    }
}
