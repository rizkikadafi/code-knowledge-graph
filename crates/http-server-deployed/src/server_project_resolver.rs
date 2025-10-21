use crate::file_provider::{create_file_provider, RepositoryFileProvider};
use crate::gitlab_client::GitLabClient;
use crate::project_resolution_trait::{ProjectResolver, ResolvedProject};
use crate::project_resolver::ProjectResolverParams;
use crate::querying::path::resolve_project_locator;
use crate::AppState;
use anyhow::{anyhow, Result};
use std::sync::Arc;

/// Project resolver for server mode using AppState and GitLab client
pub struct ServerProjectResolver {
    pub app_state: Arc<AppState>,
    pub gitlab_client: Option<Arc<GitLabClient>>,
}

impl ServerProjectResolver {
    pub fn new(app_state: Arc<AppState>, gitlab_client: Option<Arc<GitLabClient>>) -> Self {
        Self {
            app_state,
            gitlab_client,
        }
    }
}

#[async_trait::async_trait]
impl ProjectResolver for ServerProjectResolver {
    async fn resolve_project(&self, params: &ProjectResolverParams) -> Result<ResolvedProject> {
        let locator = resolve_project_locator(
            &self.app_state,
            self.gitlab_client.as_ref().map(|c| c.as_ref()),
            params,
        )
        .await
        .map_err(|e| anyhow!(e))?;

        // Create file provider for this project
        let file_provider = create_file_provider(&locator)
            .await
            .map_err(|e| anyhow!("Failed to create file provider: {}", e))?;

        Ok(ResolvedProject {
            project_id: locator.project_id,
            branch: locator.branch.clone(),
            database_path: locator.database_path.clone(),
            locator: locator.clone(),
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
