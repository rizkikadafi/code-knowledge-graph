use crate::contract::{EmptyRequest, EndpointConfigTypes};
use crate::define_endpoint;
use crate::WORKSPACE_MANAGER;
use axum::response::Json;
use chrono::{DateTime, Utc};
use serde::Serialize;
use ts_rs::TS;
use workspace_manager::manifest::Status;

#[derive(Serialize, TS, Default, Clone)]
#[ts(export, export_to = "api.ts")]
pub struct ProjectInfoForApi {
    pub project_path: String,
    pub project_hash: String,
    pub status: Status,
    #[ts(type = "string | null")]
    pub last_indexed_at: Option<DateTime<Utc>>,
    pub error_message: Option<String>,
    pub database_path: String,
    pub parquet_directory: String,
}

#[derive(Serialize, TS, Default, Clone)]
#[ts(export, export_to = "api.ts")]
pub struct WorkspaceInfoForApi {
    pub workspace_folder_path: String,
    pub data_directory_name: String,
    pub status: Status,
    #[ts(type = "string | null")]
    pub last_indexed_at: Option<DateTime<Utc>>,
    pub project_count: usize,
    pub projects: Vec<ProjectInfoForApi>,
}

#[derive(Serialize, TS, Default)]
#[ts(export, export_to = "api.ts")]
pub struct WorkspaceListResponses {
    #[serde(rename = "200")]
    pub ok: Vec<WorkspaceInfoForApi>,
}

pub struct WorkspaceListEndpointConfig;

impl EndpointConfigTypes for WorkspaceListEndpointConfig {
    type PathRequest = EmptyRequest;
    type BodyRequest = EmptyRequest;
    type QueryRequest = EmptyRequest;
    type Response = WorkspaceListResponses;
}

define_endpoint! {
    WorkspaceListEndpoint,
    WorkspaceListEndpointDef,
    Get,
    "/workspace/list",
    ts_path_type = "\"/workspace/list\"",
    config = WorkspaceListEndpointConfig,
    export_to = "api.ts"
}

/// Handler for listing workspaces
/// Returns a list of all registered workspaces and their projects
pub async fn list_handler() -> Json<Vec<WorkspaceInfoForApi>> {
    let workspace_folders = WORKSPACE_MANAGER.list_workspace_folders();
    let mut response = Vec::with_capacity(workspace_folders.len());

    for ws_folder in workspace_folders {
        let projects = WORKSPACE_MANAGER.list_projects_in_workspace(&ws_folder.workspace_folder_path);
        let projects_for_api = projects
            .into_iter()
            .map(|p| ProjectInfoForApi {
                project_path: p.project_path,
                project_hash: p.project_hash,
                status: p.status,
                last_indexed_at: p.last_indexed_at,
                error_message: p.error_message,
                database_path: p.database_path.to_string_lossy().into_owned(),
                parquet_directory: p.parquet_directory.to_string_lossy().into_owned(),
            })
            .collect();

        response.push(WorkspaceInfoForApi {
            workspace_folder_path: ws_folder.workspace_folder_path,
            data_directory_name: ws_folder.data_directory_name,
            status: ws_folder.status,
            last_indexed_at: ws_folder.last_indexed_at,
            project_count: ws_folder.project_count,
            projects: projects_for_api,
        });
    }

    Json(response)
} 