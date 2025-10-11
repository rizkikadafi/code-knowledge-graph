use crate::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use database::kuzu::connection::KuzuConnection;
use kuzu::Value;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{error, info};

#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct WorkspaceListSuccessResponse {
    pub workspaces: Vec<WorkspaceWithProjects>,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct WorkspaceWithProjects {
    pub workspace_info: WorkspaceFolderInfo,
    pub projects: Vec<ProjectInfo>,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct WorkspaceFolderInfo {
    pub workspace_folder_path: String,
    pub data_directory_name: String,
    pub status: String,
    pub last_indexed_at: Option<String>,
    pub project_count: usize,
    pub parent_group_path: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct ProjectInfo {
    pub project_path: String,
    pub workspace_folder_path: String,
    pub project_hash: String,
    pub status: String,
    pub last_indexed_at: Option<String>,
    pub error_message: Option<String>,
    pub database_path: String,
    pub parquet_directory: String,
    // Server-specific fields
    pub project_id: Option<String>,
    pub branch: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct ErrorResponse {
    pub status: String,
}

/// Handler for the workspace list endpoint (server deployment version)
/// Queries the namespace graph to return groups and projects with branches
pub async fn workspace_list_handler(State(state): State<AppState>) -> impl IntoResponse {
    info!("Received workspace list request for server deployment");

    // Get the namespace graph database path
    let namespace_graph_path = state.namespace_graph_path.read().unwrap().clone();

    // Get or create the database
    let database = match state
        .database
        .get_or_create_database(namespace_graph_path.to_str().unwrap(), None)
    {
        Some(db) => db,
        None => {
            error!("Failed to access namespace graph database");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    status: "database_unavailable".to_string(),
                }),
            )
                .into_response();
        }
    };

    // Query groups and projects with branches
    match query_workspaces_and_projects(&database, &namespace_graph_path).await {
        Ok(workspaces) => (
            StatusCode::OK,
            Json(WorkspaceListSuccessResponse { workspaces }),
        )
            .into_response(),
        Err(e) => {
            error!("Failed to query workspaces: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    status: format!("query_failed: {}", e),
                }),
            )
                .into_response()
        }
    }
}

// Helper function to extract i64 from kuzu::Value
fn value_to_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Int64(v) => Some(*v),
        Value::Int32(v) => Some(*v as i64),
        Value::UInt64(v) => Some(*v as i64),
        Value::UInt32(v) => Some(*v as i64),
        Value::Null(_) => None,
        _ => None,
    }
}

// Helper function to extract String from kuzu::Value
fn value_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Null(_) => None,
        _ => None,
    }
}

