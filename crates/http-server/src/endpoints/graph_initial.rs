use crate::AppState;
use crate::contract::{EmptyRequest, EndpointConfigTypes};
use crate::define_endpoint;
use crate::endpoints::shared::StatusResponse;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use database::querying::{
    QueryLibrary, QueryResult, QueryResultRow, QueryingService, service::DatabaseQueryingService,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use ts_rs::TS;
use urlencoding;

#[derive(Deserialize, Serialize, TS, Default, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphInitialPathRequest {
    pub workspace_folder_path: String,
    pub project_path: String,
}

#[derive(Serialize, Deserialize, TS, Default)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphInitialSuccessResponse {
    pub nodes: Vec<GraphNode>,
    pub relationships: Vec<GraphRelationship>,
    pub project_info: ProjectInfo,
}

#[derive(Serialize, Deserialize, TS, Default)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub node_type: String,
    #[ts(type = "Record<string, any>")]
    pub properties: HashMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize, TS, Default)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphRelationship {
    pub id: String,
    pub source: String,
    pub target: String,
    pub relationship_type: String,
    #[ts(type = "Record<string, any>")]
    pub properties: HashMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize, TS, Default)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct ProjectInfo {
    pub name: String,
    pub path: String,
    pub repository_name: String,
}

#[derive(Serialize, Deserialize, TS, Default)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphInitialResponses {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ok: Option<GraphInitialSuccessResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_found: Option<StatusResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bad_request: Option<StatusResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub internal_server_error: Option<StatusResponse>,
}

pub struct GraphInitialEndpointConfig;

impl EndpointConfigTypes for GraphInitialEndpointConfig {
    type PathRequest = GraphInitialPathRequest;
    type BodyRequest = EmptyRequest;
    type QueryRequest = EmptyRequest;
    type Response = GraphInitialResponses;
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
        nodes: Vec<GraphNode>,
        relationships: Vec<GraphRelationship>,
        project_info: ProjectInfo,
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
                    Json(GraphInitialResponses {
                        bad_request: Some(GraphInitialEndpoint::create_error_response(
                            concat!("invalid_", $param_name, "_encoding").to_string(),
                        )),
                        ..Default::default()
                    }),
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
) -> impl IntoResponse {
    // URL decode parameters
    let input_project_path = decode_url_param!(&path_params.project_path, "project_path");
    let input_workspace_folder_path =
        decode_url_param!(&path_params.workspace_folder_path, "workspace_folder_path");

    // Validate request
    if input_project_path.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(GraphInitialResponses {
                bad_request: Some(GraphInitialEndpoint::create_error_response(
                    "empty_project_path".to_string(),
                )),
                ..Default::default()
            }),
        )
            .into_response();
    }

    println!("Getting project info for {input_workspace_folder_path} {input_project_path}");
    let project_info = match state
        .workspace_manager
        .get_project_info(&input_workspace_folder_path, &input_project_path)
    {
        Some(info) => info,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(GraphInitialResponses {
                    not_found: Some(GraphInitialEndpoint::create_error_response(
                        "project_not_found".to_string(),
                    )),
                    ..Default::default()
                }),
            )
                .into_response();
        }
    };

    // Get the query from the library
    let query = QueryLibrary::get_initial_project_graph_query();

    // Prepare query parameters (none needed for this query)
    let query_params = serde_json::Map::new();

    // Create query service
    let query_service = DatabaseQueryingService::new(Arc::clone(&state.database));

    // Execute the query to get initial graph structure: directories, files, and definitions
    let mut query_result =
        match query_service.execute_query(project_info.database_path, query.query, query_params) {
            Ok(result) => result,
            Err(e) => {
                tracing::error!("Failed to execute initial graph query: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(GraphInitialResponses {
                        internal_server_error: Some(GraphInitialEndpoint::create_error_response(
                            format!("Failed to execute graph query: {e}"),
                        )),
                        ..Default::default()
                    }),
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
                Json(GraphInitialResponses {
                    internal_server_error: Some(GraphInitialEndpoint::create_error_response(
                        format!("Failed to process graph data: {e}"),
                    )),
                    ..Default::default()
                }),
            )
                .into_response();
        }
    };

    // Extract repository name from project path (last directory name)
    let repository_name = std::path::Path::new(&input_project_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Unknown")
        .to_string();

    let project_info = ProjectInfo {
        name: repository_name.clone(),
        path: input_project_path.clone(),
        repository_name,
    };

    (
        StatusCode::OK,
        Json(GraphInitialResponses {
            ok: Some(GraphInitialEndpoint::create_success_response(
                graph_data.0,
                graph_data.1,
                project_info,
            )),
            ..Default::default()
        }),
    )
        .into_response()
}

