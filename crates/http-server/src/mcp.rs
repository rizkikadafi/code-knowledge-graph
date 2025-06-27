use crate::api::{
    McpRequest, McpResponse, McpBatchResponse, McpError, TextContent, ToolAnnotations, ToolDefinition,
};
use axum::{http::StatusCode, response::Json};

/// Handle individual MCP requests
pub async fn handle_mcp_request(payload: McpRequest) -> Json<McpResponse<serde_json::Value>> {
    match payload.method.as_str() {
        "initialize" => {
            let result = serde_json::json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "knowledge-graph",
                    "version": env!("CARGO_PKG_VERSION")
                }
            });
            Json(McpResponse {
                jsonrpc: "2.0".to_string(),
                id: payload.id,
                result: Some(result),
                error: None,
            })
        }
        "notifications/initialized" => {
            // Acknowledge initialization notification
            Json(McpResponse {
                jsonrpc: "2.0".to_string(),
                id: payload.id,
                result: Some(serde_json::json!({})),
                error: None,
            })
        }
        "tools/list" => {
            let tools = get_available_tools();
            let result = serde_json::json!({
                "tools": tools
            });
            Json(McpResponse {
                jsonrpc: "2.0".to_string(),
                id: payload.id,
                result: Some(result),
                error: None,
            })
        }
        "tools/call" => handle_tool_call(payload),
        _ => Json(McpResponse {
            jsonrpc: "2.0".to_string(),
            id: payload.id,
            result: None,
            error: Some(McpError {
                code: -32601,
                message: format!("Method not found: {}", payload.method),
                data: None,
            }),
        }),
    }
}

/// Handle batch MCP requests
pub async fn handle_mcp_batch(requests: Vec<McpRequest>) -> Json<McpBatchResponse> {
    let mut responses = Vec::new();
    
    for request in requests {
        let response = match request.method.as_str() {
            "initialize" => {
                let result = serde_json::json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "knowledge-graph",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                });
                McpResponse {
                    jsonrpc: "2.0".to_string(),
                    id: request.id,
                    result: Some(result),
                    error: None,
                }
            }
            "notifications/initialized" => {
                // Acknowledge initialization notification
                McpResponse {
                    jsonrpc: "2.0".to_string(),
                    id: request.id,
                    result: Some(serde_json::json!({})),
                    error: None,
                }
            }
            "tools/list" => {
                let tools = get_available_tools();
                let result = serde_json::json!({
                    "tools": tools
                });
                McpResponse {
                    jsonrpc: "2.0".to_string(),
                    id: request.id,
                    result: Some(result),
                    error: None,
                }
            }
            "tools/call" => handle_tool_call_internal(request),
            _ => McpResponse {
                jsonrpc: "2.0".to_string(),
                id: request.id,
                result: None,
                error: Some(McpError {
                    code: -32601,
                    message: format!("Method not found: {}", request.method),
                    data: None,
                }),
            },
        };
        responses.push(response);
    }
    
    Json(McpBatchResponse { responses })
}

/// Handle tool call requests
fn handle_tool_call(payload: McpRequest) -> Json<McpResponse<serde_json::Value>> {
    Json(handle_tool_call_internal(payload))
}

/// Internal tool call handler that returns McpResponse directly
fn handle_tool_call_internal(payload: McpRequest) -> McpResponse<serde_json::Value> {
    if let Some(params) = payload.params {
        if let (Some(name), Some(arguments)) = (
            params.get("name").and_then(|v| v.as_str()),
            params.get("arguments"),
        ) {
            let result = match name {
                "knowledge-graph-neighbours" => handle_neighbours_tool(arguments),
                "knowledge-graph-search" => handle_search_tool(arguments),
                "knowledge-graph-entity-details" => handle_entity_details_tool(arguments),
                "knowledge-graph-dependency-path" => handle_dependency_path_tool(arguments),
                _ => None,
            };
            
            match result {
                Some(result_value) => McpResponse {
                    jsonrpc: "2.0".to_string(),
                    id: payload.id,
                    result: Some(result_value),
                    error: None,
                },
                None => McpResponse {
                    jsonrpc: "2.0".to_string(),
                    id: payload.id,
                    result: None,
                    error: Some(McpError {
                        code: -32601,
                        message: format!("Method not found: {}", name),
                        data: None,
                    }),
                },
            }
        } else {
            McpResponse {
                jsonrpc: "2.0".to_string(),
                id: payload.id,
                result: None,
                error: Some(McpError {
                    code: -32602,
                    message: "Invalid params".to_string(),
                    data: None,
                }),
            }
        }
    } else {
        McpResponse {
            jsonrpc: "2.0".to_string(),
            id: payload.id,
            result: None,
            error: Some(McpError {
                code: -32602,
                message: "Missing params".to_string(),
                data: None,
            }),
        }
    }
}

