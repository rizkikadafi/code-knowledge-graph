use super::shared::create_error_response;
use crate::contract::{EmptyRequest, EndpointConfigTypes};
use crate::define_endpoint;
use crate::{decode_url_param, AppState};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use database::kuzu::service::NodeDatabaseService;
use event_bus::types::project_info::TSProjectInfo;
use serde::{Deserialize, Serialize};
use tracing::{error, info};
use ts_rs::TS;

#[derive(Deserialize, Serialize, TS, Default, Clone, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphStatsPathRequest {
    pub workspace_folder_path: String,
    pub project_path: String,
}

#[derive(Deserialize, Serialize, TS, Default, Clone, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphStatsQueryRequest {
    pub project_id: Option<String>,
    pub branch: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Default, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphNodeCountsResponse {
    pub directory_count: u32,
    pub file_count: u32,
    pub definition_count: u32,
    pub imported_symbol_count: u32,
}

#[derive(Serialize, Deserialize, TS, Default, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphRelationshipCountsResponse {
    pub directory_relationships: u32,
    pub file_relationships: u32,
    pub definition_relationships: u32,
}

#[derive(Serialize, Deserialize, TS, Default, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphStatsSuccessResponse {
    pub total_nodes: u32,
    pub total_relationships: u32,
    pub node_counts: GraphNodeCountsResponse,
    pub relationship_counts: GraphRelationshipCountsResponse,
    pub project_info: TSProjectInfo,
}

#[derive(Serialize, Deserialize, TS, Default, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphStatsResponses {
    #[serde(rename = "200")]
    pub ok: Option<GraphStatsSuccessResponse>,
    #[serde(rename = "404")]
    pub not_found: Option<crate::endpoints::shared::StatusResponse>,
    #[serde(rename = "400")]
    pub bad_request: Option<crate::endpoints::shared::StatusResponse>,
    #[serde(rename = "500")]
    pub internal_server_error: Option<crate::endpoints::shared::StatusResponse>,
}

pub struct GraphStatsEndpointConfig;

impl EndpointConfigTypes for GraphStatsEndpointConfig {
    type PathRequest = GraphStatsPathRequest;
    type BodyRequest = EmptyRequest;
    type QueryRequest = GraphStatsQueryRequest;
    type Response = GraphStatsSuccessResponse;
}

define_endpoint! {
    GraphStatsEndpoint,
    GraphStatsEndpointDef,
    Get,
    "/graph/stats/{workspace_folder_path}/{project_path}",
    ts_path_type = "\"/api/graph/stats/{workspace_folder_path}/{project_path}\"",
    config = GraphStatsEndpointConfig,
    export_to = "../../../packages/gkg/src/api.ts"
}

impl GraphStatsEndpoint {
    pub fn create_success_response(
        total_nodes: u32,
        total_relationships: u32,
        node_counts: GraphNodeCountsResponse,
        relationship_counts: GraphRelationshipCountsResponse,
        project_info: TSProjectInfo,
    ) -> GraphStatsSuccessResponse {
        GraphStatsSuccessResponse {
            total_nodes,
            total_relationships,
            node_counts,
            relationship_counts,
            project_info,
        }
    }

    pub fn create_error_response(status: String) -> crate::endpoints::shared::StatusResponse {
        create_error_response(status)
    }
}

pub async fn graph_stats_handler(
    State(state): State<AppState>,
    Path(path_params): Path<GraphStatsPathRequest>,
    Query(query_params): Query<GraphStatsQueryRequest>,
) -> impl IntoResponse {
    let input_project_path = decode_url_param!(
        &path_params.project_path,
        "project_path",
        GraphStatsEndpoint::create_error_response
    );
    let input_workspace_folder_path = decode_url_param!(
        &path_params.workspace_folder_path,
        "workspace_folder_path",
        GraphStatsEndpoint::create_error_response
    );

    if input_project_path.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(GraphStatsEndpoint::create_error_response(
                "empty_project_path".to_string(),
            )),
        )
            .into_response();
    }

    info!(
        "Received graph stats request {workspace_folder_path} {project_path}",
        workspace_folder_path = input_workspace_folder_path,
        project_path = input_project_path,
    );

    let project_id = query_params
        .project_id
        .clone()
        .unwrap_or_else(|| "0".to_string());
    let branch = query_params
        .branch
        .clone()
        .unwrap_or_else(|| "main".to_string());

    // Resolve project database path
    let database_path = match super::shared::resolve_project_database_path(
        &state,
        &project_id,
        &branch,
        Some(input_project_path.as_str()),
    )
    .await
    {
        Ok(path) => path,
        Err((status, msg)) => {
            return (status, Json(GraphStatsEndpoint::create_error_response(msg))).into_response();
        }
    };

    let database = state
        .database
        .get_or_create_database(database_path.to_str().unwrap(), None);
    if database.is_none() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(GraphStatsEndpoint::create_error_response(
                "database_not_found".to_string(),
            )),
        )
            .into_response();
    }

    let database = database.unwrap();
    let node_service = NodeDatabaseService::new(&database);

    let node_counts = match node_service.get_node_counts() {
        Ok(counts) => counts,
        Err(e) => {
            error!("Failed to get node counts: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(GraphStatsEndpoint::create_error_response(format!(
                    "failed_to_get_node_counts: {e}"
                ))),
            )
                .into_response();
        }
    };

    let relationship_counts = match node_service.get_relationship_counts() {
        Ok(counts) => counts,
        Err(e) => {
            error!("Failed to get relationship counts: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(GraphStatsEndpoint::create_error_response(format!(
                    "failed_to_get_relationship_counts: {e}"
                ))),
            )
                .into_response();
        }
    };

    let total_nodes = node_counts.directory_count
        + node_counts.file_count
        + node_counts.definition_count
        + node_counts.imported_symbol_count;

    let total_relationships = relationship_counts.directory_relationships
        + relationship_counts.file_relationships
        + relationship_counts.definition_relationships;

    let project_id = query_params
        .project_id
        .clone()
        .unwrap_or_else(|| "0".to_string());
    let branch = query_params
        .branch
        .clone()
        .unwrap_or_else(|| "main".to_string());

    let project_info = TSProjectInfo {
        project_path: input_project_path.clone(),
        workspace_folder_path: input_workspace_folder_path.clone(),
        project_hash: String::new(),
        status: "ready".to_string(),
        last_indexed_at: None,
        error_message: None,
        database_path: database_path.to_string_lossy().to_string(),
        parquet_directory: String::new(),
        project_id: Some(project_id),
        branch: Some(branch),
    };

    (
        StatusCode::OK,
        Json(GraphStatsEndpoint::create_success_response(
            total_nodes,
            total_relationships,
            GraphNodeCountsResponse {
                directory_count: node_counts.directory_count,
                file_count: node_counts.file_count,
                definition_count: node_counts.definition_count,
                imported_symbol_count: node_counts.imported_symbol_count,
            },
            GraphRelationshipCountsResponse {
                directory_relationships: relationship_counts.directory_relationships,
                file_relationships: relationship_counts.file_relationships,
                definition_relationships: relationship_counts.definition_relationships,
            },
            project_info,
        )),
    )
        .into_response()
}
