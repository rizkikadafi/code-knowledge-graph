use super::shared::{
    create_error_response, create_typed_node, extract_node_data, GraphRelationship, TypedGraphNode,
};
use crate::contract::{EmptyRequest, EndpointConfigTypes};
use crate::decode_url_param;
use crate::define_endpoint;
use crate::endpoints::shared::StatusResponse;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use database::querying::mappers::RELATIONSHIP_TYPE_MAPPER;
use database::querying::{
    service::DatabaseQueryingService, QueryLibrary, QueryResult, QueryResultRow, QueryingService,
};
use event_bus::types::project_info::TSProjectInfo;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{error, info};
use ts_rs::TS;
use urlencoding;

#[derive(Deserialize, Serialize, TS, Default, Clone, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphInitialPathRequest {
    pub workspace_folder_path: String,
    pub project_path: String,
}

#[derive(Deserialize, Serialize, TS, Default, Clone, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphInitialQueryRequest {
    pub directory_limit: Option<i32>,
    pub file_limit: Option<i32>,
    pub definition_limit: Option<i32>,
    pub imported_symbol_limit: Option<i32>,
    pub project_id: Option<String>,
    pub branch: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Default, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphInitialSuccessResponse {
    pub nodes: Vec<TypedGraphNode>,
    pub relationships: Vec<GraphRelationship>,
    pub project_info: TSProjectInfo,
}

#[derive(Serialize, Deserialize, TS, Default, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphInitialResponses {
    #[serde(rename = "200")]
    pub ok: Option<GraphInitialSuccessResponse>,
    #[serde(rename = "404")]
    pub not_found: Option<StatusResponse>,
    #[serde(rename = "400")]
    pub bad_request: Option<StatusResponse>,
    #[serde(rename = "500")]
    pub internal_server_error: Option<StatusResponse>,
}

pub struct GraphInitialEndpointConfig;

impl EndpointConfigTypes for GraphInitialEndpointConfig {
    type PathRequest = GraphInitialPathRequest;
    type BodyRequest = EmptyRequest;
    type QueryRequest = GraphInitialQueryRequest;
    type Response = GraphInitialSuccessResponse;
}

define_endpoint! {
    GraphInitialEndpoint,
    GraphInitialEndpointDef,
    Get,
    "/graph/initial/{workspace_folder_path}/{project_path}",
    ts_path_type = "\"/api/graph/initial/{workspace_folder_path}/{project_path}\"",
    config = GraphInitialEndpointConfig,
    export_to = "../../../packages/gkg/src/api.ts"
}

impl GraphInitialEndpoint {
    pub fn create_success_response(
        nodes: Vec<TypedGraphNode>,
        relationships: Vec<GraphRelationship>,
        project_info: TSProjectInfo,
    ) -> GraphInitialSuccessResponse {
        GraphInitialSuccessResponse {
            nodes,
            relationships,
            project_info,
        }
    }

    pub fn create_error_response(status: String) -> StatusResponse {
        create_error_response(status)
    }
}

