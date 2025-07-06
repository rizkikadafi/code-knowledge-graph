use crate::AppState;
use crate::contract::{EmptyRequest, EndpointConfigTypes};
use crate::define_endpoint;
use crate::endpoints::shared::StatusResponse;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use database::querying::{
    QueryLibrary, QueryResult, QueryResultRow, QueryingService, service::DatabaseQueryingService,
};
use event_bus::types::project_info::{TSProjectInfo, to_ts_project_info};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tracing::info;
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
pub struct GraphRelationship {
    pub id: String,
    pub source: String,
    pub target: String,
    pub relationship_type: String,
    #[ts(type = "Record<string, any>")]
    pub properties: HashMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize, TS, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct DirectoryNodeProperties {
    pub path: String,
    pub absolute_path: String,
    pub repository_name: String,
}

#[derive(Serialize, Deserialize, TS, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct FileNodeProperties {
    pub path: String,
    pub absolute_path: String,
    pub repository_name: String,
    pub language: String,
    pub extension: String,
}

#[derive(Serialize, Deserialize, TS, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct DefinitionNodeProperties {
    pub path: String,
    pub fqn: String,
    pub definition_type: String,
    pub primary_line_number: i32,
    pub primary_start_byte: i64,
    pub primary_end_byte: i64,
    pub total_locations: i32,
}

#[derive(Serialize, Deserialize, TS, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
#[serde(tag = "node_type")]
pub enum TypedGraphNode {
    DirectoryNode {
        id: String,
        label: String,
        properties: DirectoryNodeProperties,
    },
    FileNode {
        id: String,
        label: String,
        properties: FileNodeProperties,
    },
    DefinitionNode {
        id: String,
        label: String,
        properties: DefinitionNodeProperties,
    },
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
        StatusResponse { status }
    }
}

/// Macro to decode URL parameter with early return on error
macro_rules! decode_url_param {
    ($param:expr, $param_name:literal) => {
        match urlencoding::decode($param) {
            Ok(decoded) => decoded.into_owned(),
            Err(_) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(GraphInitialEndpoint::create_error_response(
                        concat!("invalid_", $param_name, "_encoding").to_string(),
                    )),
                )
                    .into_response();
            }
        }
    };
}

/// Handler for the graph initial endpoint
/// Fetches the initial graph structure for a project including top-level directories, files, and definitions
pub async fn graph_initial_handler(
    State(state): State<AppState>,
    Path(path_params): Path<GraphInitialPathRequest>,
    Query(query_params): Query<GraphInitialQueryRequest>,
) -> impl IntoResponse {
    let input_project_path = decode_url_param!(&path_params.project_path, "project_path");
    let input_workspace_folder_path =
        decode_url_param!(&path_params.workspace_folder_path, "workspace_folder_path");

    let directory_limit = query_params.directory_limit.unwrap_or(100);
    let file_limit = query_params.file_limit.unwrap_or(200);
    let definition_limit = query_params.definition_limit.unwrap_or(500);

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

    let project_info = match state
        .workspace_manager
        .get_project_info(&input_workspace_folder_path, &input_project_path)
    {
        Some(info) => info,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(GraphInitialEndpoint::create_error_response(
                    "project_not_found".to_string(),
                )),
            )
                .into_response();
        }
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

    let query_service = DatabaseQueryingService::new(Arc::clone(&state.database));

    info!(
        "Executing initial graph query for project {} and workspace folder {}, query params: {:?}",
        project_info.project_path, input_workspace_folder_path, query_params
    );
    let mut query_result = match query_service.execute_query(
        project_info.database_path.clone(),
        query.query,
        query_params,
    ) {
        Ok(result) => result,
        Err(e) => {
            tracing::error!("Failed to execute initial graph query: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(GraphInitialEndpoint::create_error_response(format!(
                    "Failed to execute graph query: {e}"
                ))),
            )
                .into_response();
        }
    };

    // Convert query result to graph format using structured result mappers
    let graph_data = match convert_query_result_to_graph(&mut query_result) {
        Ok(data) => data,
        Err(e) => {
            tracing::error!("Failed to convert query result to graph: {}", e);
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
            to_ts_project_info(&project_info),
        )),
    )
        .into_response()
}

