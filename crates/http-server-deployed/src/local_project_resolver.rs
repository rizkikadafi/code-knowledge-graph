use crate::file_provider::{create_file_provider, RepositoryFileProvider};
use crate::project_resolution_trait::{ProjectResolver, ResolvedProject};
use crate::project_resolver::{ProjectLocator, ProjectResolverParams};
use anyhow::{anyhow, Result};
use std::sync::Arc;
use workspace_manager::WorkspaceManager;

/// Project resolver for local/desktop mode using WorkspaceManager
pub struct LocalProjectResolver {
    pub workspace_manager: Arc<WorkspaceManager>,
}

impl LocalProjectResolver {
    pub fn new(workspace_manager: Arc<WorkspaceManager>) -> Self {
        Self { workspace_manager }
    }
}

#[async_trait::async_trait]
impl ProjectResolver for LocalProjectResolver {
    async fn resolve_project(&self, params: &ProjectResolverParams) -> Result<ResolvedProject> {
        let project_path = params
            .project_absolute_path
            .as_ref()
            .ok_or_else(|| anyhow!("project_absolute_path required in local mode"))?;

        let project_info = self
            .workspace_manager
            .get_project_for_path(
                project_path
                    .to_str()
                    .ok_or_else(|| anyhow!("Invalid project path"))?,
            )
            .ok_or_else(|| anyhow!("Project not found"))?;

        let branch = params
            .branch
            .clone()
            .unwrap_or_else(|| "main".to_string());

        let locator = ProjectLocator::local(
            0, // project_id not relevant in local mode
            branch.clone(),
            project_info.database_path.clone(),
            project_path.clone(),
        );

        Ok(ResolvedProject {
            project_id: 0,
            branch,
            database_path: project_info.database_path,
            locator,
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