fn convert_query_result_to_graph(
    query_result: &mut Box<dyn QueryResult>,
) -> Result<(Vec<GraphNode>, Vec<GraphRelationship>), Box<dyn std::error::Error>> {
    let mut nodes = Vec::new();
    let mut relationships = Vec::new();
    let mut node_ids = std::collections::HashSet::new();
    let mut relationship_ids = std::collections::HashSet::new();

    // Process query result row by row for better memory efficiency
    while let Some(row) = query_result.next() {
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
    nodes: &mut Vec<GraphNode>,
    relationships: &mut Vec<GraphRelationship>,
    node_ids: &mut std::collections::HashSet<String>,
    relationship_ids: &mut std::collections::HashSet<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    // Extract source node
    let source_id = row.get_string_value(0)?; // source_id
    if node_ids.insert(source_id.clone()) {
        let source_type = row.get_string_value(1)?; // source_type
        let source_name = row.get_string_value(2)?; // source_name
        let source_path = row.get_string_value(3)?; // source_path
        let source_fqn = row.get_string_value(4)?; // source_fqn

        let mut properties = HashMap::new();
        if !source_path.is_empty() {
            properties.insert(
                "path".to_string(),
                serde_json::Value::String(source_path.clone()),
            );
        }
        if !source_fqn.is_empty() {
            properties.insert(
                "fqn".to_string(),
                serde_json::Value::String(source_fqn.clone()),
            );
        }

        let label = if source_type == "DefinitionNode" && !source_fqn.is_empty() {
            source_fqn
        } else {
            source_name.clone()
        };

        nodes.push(GraphNode {
            id: source_id,
            label,
            node_type: source_type,
            properties,
        });
    }

    // Extract target node
    let target_id = row.get_string_value(5)?; // target_id
    if node_ids.insert(target_id.clone()) {
        let target_type = row.get_string_value(6)?; // target_type
        let target_name = row.get_string_value(7)?; // target_name
        let target_path = row.get_string_value(8)?; // target_path
        let target_fqn = row.get_string_value(9)?; // target_fqn

        let mut properties = HashMap::new();
        if !target_path.is_empty() {
            properties.insert(
                "path".to_string(),
                serde_json::Value::String(target_path.clone()),
            );
        }
        if !target_fqn.is_empty() {
            properties.insert(
                "fqn".to_string(),
                serde_json::Value::String(target_fqn.clone()),
            );
        }

        let label = if target_type == "DefinitionNode" && !target_fqn.is_empty() {
            target_fqn
        } else {
            target_name.clone()
        };

        nodes.push(GraphNode {
            id: target_id,
            label,
            node_type: target_type,
            properties,
        });
    }

    // Extract relationship
    let relationship_id = row.get_string_value(11)?; // relationship_id
    if relationship_ids.insert(relationship_id.clone()) {
        let relationship_type = row.get_string_value(10)?; // relationship_type

        relationships.push(GraphRelationship {
            id: relationship_id,
            source: row.get_string_value(0)?, // source_id
            target: row.get_string_value(5)?, // target_id
            relationship_type,
            properties: HashMap::new(),
        });
    }

    Ok(())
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

        // Create a workspace folder that contains the test repository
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

        // Test with whitespace-only project path
        // Use a placeholder workspace path since we're testing the empty project path validation
        let response = server.get("/graph/initial/placeholder_workspace/%20").await; // URL encoded space

        response.assert_status(StatusCode::BAD_REQUEST);
        let body: GraphInitialResponses = response.json();
        assert!(body.bad_request.is_some());
        assert_eq!(body.bad_request.unwrap().status, "empty_project_path");
    }

    #[tokio::test]
    async fn test_graph_initial_malformed_request() {
        let (app, _app_state, _temp_dir) = create_test_app_with_indexed_data().await;
        let server = TestServer::new(app).unwrap();

        // Test with invalid route (missing project path parameter)
        let response = server.get("/graph/initial/missing_project_path").await;

        response.assert_status(StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    #[test_log::test]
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

        // URL encode the paths for the GET request
        let encoded_project_path = urlencoding::encode(project_path);
        let encoded_workspace_folder_path = urlencoding::encode(workspace_folder_path);

        let response = server
            .get(&format!(
                "/graph/initial/{encoded_workspace_folder_path}/{encoded_project_path}"
            ))
            .await;

        // Parse the response
        let body: GraphInitialResponses = response.json();

        // Should be successful
        assert!(body.ok.is_some(), "Response should be successful");
        let success_response = body.ok.unwrap();

        // Verify project info
        assert_eq!(success_response.project_info.path, *project_path);
        assert!(!success_response.project_info.repository_name.is_empty());

        assert!(!success_response.nodes.is_empty(), "Should have nodes");

        // Verify we have expected node types from the fixtures
        let directory_nodes: Vec<_> = success_response
            .nodes
            .iter()
            .filter(|n| n.node_type == "DirectoryNode")
            .collect();
        let file_nodes: Vec<_> = success_response
            .nodes
            .iter()
            .filter(|n| n.node_type == "FileNode")
            .collect();
        // We should have at least some data (files and/or directories)
        assert!(!success_response.nodes.is_empty(), "Should have some nodes");
        assert!(
            !file_nodes.is_empty() || !directory_nodes.is_empty(),
            "Should have files or directories"
        );

        // Print some sample nodes for verification
        for (i, node) in success_response.nodes.iter().take(10).enumerate() {
            println!("  [{}] {} ({}): {}", i, node.node_type, node.id, node.label);
        }

        // Print some sample relationships
        println!("\nSample relationships:");
        for (i, rel) in success_response.relationships.iter().take(5).enumerate() {
            println!(
                "  [{}] {} -> {} ({})",
                i, rel.source, rel.target, rel.relationship_type
            );
        }

        println!("\n✅ Graph initial endpoint test with real data completed successfully!");
    }
}
