use crate::contract::EmptyRequest;
use crate::endpoints::shared::StatusResponse;
use crate::define_endpoint;
use crate::WORKSPACE_MANAGER;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, Serialize, TS, Default)]
#[ts(export, export_to = "bindings/api.ts")]
pub struct WorkspacePathRequest {
    pub workspace: String,
}

#[derive(Serialize, TS, Default)]
#[ts(export, export_to = "bindings/api.ts")]
pub struct WorkspaceResponse {
    pub path: String,
}

#[derive(Serialize, TS, Default)]
#[ts(export, export_to = "bindings/api.ts")]
pub struct WorkspaceLoadResponses {
    #[serde(rename = "201")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<WorkspaceResponse>,
    #[serde(rename = "400")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bad_request: Option<StatusResponse>,
    #[serde(rename = "500")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub internal_server_error: Option<StatusResponse>,
}

define_endpoint! {
    WorkspaceLoadEndpoint,
    WorkspaceLoadEndpointDef,
    Post,
    "/workspace/load",
    ts_path_type = "\"/workspace/load\"",
    PathRequest = EmptyRequest,
    BodyRequest = WorkspacePathRequest,
    QueryRequest = EmptyRequest,
    Response = WorkspaceLoadResponses
}

impl WorkspaceLoadEndpoint {
    pub fn create_response(path: String) -> WorkspaceResponse {
        WorkspaceResponse { path }
    }
    
    pub fn create_error_response(status: String) -> StatusResponse {
        StatusResponse { status }
    }
}

/// Handler for loading/registering a workspace folder
/// Validates the path and registers it with the workspace manager
pub async fn load_workspace_handler(
    Json(payload): Json<WorkspacePathRequest>,
) -> impl IntoResponse {
    let path = std::path::Path::new(&payload.workspace);
    if !path.is_dir() {
        return (
            StatusCode::BAD_REQUEST,
            Json(WorkspaceLoadResponses {
                bad_request: Some(WorkspaceLoadEndpoint::create_error_response(
                    "path_is_not_a_directory".to_string(),
                )),
                ..Default::default()
            }),
        )
            .into_response();
    }

    match WORKSPACE_MANAGER.register_workspace_folder(path) {
        Ok(discovery_result) => {
            let workspace_path = discovery_result.workspace_folder_path.clone();
            super::workspace_index::spawn_indexing_task(workspace_path, None);

            (
                StatusCode::CREATED,
                Json(WorkspaceLoadResponses {
                    created: Some(WorkspaceLoadEndpoint::create_response(
                        discovery_result.workspace_folder_path,
                    )),
                    ..Default::default()
                }),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(WorkspaceLoadResponses {
                internal_server_error: Some(WorkspaceLoadEndpoint::create_error_response(
                    format!("failed_to_load_workspace: {e}"),
                )),
                ..Default::default()
            }),
        )
            .into_response(),
    }
} 