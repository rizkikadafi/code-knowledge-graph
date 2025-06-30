use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};
use ts_rs::TS;

#[derive(Serialize, TS)]
#[ts(export, export_to = "api.ts")]
pub struct ServerInfoResponse {
    pub port: u16,
}

#[derive(Serialize)]
pub struct StatusResponse {
    pub status: String,
}

#[derive(Serialize, TS)]
#[ts(export, export_to = "api.ts")]
pub struct IndexingProgressResponse {
    pub message: String,
}

#[derive(Deserialize, TS)]
#[ts(export, export_to = "api.ts")]
pub struct IndexRequest {
    pub workspace_folder: String,
}

#[derive(Deserialize)]
pub struct IndexProjectRequest {
    pub workspace_folder: String,
    pub project_path: String,
}

#[derive(Deserialize)]
pub struct DeleteWorkspaceRequest {
    pub workspace_folder: String,
}

#[derive(Serialize, TS)]
#[ts(export, export_to = "api.ts")]
pub struct ProjectResponse {
    pub project_path: String,
    pub project_hash: String,
    pub status: String,
    pub last_indexed_at: Option<DateTime<Utc>>,
    pub error_message: Option<String>,
    pub database_path: String,
    pub parquet_directory: String,
}

#[derive(Serialize, TS)]
#[ts(export, export_to = "api.ts")]
pub struct WorkspaceFolderResponse {
    pub workspace_folder_path: String,
    pub data_directory_name: String,
    pub status: String,
    pub last_indexed_at: Option<DateTime<Utc>>,
    pub project_count: usize,
    pub projects: Vec<ProjectResponse>,
}

#[derive(Serialize)]
pub struct WorkspaceListResponse {
    pub workspaces: Vec<WorkspaceFolderResponse>,
}

#[derive(Serialize)]
pub struct DeleteWorkspaceResponse {
    pub success: bool,
    pub message: String,
}

#[derive(Serialize)]
pub struct WorkspaceStateChangeResponse {
    #[serde(rename = "type")]
    pub change_type: String,
    pub workspace_path: String,
    pub project_path: Option<String>,
    pub status: Option<String>,
    pub timestamp: DateTime<Utc>,
}