// TODO: migrate this to a type safe query library
fn convert_query_result_to_graph(
    query_result: &mut Box<dyn QueryResult>,
) -> Result<(Vec<TypedGraphNode>, Vec<GraphRelationship>), Box<dyn std::error::Error>> {
    let mut nodes = Vec::new();
    let mut relationships = Vec::new();
    let mut node_ids = std::collections::HashSet::new();
    let mut relationship_ids = std::collections::HashSet::new();

    let mut all_rows = Vec::new();
    while let Some(row) = query_result.next() {
        let order_priority = row.get_int_value(30)?; // order_priority is now at index 30 due to additional columns
        all_rows.push((row, order_priority));
    }

    // Sort by order_priority (1=directories, 2=files, 3=definitions)
    all_rows.sort_by_key(|(_, priority)| *priority);

    // Process rows in sorted order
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
    // Extract node data
    let source_data = extract_node_data(&*row, 0)?; // Source starts at index 0
    let target_data = extract_node_data(&*row, 14)?; // Target starts at index 14
    
    // Extract relationship data
    let relationship_type = row.get_string_value(28)?;
    let relationship_id = row.get_string_value(29)?;

    // Extract IDs before moving data
    let source_id = source_data.id.clone();
    let target_id = target_data.id.clone();

    // Create nodes if they don't exist
    if node_ids.insert(source_id.clone()) {
        nodes.push(create_typed_node(source_data)?);
    }
    
    if node_ids.insert(target_id.clone()) {
        nodes.push(create_typed_node(target_data)?);
    }

    // Create relationship if it doesn't exist
    if relationship_ids.insert(relationship_id.clone()) {
        relationships.push(GraphRelationship {
            id: relationship_id,
            source: source_id,
            target: target_id,
            relationship_type,
            properties: HashMap::new(),
        });
    }

    Ok(())
}

#[derive(Debug)]
struct NodeData {
    id: String,
    node_type: String,
    name: String,
    path: String,
    absolute_path: String,
    repository_name: String,
    fqn: String,
    definition_type: String,
    language: String,
    extension: String,
    primary_line_number: i64,
    primary_start_byte: i64,
    primary_end_byte: i64,
    total_locations: i64,
}

fn extract_node_data(row: &dyn QueryResultRow, start_index: usize) -> Result<NodeData, Box<dyn std::error::Error>> {
    Ok(NodeData {
        id: row.get_string_value(start_index)?,
        node_type: row.get_string_value(start_index + 1)?,
        name: row.get_string_value(start_index + 2)?,
        path: row.get_string_value(start_index + 3)?,
        absolute_path: row.get_string_value(start_index + 4)?,
        repository_name: row.get_string_value(start_index + 5)?,
        fqn: row.get_string_value(start_index + 6)?,
        definition_type: row.get_string_value(start_index + 7)?,
        language: row.get_string_value(start_index + 8)?,
        extension: row.get_string_value(start_index + 9)?,
        primary_line_number: row.get_int_value(start_index + 10)?,
        primary_start_byte: row.get_int_value(start_index + 11)?,
        primary_end_byte: row.get_int_value(start_index + 12)?,
        total_locations: row.get_int_value(start_index + 13)?,
    })
}

fn create_typed_node(data: NodeData) -> Result<TypedGraphNode, Box<dyn std::error::Error>> {
    let label = if data.node_type == "DefinitionNode" && !data.fqn.is_empty() {
        data.fqn.clone()
    } else {
        data.name.clone()
    };

    let node = match data.node_type.as_str() {
        "DirectoryNode" => TypedGraphNode::DirectoryNode {
            id: data.id,
            label,
            properties: DirectoryNodeProperties {
                path: data.path,
                absolute_path: data.absolute_path,
                repository_name: data.repository_name,
            },
        },
        "FileNode" => TypedGraphNode::FileNode {
            id: data.id,
            label,
            properties: FileNodeProperties {
                path: data.path,
                absolute_path: data.absolute_path,
                repository_name: data.repository_name,
                language: data.language,
                extension: data.extension,
            },
        },
        "DefinitionNode" => TypedGraphNode::DefinitionNode {
            id: data.id,
            label,
            properties: DefinitionNodeProperties {
                path: data.path,
                fqn: data.fqn,
                definition_type: data.definition_type,
                primary_line_number: data.primary_line_number as i32,
                primary_start_byte: data.primary_start_byte,
                primary_end_byte: data.primary_end_byte,
                total_locations: data.total_locations as i32,
            },
        },
        _ => TypedGraphNode::DirectoryNode {
            id: data.id,
            label,
            properties: DirectoryNodeProperties {
                path: data.path,
                absolute_path: data.absolute_path,
                repository_name: data.repository_name,
            },
        },
    };

    Ok(node)
}

#[cfg(test)]
mod tests {
    use crate::testing::{build_app_state, index_data};
    use testing::repository::TestRepository;

    use super::*;
    use axum::{Router, routing::get};
    use axum_test::TestServer;
    use std::path::PathBuf;
    use tempfile::TempDir;

    async fn create_test_app_with_indexed_data() -> (Router, AppState, TempDir) {
        let temp_dir = TempDir::new().unwrap();

        let workspace_folder = temp_dir.path().join("test_workspace");
        std::fs::create_dir_all(&workspace_folder).unwrap();

        let _repository =
            TestRepository::new(&workspace_folder.join("test-repo"), Some("test-repo"));

        let (app_state, temp_dir) =
            build_app_state(temp_dir, vec![workspace_folder], None).unwrap();

        let workspace_folder_paths = app_state
            .workspace_manager
            .list_workspace_folders()
            .iter()
            .map(|w| w.workspace_folder_path.clone())
            .collect::<Vec<_>>();

        index_data(
            &app_state,
            workspace_folder_paths.iter().map(PathBuf::from).collect(),
        );

        let app = Router::new()
            .route(
                "/graph/initial/{workspace_folder_path}/{project_path}",
                get(graph_initial_handler),
            )
            .with_state(app_state.clone());

        (app, app_state, temp_dir)
    }

