use crate::gitlab_client::GitLabClient;
use crate::project_resolver::{ProjectLocator, ProjectResolverParams};
use crate::{AppState, DATABASE_PATH};
use std::path::{Path, PathBuf};

pub async fn resolve_project_database_path(
    state: &AppState,
    project_id: Option<u64>,
    project_path: Option<&str>,
    branch: Option<&str>,
) -> Result<(u64, PathBuf), String> {
    let project_id = resolve_project_id(project_id, project_path)?;

    if let Some(kv) = &state.code_index_kv {
        let branch = branch
            .ok_or_else(|| "branch is required when querying indexed projects".to_string())?;

        match kv
            .get_state(project_id as i64, branch)
            .await
            .map_err(|e| format!("Failed to fetch index state: {e}"))?
        {
            Some(state_entry) => {
                let db_path = state_entry
                    .database_path
                    .ok_or_else(|| {
                        format!(
                            "Index state missing database_path for project {project_id} branch {branch}"
                        )
                    })?;
                let path = PathBuf::from(&db_path);
                if !Path::new(&path).exists() {
                    Err(format!(
                        "Indexed database not found at {db_path} for project {project_id} branch {branch}"
                    ))
                } else {
                    Ok((project_id, path))
                }
            }
            None => Err(format!(
                "No indexed data available for project {project_id} branch {branch}"
            )),
        }
    } else {
        // Fallback to filesystem layout (local/dev mode)
        let path = if let Some(branch) = branch {
            state
                .data_root
                .branch_repo_base(project_id, branch)
                .join(DATABASE_PATH)
        } else {
            state
                .data_root
                .nested_repo_base(project_id)
                .join(DATABASE_PATH)
        };

        if path.exists() {
            Ok((project_id, path))
        } else {
            Err(format!(
                "Database not found at {}. Provide a branch or ensure the index exists.",
                path.display()
            ))
        }
    }
}

pub fn resolve_project_id(
    project_id: Option<u64>,
    project_path: Option<&str>,
) -> Result<u64, String> {
    if let Some(id) = project_id {
        Ok(id)
    } else if let Some(path) = project_path {
        Err(format!(
            "project_path '{path}' cannot be resolved automatically; please supply project_id"
        ))
    } else {
        Err("project_id is required".to_string())
    }
}

/// Resolve complete project location including file access method
///
/// In server mode (project_id + branch provided), returns a remote ProjectLocator with Gitaly info.
/// In local mode (project_absolute_path provided), returns a local ProjectLocator with filesystem access.
pub async fn resolve_project_locator(
    state: &AppState,
    gitlab_client: Option<&GitLabClient>,
    params: &ProjectResolverParams,
) -> Result<ProjectLocator, String> {
    params.validate().map_err(|e| e.to_string())?;

    if params.is_server_mode() {
        // Server mode: use project_id + branch
        let project_id_str = params.project_id.as_ref().unwrap();
        let branch = params.branch.as_ref().unwrap();

        // Parse project ID (could be numeric or "namespace/project")
        let project_id: u64 = project_id_str
            .parse()
            .map_err(|_| format!("Invalid project_id format: {}", project_id_str))?;

        // Get database path
        let (resolved_id, database_path) =
            resolve_project_database_path(state, Some(project_id), None, Some(branch)).await?;

        // Get Gitaly connection info
        let gitlab_client =
            gitlab_client.ok_or_else(|| "GitLab client required for server mode".to_string())?;

        let gitaly_info = gitlab_client
            .get_gitaly_connection_info(resolved_id as i64)
            .await
            .map_err(|e| format!("Failed to get Gitaly connection info: {e}"))?;

        Ok(ProjectLocator::remote(
            resolved_id,
            branch.clone(),
            database_path,
            gitaly_info,
        ))
    } else {
        // Local mode: use workspace/project paths
        let project_path = params
            .project_absolute_path
            .as_ref()
            .ok_or_else(|| "project_absolute_path required in local mode".to_string())?;

        // For now, assume simple local database path
        // In production, you'd integrate with WorkspaceManager here
        let database_path = project_path.join(DATABASE_PATH);

        // Extract project ID from path or use default
        // This is a simplified version; real implementation would query WorkspaceManager
        let project_id = 0; // Placeholder
        let branch = params.branch.clone().unwrap_or_else(|| "main".to_string());

        Ok(ProjectLocator::local(
            project_id,
            branch,
            database_path,
            project_path.clone(),
        ))
    }
}