/// Handler for the graph initial endpoint
/// Fetches the initial graph structure for a project including top-level directories, files, and definitions
pub async fn graph_initial_handler(
    State(state): State<AppState>,
    Path(path_params): Path<GraphInitialPathRequest>,
    Query(query_params): Query<GraphInitialQueryRequest>,
) -> impl IntoResponse {
    let input_project_path = decode_url_param!(
        &path_params.project_path,
        "project_path",
        GraphInitialEndpoint::create_error_response
    );
    let input_workspace_folder_path = decode_url_param!(
        &path_params.workspace_folder_path,
        "workspace_folder_path",
        GraphInitialEndpoint::create_error_response
    );

    let directory_limit = query_params.directory_limit.unwrap_or(100);
    let file_limit = query_params.file_limit.unwrap_or(200);
    let definition_limit = query_params.definition_limit.unwrap_or(500);
    let imported_symbol_limit = query_params.imported_symbol_limit.unwrap_or(50);

    if input_project_path.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(GraphInitialEndpoint::create_error_response(
                "empty_project_path".to_string(),
            )),
        )
            .into_response();
    }

    info!(
        "Received request {workspace_folder_path} {project_path} {query_params:?}",
        workspace_folder_path = input_workspace_folder_path,
        project_path = input_project_path,
        query_params = query_params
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
                Json(GraphInitialEndpoint::create_error_response(msg)),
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

    let query = QueryLibrary::get_initial_project_graph_query();

    let mut query_params = serde_json::Map::new();
    query_params.insert(
        "directory_limit".to_string(),
        serde_json::Value::Number(directory_limit.into()),
    );
    query_params.insert(
        "file_limit".to_string(),
        serde_json::Value::Number(file_limit.into()),
    );
    query_params.insert(
        "definition_limit".to_string(),
        serde_json::Value::Number(definition_limit.into()),
    );
    query_params.insert(
        "imported_symbol_limit".to_string(),
        serde_json::Value::Number(imported_symbol_limit.into()),
    );

    let query_service = DatabaseQueryingService::new(Arc::clone(&state.database));

    info!(
        "Executing initial graph query for namespace graph, workspace folder {}, query params: {:?}",
        input_workspace_folder_path, query_params
    );
    let mut query_result =
        match query_service.execute_query(database_path.clone(), query.query, query_params) {
            Ok(result) => result,
            Err(e) => {
                error!("Failed to execute initial graph query: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(GraphInitialEndpoint::create_error_response(format!(
                        "Failed to execute graph query: {e}"
                    ))),
                )
                    .into_response();
            }
        };

    let graph_data = match convert_query_result_to_graph(&mut query_result) {
        Ok(data) => data,
        Err(e) => {
            error!("Failed to convert query result to graph: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(GraphInitialEndpoint::create_error_response(format!(
                    "Failed to process graph data: {e}"
                ))),
            )
                .into_response();
        }
    };

    (
        StatusCode::OK,
        Json(GraphInitialEndpoint::create_success_response(
            graph_data.0,
            graph_data.1,
            project_info,
        )),
    )
        .into_response()
}

fn convert_query_result_to_graph(
    query_result: &mut Box<dyn QueryResult>,
) -> Result<(Vec<TypedGraphNode>, Vec<GraphRelationship>), Box<dyn std::error::Error>> {
    let mut nodes = Vec::new();
    let mut relationships = Vec::new();
    let mut node_ids = std::collections::HashSet::new();
    let mut relationship_ids = std::collections::HashSet::new();

    let mut all_rows = Vec::new();
    while let Some(row) = query_result.next() {
        let order_priority = row.get_int_value(37)?;
        all_rows.push((row, order_priority));
    }

    all_rows.sort_by_key(|(_, priority)| *priority);

    for (row, _) in all_rows {
        process_graph_row(
            row,
            &mut nodes,
            &mut relationships,
            &mut node_ids,
            &mut relationship_ids,
        )?;
    }

    Ok((nodes, relationships))
}

fn process_graph_row(
    row: Box<dyn QueryResultRow>,
    nodes: &mut Vec<TypedGraphNode>,
    relationships: &mut Vec<GraphRelationship>,
    node_ids: &mut std::collections::HashSet<String>,
    relationship_ids: &mut std::collections::HashSet<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let source_data = extract_node_data(&*row, 0)?;
    let target_data = extract_node_data(&*row, 17)?;

    let relationship_name = row.get_string_value(34)?;
    let relationship_id = row.get_string_value(35)?;
    let relationship_type = RELATIONSHIP_TYPE_MAPPER(&*row, 36)?;

    let source_id = source_data.id.clone();
    let target_id = target_data.id.clone();

    if node_ids.insert(source_id.clone()) {
        nodes.push(create_typed_node(source_data)?);
    }

    if node_ids.insert(target_id.clone()) {
        nodes.push(create_typed_node(target_data)?);
    }

    if relationship_ids.insert(relationship_id.clone()) {
        relationships.push(GraphRelationship {
            id: relationship_id,
            source: source_id,
            target: target_id,
            relationship_name,
            relationship_type: relationship_type.to_string(),
        });
    }

    Ok(())
}
