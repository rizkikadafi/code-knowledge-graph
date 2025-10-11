use super::shared::{create_error_response, create_typed_node, extract_node_data, TypedGraphNode};
use crate::contract::{EmptyRequest, EndpointConfigTypes};
use crate::decode_url_param;
use crate::define_endpoint;
use crate::endpoints::shared::StatusResponse;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use database::querying::{
    service::DatabaseQueryingService, QueryLibrary, QueryResult, QueryingService,
};
use event_bus::types::project_info::TSProjectInfo;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{error, info};
use ts_rs::TS;
use urlencoding;

#[derive(Deserialize, Serialize, TS, Default, Clone, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphSearchPathRequest {
    pub workspace_folder_path: String,
    pub project_path: String,
}

#[derive(Deserialize, Serialize, TS, Default, Clone, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphSearchQueryRequest {
    pub search_term: String,
    pub limit: Option<i32>,
    pub project_id: Option<String>,
    pub branch: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Default, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphSearchSuccessResponse {
    pub nodes: Vec<TypedGraphNode>,
    pub project_info: TSProjectInfo,
}

#[derive(Serialize, Deserialize, TS, Default, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphSearchResponses {
    #[serde(rename = "200")]
    pub ok: Option<GraphSearchSuccessResponse>,
    #[serde(rename = "404")]
    pub not_found: Option<StatusResponse>,
    #[serde(rename = "400")]
    pub bad_request: Option<StatusResponse>,
    #[serde(rename = "500")]
    pub internal_server_error: Option<StatusResponse>,
}

pub struct GraphSearchEndpointConfig;

impl EndpointConfigTypes for GraphSearchEndpointConfig {
    type PathRequest = GraphSearchPathRequest;
    type BodyRequest = EmptyRequest;
    type QueryRequest = GraphSearchQueryRequest;
    type Response = GraphSearchSuccessResponse;
}

define_endpoint! {
    GraphSearchEndpoint,
    GraphSearchEndpointDef,
    Get,
    "/graph/search/{workspace_folder_path}/{project_path}",
    ts_path_type = "\"/api/graph/search/{workspace_folder_path}/{project_path}\"",
    config = GraphSearchEndpointConfig,
    export_to = "../../../packages/gkg/src/api.ts"
}

impl GraphSearchEndpoint {
    pub fn create_success_response(
        nodes: Vec<TypedGraphNode>,
        project_info: TSProjectInfo,
    ) -> GraphSearchSuccessResponse {
        GraphSearchSuccessResponse {
            nodes,
            project_info,
        }
    }

    pub fn create_error_response(status: String) -> StatusResponse {
        create_error_response(status)
    }
}

pub async fn graph_search_handler(
    State(state): State<AppState>,
    Path(path_params): Path<GraphSearchPathRequest>,
    Query(query_params): Query<GraphSearchQueryRequest>,
) -> impl IntoResponse {
    let input_project_path = decode_url_param!(
        &path_params.project_path,
        "project_path",
        GraphSearchEndpoint::create_error_response
    );
    let input_workspace_folder_path = decode_url_param!(
        &path_params.workspace_folder_path,
        "workspace_folder_path",
        GraphSearchEndpoint::create_error_response
    );

    let search_term = query_params.search_term.trim();
    let limit = query_params.limit.unwrap_or(100);

    if input_project_path.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(GraphSearchEndpoint::create_error_response(
                "empty_project_path".to_string(),
            )),
        )
            .into_response();
    }

    if search_term.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(GraphSearchEndpoint::create_error_response(
                "empty_search_term".to_string(),
            )),
        )
            .into_response();
    }

    info!(
        "Received search request {workspace_folder_path} {project_path} search_term=\"{search_term}\" limit={limit}",
        workspace_folder_path = input_workspace_folder_path,
        project_path = input_project_path,
        search_term = search_term,
        limit = limit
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
            return (
                status,
                Json(GraphSearchEndpoint::create_error_response(msg)),
            )
                .into_response();
        }
    };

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

    let query = QueryLibrary::get_search_nodes_query();

    let mut query_params = serde_json::Map::new();
    query_params.insert(
        "search_term".to_string(),
        serde_json::Value::String(search_term.to_string()),
    );
    query_params.insert("limit".to_string(), serde_json::Value::Number(limit.into()));

    let query_service = DatabaseQueryingService::new(Arc::clone(&state.database));

    info!(
        "Executing search query for namespace graph, workspace folder {}, search_term=\"{}\", limit={}",
        input_workspace_folder_path, search_term, limit
    );
    let mut query_result =
        match query_service.execute_query(database_path.clone(), query.query, query_params) {
            Ok(result) => result,
            Err(e) => {
                error!("Failed to execute search query: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(GraphSearchEndpoint::create_error_response(format!(
                        "Failed to execute search query: {e}"
                    ))),
                )
                    .into_response();
            }
        };

    let nodes = match convert_query_result_to_nodes(&mut query_result) {
        Ok(nodes) => nodes,
        Err(e) => {
            error!("Failed to convert query result to nodes: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(GraphSearchEndpoint::create_error_response(format!(
                    "Failed to process search results: {e}"
                ))),
            )
                .into_response();
        }
    };

    (
        StatusCode::OK,
        Json(GraphSearchEndpoint::create_success_response(
            nodes,
            project_info,
        )),
    )
        .into_response()
}

fn convert_query_result_to_nodes(
    query_result: &mut Box<dyn QueryResult>,
) -> Result<Vec<TypedGraphNode>, Box<dyn std::error::Error>> {
    let mut nodes = Vec::new();

    while let Some(row) = query_result.next() {
        let node_data = extract_node_data(&*row, 0)?;
        nodes.push(create_typed_node(node_data)?);
    }

    Ok(nodes)
}