/// Handle the knowledge-graph-neighbours tool
fn handle_neighbours_tool(arguments: &serde_json::Value) -> Option<serde_json::Value> {
    let fqn = arguments
        .get("fqn")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let max_results = arguments
        .get("max_results")
        .and_then(|v| v.as_u64())
        .unwrap_or(10) as usize;
    
    let neighbours = (1..=max_results.min(5))
        .map(|i| format!("neighbour.{}.for.{}", i, fqn))
        .collect::<Vec<_>>();
    
    Some(serde_json::json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string(&neighbours).unwrap()
        }]
    }))
}

/// Handle the knowledge-graph-search tool
fn handle_search_tool(arguments: &serde_json::Value) -> Option<serde_json::Value> {
    let query = arguments
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let entity_type = arguments
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("all");
    let max_results = arguments
        .get("max_results")
        .and_then(|v| v.as_u64())
        .unwrap_or(20) as usize;
    
    let results = (1..=max_results.min(10))
        .map(|i| format!("{}.result.{}.for.{}", entity_type, i, query))
        .collect::<Vec<_>>();
    
    Some(serde_json::json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string(&results).unwrap()
        }]
    }))
}

/// Handle the knowledge-graph-entity-details tool
fn handle_entity_details_tool(arguments: &serde_json::Value) -> Option<serde_json::Value> {
    let fqn = arguments
        .get("fqn")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    
    let details = serde_json::json!({
        "fqn": fqn,
        "type": "class",
        "properties": [
            {"name": "id", "type": "string"},
            {"name": "name", "type": "string"}
        ],
        "methods": [
            {"name": "save", "return_type": "void"},
            {"name": "delete", "return_type": "boolean"}
        ],
        "relationships": [
            {"type": "inherits_from", "target": "BaseModel"},
            {"type": "has_many", "target": "UserProfile"}
        ]
    });
    
    Some(serde_json::json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string(&details).unwrap()
        }]
    }))
}

/// Handle the knowledge-graph-dependency-path tool
fn handle_dependency_path_tool(arguments: &serde_json::Value) -> Option<serde_json::Value> {
    let source = arguments
        .get("source")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let target = arguments
        .get("target")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let max_path_length = arguments
        .get("max_path_length")
        .and_then(|v| v.as_u64())
        .unwrap_or(5) as usize;
    
    let path = (1..=max_path_length.min(3))
        .map(|i| format!("intermediate.node.{}", i))
        .collect::<Vec<_>>();
    let full_path = vec![source.to_string()]
        .into_iter()
        .chain(path.into_iter())
        .chain(vec![target.to_string()])
        .collect::<Vec<_>>();
    
    Some(serde_json::json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string(&full_path).unwrap()
        }]
    }))
}

/// Get the list of available tools
pub fn get_available_tools() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "knowledge-graph-neighbours".to_string(),
            description: "Get neighbouring entities for a fully qualified name (FQN) in the knowledge graph. Returns related classes, functions, and dependencies.".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "fqn": { 
                        "type": "string",
                        "description": "The fully qualified name to find neighbours for (e.g., 'com.example.User')"
                    },
                    "max_results": {
                        "type": "integer",
                        "description": "Maximum number of neighbours to return",
                        "default": 10
                    }
                },
                "required": ["fqn"]
            }),
            annotations: ToolAnnotations {
                title: "Knowledge Graph Neighbours".to_string(),
                read_only_hint: true,
                open_world_hint: false,
            },
        },
        ToolDefinition {
            name: "knowledge-graph-search".to_string(),
            description: "Search the knowledge graph for entities matching the query. Supports semantic search across classes, functions, and documentation.".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { 
                        "type": "string",
                        "description": "The search query to find matching entities"
                    },
                    "type": {
                        "type": "string",
                        "description": "Filter by entity type (class, function, variable, etc.)",
                        "enum": ["class", "function", "variable", "all"]
                    },
                    "max_results": {
                        "type": "integer",
                        "description": "Maximum number of results to return",
                        "default": 20
                    }
                },
                "required": ["query"]
            }),
            annotations: ToolAnnotations {
                title: "Knowledge Graph Search".to_string(),
                read_only_hint: true,
                open_world_hint: false,
            },
        },
        ToolDefinition {
            name: "knowledge-graph-entity-details".to_string(),
            description: "Get detailed information about a specific entity in the knowledge graph, including its properties, methods, and relationships.".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "fqn": { 
                        "type": "string",
                        "description": "The fully qualified name of the entity"
                    }
                },
                "required": ["fqn"]
            }),
            annotations: ToolAnnotations {
                title: "Entity Details".to_string(),
                read_only_hint: true,
                open_world_hint: false,
            },
        },
        ToolDefinition {
            name: "knowledge-graph-dependency-path".to_string(),
            description: "Find the dependency path between two entities in the knowledge graph, showing how they are connected through intermediate entities.".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "source": { 
                        "type": "string",
                        "description": "The source entity's fully qualified name"
                    },
                    "target": { 
                        "type": "string",
                        "description": "The target entity's fully qualified name"
                    },
                    "max_path_length": {
                        "type": "integer",
                        "description": "Maximum path length to search",
                        "default": 5
                    }
                },
                "required": ["source", "target"]
            }),
            annotations: ToolAnnotations {
                title: "Dependency Path".to_string(),
                read_only_hint: true,
                open_world_hint: false,
            },
        },
    ]
} 