    #[tokio::test]
    async fn test_graph_initial_empty_project_path() {
        let (app, _app_state, _temp_dir) = create_test_app_with_indexed_data().await;
        let server = TestServer::new(app).unwrap();

        let response = server.get("/graph/initial/placeholder_workspace/%20").await;

        response.assert_status(StatusCode::BAD_REQUEST);
        let body: StatusResponse = response.json();
        assert_eq!(body.status, "empty_project_path");
    }

    #[tokio::test]
    async fn test_graph_initial_malformed_request() {
        let (app, _app_state, _temp_dir) = create_test_app_with_indexed_data().await;
        let server = TestServer::new(app).unwrap();

        let response = server.get("/graph/initial/missing_project_path").await;

        response.assert_status(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn test_graph_initial_with_real_indexed_data() {
        let (app, app_state, _temp_dir) = create_test_app_with_indexed_data().await;
        let server = TestServer::new(app).unwrap();

        // Get the actual workspace and project paths that were registered with the WorkspaceManager
        // These are already canonicalized internally by the WorkspaceManager
        let workspaces = app_state.workspace_manager.list_workspace_folders();
        assert!(!workspaces.is_empty(), "Should have at least one workspace");

        let workspace_info = &workspaces[0];
        let workspace_folder_path = &workspace_info.workspace_folder_path;

        let projects = app_state
            .workspace_manager
            .list_projects_in_workspace(workspace_folder_path);
        assert!(!projects.is_empty(), "Should have at least one project");

        let project_path = &projects[0].project_path;

        let encoded_project_path = urlencoding::encode(project_path);
        let encoded_workspace_folder_path = urlencoding::encode(workspace_folder_path);

        let url_string = format!(
            "/graph/initial/{encoded_workspace_folder_path}/{encoded_project_path}?directory_limit=100&file_limit=200&definition_limit=500"
        );

        let response = server.get(&url_string).await;

        let body = response.json::<GraphInitialSuccessResponse>();

        assert_eq!(body.project_info.project_path, *project_path);

        let directory_nodes: Vec<_> = body
            .nodes
            .iter()
            .filter(|n| matches!(n, TypedGraphNode::DirectoryNode { .. }))
            .collect();
        assert!(
            !directory_nodes.is_empty(),
            "Should have at least one directory node"
        );
        let file_nodes: Vec<_> = body
            .nodes
            .iter()
            .filter(|n| matches!(n, TypedGraphNode::FileNode { .. }))
            .collect();
        assert!(!file_nodes.is_empty(), "Should have at least one file node");

        let definition_nodes: Vec<_> = body
            .nodes
            .iter()
            .filter(|n| matches!(n, TypedGraphNode::DefinitionNode { .. }))
            .collect();
        assert!(
            !definition_nodes.is_empty(),
            "Should have at least one definition node"
        );

        if let Some(TypedGraphNode::DirectoryNode { properties, .. }) = directory_nodes.first() {
            assert!(!properties.path.is_empty(), "DirectoryNode path should not be empty");
            assert!(!properties.absolute_path.is_empty(), "DirectoryNode absolute_path should not be empty");
            assert!(!properties.repository_name.is_empty(), "DirectoryNode repository_name should not be empty");
        }

        if let Some(TypedGraphNode::FileNode { properties, .. }) = file_nodes.first() {
            assert!(!properties.path.is_empty(), "FileNode path should not be empty");
            assert!(!properties.absolute_path.is_empty(), "FileNode absolute_path should not be empty");
            assert!(!properties.repository_name.is_empty(), "FileNode repository_name should not be empty");
            assert!(!properties.language.is_empty(), "FileNode language should not be empty");
            assert!(!properties.extension.is_empty(), "FileNode extension should not be empty");
        }

        if let Some(TypedGraphNode::DefinitionNode { properties, .. }) = definition_nodes.first() {
            assert!(!properties.path.is_empty(), "DefinitionNode path should not be empty");
            assert!(!properties.fqn.is_empty(), "DefinitionNode fqn should not be empty");
            assert!(!properties.definition_type.is_empty(), "DefinitionNode definition_type should not be empty");
            assert!(properties.primary_line_number > 0, "DefinitionNode primary_line_number should be positive");
            assert!(properties.primary_start_byte >= 0, "DefinitionNode primary_start_byte should be non-negative");
            assert!(properties.primary_end_byte >= properties.primary_start_byte, "DefinitionNode primary_end_byte should be >= start_byte");
            assert!(properties.total_locations > 0, "DefinitionNode total_locations should be positive");
        }
    }
}