async fn query_workspaces_and_projects(
    database: &Arc<kuzu::Database>,
    namespace_graph_path: &std::path::Path,
) -> Result<Vec<WorkspaceWithProjects>, Box<dyn std::error::Error>> {
    let conn = KuzuConnection::new(database.as_ref())?;

    // Query to get all groups (excluding user namespaces) with their projects and branches
    // User namespaces typically have full_path matching a username pattern (no slashes for root user namespaces)
    // and don't have projects directly under them in the organizational sense
    // We include groups that either:
    // 1. Have a parent (subgroups), OR
    // 2. Have projects associated with them (organizational root groups)
    let query = r#"
        MATCH (g:gl_group)
        WHERE EXISTS { MATCH (g)<-[:PARENT_GROUP]-() }
           OR EXISTS { MATCH ()-[:PROJECT_TO_GROUP]->(g) }
        OPTIONAL MATCH (parent:gl_group)-[:PARENT_GROUP]->(g)
        OPTIONAL MATCH (p:gl_project)-[:PROJECT_TO_GROUP]->(g)
        OPTIONAL MATCH (b:gl_branch)<-[:HAS_BRANCH]-(p)
        RETURN
            g.group_id AS group_id,
            g.full_path AS group_path,
            g.name AS group_name,
            parent.full_path AS parent_group_path,
            p.id AS project_id,
            p.full_path AS project_path,
            p.name AS project_name,
            b.name AS branch_name,
            b.id AS branch_id
        ORDER BY g.group_id, p.id, b.name
    "#;

    let mut result = conn.query(query)?;
    let mut workspaces_map: std::collections::HashMap<i64, WorkspaceWithProjects> =
        std::collections::HashMap::new();
    let mut projects_map: std::collections::HashMap<(i64, i64), Vec<String>> =
        std::collections::HashMap::new();

    while let Some(row) = result.next() {
        let group_id = value_to_i64(&row[0]).ok_or("Missing group_id")?;
        let group_path = value_to_string(&row[1]).unwrap_or_else(|| "".to_string());
        let group_name = value_to_string(&row[2]).unwrap_or_else(|| "unknown".to_string());
        let parent_group_path = value_to_string(&row[3]);

        let project_id_opt = value_to_i64(&row[4]);
        let project_path = value_to_string(&row[5]).unwrap_or_else(|| "".to_string());
        let _project_name = value_to_string(&row[6]).unwrap_or_else(|| "".to_string());
        let branch_name = value_to_string(&row[7]);

        // Ensure workspace entry exists
        workspaces_map
            .entry(group_id)
            .or_insert_with(|| WorkspaceWithProjects {
                workspace_info: WorkspaceFolderInfo {
                    workspace_folder_path: group_path.clone(),
                    data_directory_name: group_name.clone(),
                    status: "ready".to_string(),
                    last_indexed_at: None,
                    project_count: 0,
                    parent_group_path: parent_group_path.clone(),
                },
                projects: Vec::new(),
            });

        // If there's a project, track its branches
        if let Some(project_id) = project_id_opt {
            if !project_path.is_empty() {
                // Collect branches for this project
                if let Some(branch) = branch_name {
                    projects_map
                        .entry((group_id, project_id))
                        .or_insert_with(Vec::new)
                        .push(branch);
                } else {
                    // Ensure project exists even without branches
                    projects_map
                        .entry((group_id, project_id))
                        .or_insert_with(Vec::new);
                }
            }
        }
    }

    // Now create project entries with their branches
    for ((group_id, project_id), branches) in projects_map {
        // Query project details
        let project_query = format!(
            "MATCH (p:gl_project) WHERE p.id = {} RETURN p.full_path, p.name",
            project_id
        );
        let mut project_result = conn.query(&project_query)?;

        if let Some(project_row) = project_result.next() {
            let project_path = value_to_string(&project_row[0]).ok_or("Missing project path")?;
            let _project_name = value_to_string(&project_row[1]).unwrap_or_else(|| "".to_string());

            // Get the workspace for this group
            if let Some(workspace) = workspaces_map.get_mut(&group_id) {
                let group_path = workspace.workspace_info.workspace_folder_path.clone();

                if branches.is_empty() {
                    // Project with no branches - create one entry with no branch
                    workspace.projects.push(ProjectInfo {
                        project_path: project_path.clone(),
                        workspace_folder_path: group_path.clone(),
                        project_hash: format!("{}_{}", group_id, project_id),
                        status: "ready".to_string(),
                        last_indexed_at: None,
                        error_message: None,
                        database_path: namespace_graph_path.to_string_lossy().to_string(),
                        parquet_directory: "".to_string(),
                        project_id: Some(project_id.to_string()),
                        branch: None,
                    });
                } else {
                    // Create one entry per branch
                    for branch in branches {
                        workspace.projects.push(ProjectInfo {
                            project_path: project_path.clone(),
                            workspace_folder_path: group_path.clone(),
                            project_hash: format!("{}_{}_{}", group_id, project_id, branch),
                            status: "ready".to_string(),
                            last_indexed_at: None,
                            error_message: None,
                            database_path: namespace_graph_path.to_string_lossy().to_string(),
                            parquet_directory: "".to_string(),
                            project_id: Some(project_id.to_string()),
                            branch: Some(branch),
                        });
                    }
                }
            }
        }
    }

    // Update project counts and collect into vector
    let mut workspaces: Vec<WorkspaceWithProjects> = workspaces_map
        .into_iter()
        .map(|(_, mut ws)| {
            ws.workspace_info.project_count = ws.projects.len();
            ws
        })
        .collect();

    // Sort by workspace path
    workspaces.sort_by(|a, b| {
        a.workspace_info
            .workspace_folder_path
            .cmp(&b.workspace_info.workspace_folder_path)
    });

    Ok(workspaces)
}
