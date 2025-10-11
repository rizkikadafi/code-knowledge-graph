use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rmcp::model::{ErrorCode, JsonObject};
use workspace_manager::WorkspaceManager;

use crate::tools::project_resolution_helper::ProjectResolutionHelper;

// File management utils

pub fn resolve_paths(
    workspace_manager: &WorkspaceManager,
    input_file_path: &str,
) -> Result<(PathBuf, workspace_manager::ProjectInfo, String), rmcp::ErrorData> {
    // Try as absolute first
    let abs_path = if Path::new(input_file_path).is_absolute() {
        PathBuf::from(input_file_path)
    } else {
        // Try to find a project containing this relative path
        let mut found: Option<PathBuf> = None;
        for project in workspace_manager.list_all_projects() {
            let candidate = Path::new(&project.project_path).join(input_file_path);
            if candidate.exists() {
                found = Some(candidate);
                break;
            }
        }
        found.ok_or_else(|| {
            rmcp::ErrorData::new(
                ErrorCode::INVALID_REQUEST,
                format!("File not found in any registered project: {input_file_path}"),
                None,
            )
        })?
    };

    let abs_path_str = abs_path
        .canonicalize()
        .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;
    let abs_path_str = abs_path_str.to_string_lossy().to_string();

    let project_info = workspace_manager
        .get_project_for_file(&abs_path_str)
        .ok_or_else(|| {
            rmcp::ErrorData::new(
                ErrorCode::INVALID_REQUEST,
                "File not found in workspace manager".to_string(),
                None,
            )
        })?;

    let relative = Path::new(&abs_path_str)
        .strip_prefix(&project_info.project_path)
        .map_err(|_| {
            rmcp::ErrorData::new(
                ErrorCode::INVALID_REQUEST,
                "Failed to compute relative file path".to_string(),
                None,
            )
        })?
        .to_string_lossy()
        .to_string();

    Ok((PathBuf::from(abs_path_str), project_info, relative))
}

/// Enhanced version of resolve_paths that supports server mode via ProjectResolutionHelper
///
/// This function handles both local mode (using file path resolution) and server mode
/// (using project_id + branch parameters from JSON).
pub async fn resolve_paths_with_helper(
    workspace_manager: &Arc<WorkspaceManager>,
    input_file_path: &str,
    json_params: &JsonObject,
) -> Result<(PathBuf, PathBuf, String, PathBuf), rmcp::ErrorData> {
    let resolution_helper = ProjectResolutionHelper::new_local(Arc::clone(workspace_manager));

    // Check if we're in server mode (project_id + branch provided)
    let has_project_id = json_params
        .get("project_id")
        .and_then(|v| v.as_str())
        .is_some();
    let has_branch = json_params.get("branch").and_then(|v| v.as_str()).is_some();

    if has_project_id && has_branch {
        // Server mode: use ProjectResolutionHelper
        let resolver_params = resolution_helper
            .extract_params(json_params)
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let database_path = resolution_helper
            .get_database_path(&resolver_params)
            .await
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        // In server mode, derive project path from database path
        // Database path is typically: /data_dir/projects/{project_id}/{branch}/graph.db
        let project_path = database_path
            .parent()
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INTERNAL_ERROR,
                    "Invalid database path structure".to_string(),
                    None,
                )
            })?
            .to_path_buf();

        // input_file_path is relative to project in server mode
        let abs_file_path = project_path.join(input_file_path);
        let relative_file_path = input_file_path.to_string();

        Ok((
            abs_file_path,
            database_path,
            relative_file_path,
            project_path,
        ))
    } else {
        // Local mode: use traditional resolve_paths
        let (abs_path, project_info, relative) = resolve_paths(workspace_manager, input_file_path)?;
        Ok((
            abs_path,
            project_info.database_path.clone(),
            relative,
            project_info.project_path.into(),
        ))
    }
}

// Database management utils

pub fn get_database_path(
    workspace_manager: &Arc<WorkspaceManager>,
    project_absolute_path: &str,
) -> Result<PathBuf, rmcp::ErrorData> {
    let database_path = workspace_manager
        .get_project_for_path(project_absolute_path)
        .map(|p| p.database_path);

    if database_path.is_none() {
        return Err(rmcp::ErrorData::new(
            ErrorCode::INVALID_REQUEST,
            "Project not found in workspace manager".to_string(),
            None,
        ));
    }

    Ok(database_path.unwrap())
}
