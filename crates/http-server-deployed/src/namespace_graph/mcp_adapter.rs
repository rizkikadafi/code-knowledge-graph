use crate::gitlab_client::GitLabClient;
use crate::namespace_graph::{
    querying::QueryingService,
    tools::{
        AggFunction, Aggregation, Direction, Filter, FilterValue, GraphToolCall, NodeLabel,
        NodeSelector, OrderBy, OrderDirection, PathConfig, PathType, PropertyFilter, QueryType,
        RelationshipSelector, RelationshipType, ToolRegistry,
    },
};
use anyhow::Result;
use mcp::ProjectToolsService;
use rmcp::model::{object, CallToolResult, Content, Tool as McpTool};
use serde_json::Value as JsonValue;
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use tracing::{debug, info};

/// MCP adapter that exposes namespace graph tools via MCP protocol
pub struct NamespaceGraphMcpAdapter {
    querying_service: Arc<Mutex<QueryingService>>,
    current_path: Arc<RwLock<PathBuf>>,
    gitlab_client: Option<GitLabClient>,
    project_tools: Option<Arc<dyn ProjectToolsService>>,
}

impl NamespaceGraphMcpAdapter {
    pub fn new(
        querying_service: Arc<Mutex<QueryingService>>,
        namespace_graph_path: Arc<RwLock<PathBuf>>,
        gitlab_client: Option<GitLabClient>,
        project_tools: Option<Arc<dyn ProjectToolsService>>,
    ) -> Self {
        info!("Initializing NamespaceGraphMcpAdapter");
        Self {
            querying_service,
            current_path: namespace_graph_path,
            gitlab_client,
            project_tools,
        }
    }

    /// Get MCP tool definitions for all namespace graph tools and project-level tools
    pub fn get_mcp_tools(&self) -> Vec<McpTool> {
        let mut tools: Vec<McpTool> = ToolRegistry::get_all_tools()
            .into_iter()
            .map(|tool_def| {
                debug!("Registering namespace graph MCP tool: {}", tool_def.name);
                McpTool {
                    name: Cow::Owned(tool_def.name.clone()),
                    title: Some(tool_def.name),
                    icons: None,
                    description: Some(Cow::Owned(tool_def.description)),
                    input_schema: Arc::new(object(tool_def.parameters)),
                    output_schema: None,
                    annotations: None,
                }
            })
            .collect();

        // Add project-level tools if available
        if let Some(project_tools_service) = &self.project_tools {
            let project_tools = project_tools_service.get_available_tools();
            debug!("Adding {} project-level MCP tools", project_tools.len());
            tools.extend(project_tools);
        }

        tools
    }

    /// Execute a tool call via MCP interface
    pub async fn call_tool(
        &self,
        tool_name: &str,
        arguments: JsonValue,
    ) -> Result<CallToolResult, String> {
        debug!("MCP tool call: {} with args: {:?}", tool_name, arguments);

        // Check if this is a project-level tool (starts with "project_")
        if tool_name.starts_with("project_") {
            if let Some(project_tools) = &self.project_tools {
                debug!("Delegating to project-level tool: {}", tool_name);
                let params = if let JsonValue::Object(map) = arguments {
                    map
                } else {
                    serde_json::Map::new()
                };
                return project_tools
                    .call_tool(tool_name, params)
                    .await
                    .map_err(|e| format!("Project tool call failed: {}", e.message));
            } else {
                return Err(format!(
                    "Project-level tool '{}' not available (project tools not configured)",
                    tool_name
                ));
            }
        }

        // Resolve latest database path (handles versioned files)
        let base_path = self
            .current_path
            .read()
            .map(|p| p.clone())
            .map_err(|e| format!("Failed to read namespace graph path: {e}"))?;

        let actual_db_path = base_path;
        if !Path::new(&actual_db_path).exists() {
            return Err(format!(
                "Namespace graph database does not exist at {}",
                actual_db_path.display()
            )
            .into());
        }
        debug!("Using database path: {}", actual_db_path.display());

        // Handle view_merge_request_diffs separately (uses GitLabClient, not database)
        if tool_name == "view_merge_request_diffs" {
            return self.handle_view_merge_request_diffs(arguments).await;
        }

        // Handle get_repository_files separately (uses GitLabClient, not database)
        if tool_name == "get_repository_files" {
            return self.handle_get_repository_files(arguments).await;
        }

        // Handle schema introspection separately (doesn't need GraphToolCall)
        if tool_name == "get_graph_schema" {
            return self.handle_schema_introspection(actual_db_path).await;
        }

        // Handle explore_neighborhood with custom two-query implementation
        if tool_name == "explore_neighborhood" {
            return self
                .handle_explore_neighborhood(actual_db_path, arguments)
                .await;
        }

        // Parse tool-specific arguments into GraphToolCall
        let tool_call = self
            .parse_tool_arguments(tool_name, arguments)
            .map_err(|e| format!("Failed to parse arguments: {}", e))?;

        // Execute via QueryingService
        let mut service = self
            .querying_service
            .lock()
            .map_err(|e| format!("Failed to lock service: {}", e))?;

        let response = service
            .execute_tool_call(actual_db_path, &tool_call)
            .map_err(|e| format!("Query execution failed: {}", e))?;

        // Convert response to MCP format - only return raw results + cypher
        let simplified_response = serde_json::json!({
            "cypher": response.cypher,
            "results": response.rows,
        });

        let response_text = serde_json::to_string_pretty(&simplified_response)
            .map_err(|e| format!("Failed to serialize response: {}", e))?;

        Ok(CallToolResult::success(vec![Content::text(response_text)]))
    }

    /// Handle schema introspection separately
    async fn handle_schema_introspection(
        &self,
        db_path: PathBuf,
    ) -> Result<CallToolResult, String> {
        let service = self
            .querying_service
            .lock()
            .map_err(|e| format!("Failed to lock service: {}", e))?;

        let schema = service
            .get_schema(db_path.clone())
            .map_err(|e| format!("Schema introspection failed: {}", e))?;

        let schema_text = serde_json::to_string_pretty(&schema)
            .map_err(|e| format!("Failed to serialize schema: {}", e))?;

        Ok(CallToolResult::success(vec![Content::text(schema_text)]))
    }

    /// Handle explore_neighborhood with custom two-query implementation
    async fn handle_explore_neighborhood(
        &self,
        db_path: PathBuf,
        args: JsonValue,
    ) -> Result<CallToolResult, String> {
        let start_node = args
            .get("start_node")
            .ok_or("Missing required field: start_node")?;

        let label = start_node
            .get("label")
            .and_then(|v| v.as_str())
            .ok_or("start_node missing label")?;

        let node_id = start_node
            .get("node_id")
            .and_then(|v| v.as_i64())
            .ok_or("start_node missing node_id")?;

        let max_hops = args
            .get("max_hops")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or(2)
            .min(3);

        let limit = args
            .get("limit")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or(30)
            .min(100);

        let id_property = self.get_id_property_for_label(label);
        let node_label = self.parse_node_label(label)?;
        let label_str = node_label.as_str();

        let incoming_query = if max_hops == 1 {
            format!(
                "MATCH (dst)-[r]->(src:{}) WHERE src.{} = {} RETURN r AS r, dst AS dst LIMIT {}",
                label_str, id_property, node_id, limit
            )
        } else {
            format!(
                "MATCH (dst)-[r*1..{}]->(src:{}) WHERE src.{} = {} RETURN r AS r, dst AS dst LIMIT {}",
                max_hops, label_str, id_property, node_id, limit
            )
        };

        let outgoing_query = if max_hops == 1 {
            format!(
                "MATCH (src:{})-[r]->(dst) WHERE src.{} = {} RETURN r AS r, dst AS dst LIMIT {}",
                label_str, id_property, node_id, limit
            )
        } else {
            format!(
                "MATCH (src:{})-[r*1..{}]->(dst) WHERE src.{} = {} RETURN r AS r, dst AS dst LIMIT {}",
                label_str, max_hops, id_property, node_id, limit
            )
        };

        debug!("Neighborhood incoming: {}", incoming_query);
        debug!("Neighborhood outgoing: {}", outgoing_query);

        let service = self
            .querying_service
            .lock()
            .map_err(|e| format!("Failed to lock service: {}", e))?;

        let mut nodes_map: HashMap<String, serde_json::Value> = HashMap::new();
        let mut relationships: Vec<serde_json::Value> = Vec::new();

        for cypher in [incoming_query.clone(), outgoing_query.clone()] {
            let response = service
                .execute_cypher(db_path.clone(), &cypher, None)
                .map_err(|e| format!("Neighborhood query failed: {}", e))?;

            for row in response.rows {
                if let Some(rel_value) = row.get("r") {
                    let normalized_rel = Self::normalize_graph_json_value(rel_value.clone());
                    if !normalized_rel.is_null() {
                        relationships.push(normalized_rel);
                    }
                }

                if let Some(node_value) = row.get("dst") {
                    let normalized_node = Self::normalize_graph_json_value(node_value.clone());
                    if let Some(key) = Self::extract_node_key(&normalized_node) {
                        nodes_map.entry(key).or_insert(normalized_node);
                    }
                }
            }
        }

        let nodes: Vec<_> = nodes_map.into_values().collect();

        let result = serde_json::json!({
            "cypher": format!("{}\nUNION\n{}", incoming_query, outgoing_query),
            "nodes": nodes,
            "relationships": relationships,
            "node_count": nodes.len(),
            "relationship_count": relationships.len(),
        });

        let response_text = serde_json::to_string_pretty(&result)
            .map_err(|e| format!("Failed to serialize response: {}", e))?;

        Ok(CallToolResult::success(vec![Content::text(response_text)]))
    }

    fn normalize_key(key: &str) -> String {
        match key {
            "_ID" => "_id".to_string(),
            "_LABEL" => "_label".to_string(),
            "_SRC" => "_src".to_string(),
            "_DST" => "_dst".to_string(),
            "_NODES" => "_nodes".to_string(),
            "_RELS" => "_rels".to_string(),
            other => other.to_string(),
        }
    }

    fn normalize_graph_json_value(value: serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Object(map) => {
                let mut normalized = serde_json::Map::with_capacity(map.len());
                for (key, val) in map {
                    let normalized_value = Self::normalize_graph_json_value(val);
                    if normalized_value.is_null() {
                        continue;
                    }
                    normalized.insert(Self::normalize_key(&key), normalized_value);
                }
                serde_json::Value::Object(normalized)
            }
            serde_json::Value::Array(items) => serde_json::Value::Array(
                items
                    .into_iter()
                    .map(Self::normalize_graph_json_value)
                    .filter(|v| !v.is_null())
                    .collect(),
            ),
            other => other,
        }
    }

    fn extract_node_key(node: &serde_json::Value) -> Option<String> {
        if let serde_json::Value::Object(map) = node {
            if let Some(id_value) = map
                .get("_id")
                .or_else(|| map.get("id"))
                .or_else(|| map.get("node_id"))
            {
                return match id_value {
                    serde_json::Value::String(s) => Some(s.clone()),
                    serde_json::Value::Number(num) => Some(num.to_string()),
                    serde_json::Value::Bool(b) => Some(b.to_string()),
                    other => Some(other.to_string()),
                };
            }
        }
        None
    }

    /// Handle view_merge_request_diffs tool
    async fn handle_view_merge_request_diffs(
        &self,
        args: JsonValue,
    ) -> Result<CallToolResult, String> {
        // Check if GitLabClient is available
        let gitlab_client = self
            .gitlab_client
            .as_ref()
            .ok_or("GitLab client not available. Make sure GITLAB_BASE_URL and GITLAB_SHELL_SECRET are configured.")?;

        // Parse the projects array
        let projects = args
            .get("projects")
            .and_then(|v| v.as_array())
            .ok_or("Missing required field: projects")?;

        // Convert to format expected by GitLabClient
        let mut requests = Vec::new();
        for project in projects {
            let project_path = project
                .get("project_path")
                .and_then(|v| v.as_str())
                .ok_or("Project missing project_path")?;

            let mr_iids = project
                .get("merge_request_iids")
                .and_then(|v| v.as_array())
                .ok_or("Project missing merge_request_iids")?
                .iter()
                .filter_map(|v| v.as_i64())
                .collect::<Vec<_>>();

            if mr_iids.is_empty() {
                continue; // Skip projects with no valid MR IIDs
            }

            requests.push((project_path.to_string(), mr_iids));
        }

        if requests.is_empty() {
            return Err("No valid projects with merge request IIDs provided".to_string());
        }

        info!(
            total_projects = requests.len(),
            "Fetching merge request diffs via GitLab API"
        );

        // Call GitLabClient to fetch diffs
        let results = gitlab_client
            .get_merge_request_diffs(requests)
            .await
            .map_err(|e| format!("Failed to fetch merge request diffs: {}", e))?;

        // Serialize results
        let response_text = serde_json::to_string_pretty(&results)
            .map_err(|e| format!("Failed to serialize response: {}", e))?;

        Ok(CallToolResult::success(vec![Content::text(response_text)]))
    }

    /// Handle get_repository_files tool
    async fn handle_get_repository_files(&self, args: JsonValue) -> Result<CallToolResult, String> {
        // Check if GitLabClient is available
        let gitlab_client = self
            .gitlab_client
            .as_ref()
            .ok_or("GitLab client not available. Make sure GITLAB_BASE_URL and GITLAB_SHELL_SECRET are configured.")?;

        // Parse the projects array
        let projects = args
            .get("projects")
            .and_then(|v| v.as_array())
            .ok_or("Missing required field: projects")?;

        // Convert to format expected by GitLabClient
        let mut requests = Vec::new();
        for project in projects {
            let project_path = project
                .get("project_path")
                .and_then(|v| v.as_str())
                .ok_or("Project missing project_path")?;

            let file_paths = project
                .get("file_paths")
                .and_then(|v| v.as_array())
                .ok_or("Project missing file_paths")?
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect::<Vec<_>>();

            if file_paths.is_empty() {
                continue; // Skip projects with no valid file paths
            }

            let ref_name = project
                .get("ref")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            requests.push((project_path.to_string(), file_paths, ref_name));
        }

        if requests.is_empty() {
            return Err("No valid projects with file paths provided".to_string());
        }

        info!(
            total_projects = requests.len(),
            "Fetching repository files via GitLab API"
        );

        // Call GitLabClient to fetch files
        let results = gitlab_client
            .get_repository_files(requests)
            .await
            .map_err(|e| format!("Failed to fetch repository files: {}", e))?;

        // Serialize results
        let response_text = serde_json::to_string_pretty(&results)
            .map_err(|e| format!("Failed to serialize response: {}", e))?;

        Ok(CallToolResult::success(vec![Content::text(response_text)]))
    }

    fn get_id_property_for_label(&self, label: &str) -> &str {
        match label {
            "gl_group" => "group_id",
            _ => "id",
        }
    }

    /// Parse tool arguments into GraphToolCall
    fn parse_tool_arguments(
        &self,
        tool_name: &str,
        args: JsonValue,
    ) -> Result<GraphToolCall, String> {
        match tool_name {
            "find_nodes" => self.parse_find_nodes(args),
            "traverse_relationships" => self.parse_traverse_relationships(args),
            "explore_neighborhood" => self.parse_explore_neighborhood(args),
            "find_paths" => self.parse_find_paths(args),
            "aggregate_nodes" => self.parse_aggregate_nodes(args),
            _ => Err(format!("Unknown tool: {}", tool_name)),
        }
    }

    /// Parse find_nodes tool arguments
    fn parse_find_nodes(&self, args: JsonValue) -> Result<GraphToolCall, String> {
        let node_label = args
            .get("node_label")
            .and_then(|v| v.as_str())
            .ok_or("Missing required field: node_label")?;

        let label = self.parse_node_label(node_label)?;

        let mut filters = HashMap::new();
        if let Some(prop_filters) = args.get("property_filters") {
            filters = self.parse_filters(prop_filters)?;
        }

        let node_ids = args
            .get("node_ids")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_i64()).collect::<Vec<_>>());

        let limit = args.get("limit").and_then(|v| v.as_u64()).map(|v| v as u32);

        let order_by = args
            .get("order_by")
            .and_then(|v| self.parse_order_by(v).ok());

        Ok(GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![NodeSelector {
                id: "n".to_string(),
                label: Some(label),
                filters,
                node_ids,
                id_range: None,
                id_property: None,
            }],
            relationships: vec![],
            aggregations: vec![],
            path: None,
            limit,
            order_by,
        })
    }

    /// Parse traverse_relationships tool arguments
    fn parse_traverse_relationships(&self, args: JsonValue) -> Result<GraphToolCall, String> {
        let from_nodes = args
            .get("from_nodes")
            .ok_or("Missing required field: from_nodes")?;

        let relationships = args
            .get("relationships")
            .and_then(|v| v.as_array())
            .ok_or("Missing required field: relationships")?;

        // Parse from nodes
        let from_label = from_nodes
            .get("label")
            .and_then(|v| v.as_str())
            .ok_or("from_nodes missing label")?;

        let from_node_label = self.parse_node_label(from_label)?;

        let from_node_ids = from_nodes
            .get("node_ids")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_i64()).collect::<Vec<_>>());

        let from_filters = from_nodes
            .get("property_filters")
            .map(|v| self.parse_filters(v))
            .transpose()?
            .unwrap_or_default();

        // Parse to nodes (optional)
        let to_nodes = args.get("to_nodes");
        let to_node_label = to_nodes
            .and_then(|n| n.get("label"))
            .and_then(|v| v.as_str())
            .map(|l| self.parse_node_label(l))
            .transpose()?;

        let to_filters = to_nodes
            .and_then(|n| n.get("property_filters"))
            .map(|v| self.parse_filters(v))
            .transpose()?
            .unwrap_or_default();

        // Parse relationships - create intermediate nodes for multi-hop traversals
        let num_rels = relationships.len();
        if num_rels == 0 {
            return Err("At least one relationship required".to_string());
        }

        // Detect if this should be a fan-out pattern:
        // If ALL relationships are 1-hop, treat as fan-out (all relationships from same source node)
        let is_fan_out = num_rels > 1
            && relationships.iter().all(|r| {
                let max_hops = r.get("max_hops").and_then(|v| v.as_u64()).unwrap_or(1);
                max_hops == 1
            });

        // Build nodes based on pattern type
        let mut nodes = vec![NodeSelector {
            id: "from".to_string(),
            label: Some(from_node_label),
            filters: from_filters,
            node_ids: from_node_ids,
            id_range: None,
            id_property: None,
        }];

        // Build relationship selectors
        let mut rel_selectors = Vec::new();

        if is_fan_out {
            // Fan-out pattern: all relationships from "from" node to different targets
            for (i, rel_json) in relationships.iter().enumerate() {
                let from_id = "from".to_string(); // All start from same node
                let to_id = format!("to_{}", i); // Each goes to different target

                // Add target node for this relationship
                nodes.push(NodeSelector {
                    id: to_id.clone(),
                    label: to_node_label.clone(),
                    filters: to_filters.clone(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                });

                let rel_type = rel_json
                    .get("type")
                    .and_then(|v| v.as_str())
                    .ok_or("relationship missing type")?;

                let direction = rel_json
                    .get("direction")
                    .and_then(|v| v.as_str())
                    .unwrap_or("outgoing");

                let min_hops = rel_json
                    .get("min_hops")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32)
                    .unwrap_or(1);

                let max_hops = rel_json
                    .get("max_hops")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32)
                    .unwrap_or(1);

                rel_selectors.push(RelationshipSelector {
                    rel_type: if rel_type == "*" {
                        RelationshipType::Wildcard
                    } else {
                        RelationshipType::Single(rel_type.to_string())
                    },
                    from: from_id,
                    to: to_id,
                    min_hops,
                    max_hops,
                    direction: match direction {
                        "incoming" => Direction::Incoming,
                        "both" => Direction::Both,
                        _ => Direction::Outgoing,
                    },
                    filters: HashMap::new(),
                });
            }
        } else {
            // Chain pattern: relationships form a sequential path
            for (i, rel_json) in relationships.iter().enumerate() {
                let from_id = if i == 0 {
                    "from".to_string()
                } else {
                    format!("n{}", i)
                };

                let to_id = if i == num_rels - 1 {
                    "to".to_string()
                } else {
                    format!("n{}", i + 1)
                };

                // Add intermediate nodes (they don't exist yet in the nodes vector)
                // For the first relationship, "from" already exists
                // For the last relationship, we need to add "to" node
                // For middle relationships, we need to add intermediate nodes
                if i > 0 && i < num_rels {
                    // Add intermediate node (no label, will be inferred)
                    nodes.push(NodeSelector {
                        id: from_id.clone(),
                        label: None,
                        filters: HashMap::new(),
                        node_ids: None,
                        id_range: None,
                        id_property: None,
                    });
                }

                // Add the final "to" node on the last relationship
                if i == num_rels - 1 {
                    nodes.push(NodeSelector {
                        id: "to".to_string(),
                        label: to_node_label.clone(),
                        filters: to_filters.clone(),
                        node_ids: None,
                        id_range: None,
                        id_property: None,
                    });
                }

                let rel_type = rel_json
                    .get("type")
                    .and_then(|v| v.as_str())
                    .ok_or("relationship missing type")?;

                let direction = rel_json
                    .get("direction")
                    .and_then(|v| v.as_str())
                    .unwrap_or("outgoing");

                let min_hops = rel_json
                    .get("min_hops")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32)
                    .unwrap_or(1);

                let max_hops = rel_json
                    .get("max_hops")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32)
                    .unwrap_or(1);

                rel_selectors.push(RelationshipSelector {
                    rel_type: if rel_type == "*" {
                        RelationshipType::Wildcard
                    } else {
                        RelationshipType::Single(rel_type.to_string())
                    },
                    from: from_id,
                    to: to_id,
                    min_hops,
                    max_hops,
                    direction: match direction {
                        "incoming" => Direction::Incoming,
                        "both" => Direction::Both,
                        _ => Direction::Outgoing,
                    },
                    filters: HashMap::new(),
                });
            }
        }

        let limit = args.get("limit").and_then(|v| v.as_u64()).map(|v| v as u32);

        Ok(GraphToolCall {
            query_type: QueryType::Traversal,
            nodes,
            relationships: rel_selectors,
            aggregations: vec![],
            path: None,
            limit,
            order_by: None,
        })
    }

    /// Parse explore_neighborhood tool arguments
    fn parse_explore_neighborhood(&self, args: JsonValue) -> Result<GraphToolCall, String> {
        let start_node = args
            .get("start_node")
            .ok_or("Missing required field: start_node")?;

        let label = start_node
            .get("label")
            .and_then(|v| v.as_str())
            .ok_or("start_node missing label")?;

        let node_id = start_node
            .get("node_id")
            .and_then(|v| v.as_i64())
            .ok_or("start_node missing node_id")?;

        let max_hops = args
            .get("max_hops")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or(2);

        let node_label = self.parse_node_label(label)?;

        Ok(GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "start".to_string(),
                    label: Some(node_label),
                    filters: HashMap::new(),
                    node_ids: Some(vec![node_id]),
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "related".to_string(),
                    label: None,
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![RelationshipSelector {
                rel_type: RelationshipType::Wildcard,
                from: "start".to_string(),
                to: "related".to_string(),
                min_hops: 1,
                max_hops,
                direction: Direction::Both,
                filters: HashMap::new(),
            }],
            aggregations: vec![],
            path: None,
            limit: Some(30),
            order_by: None,
        })
    }

    /// Parse find_paths tool arguments
    fn parse_find_paths(&self, args: JsonValue) -> Result<GraphToolCall, String> {
        let from_node = args
            .get("from_node")
            .ok_or("Missing required field: from_node")?;
        let to_node = args
            .get("to_node")
            .ok_or("Missing required field: to_node")?;

        let from_label = self.parse_node_label(
            from_node
                .get("label")
                .and_then(|v| v.as_str())
                .ok_or("from_node missing label")?,
        )?;
        let from_id = from_node
            .get("node_id")
            .and_then(|v| v.as_i64())
            .ok_or("from_node missing node_id")?;

        let to_label = self.parse_node_label(
            to_node
                .get("label")
                .and_then(|v| v.as_str())
                .ok_or("to_node missing label")?,
        )?;
        let to_id = to_node
            .get("node_id")
            .and_then(|v| v.as_i64())
            .ok_or("to_node missing node_id")?;

        let max_depth = args
            .get("max_depth")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or(3);

        let rel_types = args
            .get("relationship_types")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.to_string())
                    .collect()
            });

        Ok(GraphToolCall {
            query_type: QueryType::PathFinding,
            nodes: vec![
                NodeSelector {
                    id: "from".to_string(),
                    label: Some(from_label),
                    filters: HashMap::new(),
                    node_ids: Some(vec![from_id]),
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "to".to_string(),
                    label: Some(to_label),
                    filters: HashMap::new(),
                    node_ids: Some(vec![to_id]),
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![],
            path: Some(PathConfig {
                path_type: PathType::Shortest,
                from: "from".to_string(),
                to: "to".to_string(),
                max_depth,
                rel_types,
            }),
            limit: None,
            order_by: None,
        })
    }

    /// Parse aggregate_nodes tool arguments
    fn parse_aggregate_nodes(&self, args: JsonValue) -> Result<GraphToolCall, String> {
        let node_label = args
            .get("node_label")
            .and_then(|v| v.as_str())
            .ok_or("Missing required field: node_label")?;

        let label = self.parse_node_label(node_label)?;

        let filters = args
            .get("property_filters")
            .map(|v| self.parse_filters(v))
            .transpose()?
            .unwrap_or_default();

        let aggregations_arr = args
            .get("aggregations")
            .and_then(|v| v.as_array())
            .ok_or("Missing required field: aggregations")?;

        // Parse group_by if present to determine if we have grouping
        let group_by = args.get("group_by");
        let has_group_by = group_by.is_some();

        let aggregations = aggregations_arr
            .iter()
            .map(|agg| self.parse_aggregation(agg, has_group_by))
            .collect::<Result<Vec<_>, _>>()?;

        let mut nodes = vec![NodeSelector {
            id: "n".to_string(),
            label: Some(label),
            filters,
            node_ids: None,
            id_range: None,
            id_property: None,
        }];

        let mut relationships = vec![];

        if let Some(group_by_obj) = group_by {
            // We have a group_by relationship
            if let Some(rel_type) = group_by_obj.get("relationship").and_then(|v| v.as_str()) {
                if let Some(target_label) =
                    group_by_obj.get("target_label").and_then(|v| v.as_str())
                {
                    let target_node_label = self.parse_node_label(target_label)?;

                    nodes.push(NodeSelector {
                        id: "group".to_string(),
                        label: Some(target_node_label),
                        filters: HashMap::new(),
                        node_ids: None,
                        id_range: None,
                        id_property: None,
                    });

                    relationships.push(RelationshipSelector {
                        rel_type: RelationshipType::Single(rel_type.to_string()),
                        from: "n".to_string(),
                        to: "group".to_string(),
                        min_hops: 1,
                        max_hops: 1,
                        direction: Direction::Outgoing,
                        filters: HashMap::new(),
                    });
                }
            }
        }

        Ok(GraphToolCall {
            query_type: QueryType::Aggregation,
            nodes,
            relationships,
            aggregations,
            path: None,
            limit: args.get("limit").and_then(|v| v.as_u64()).map(|v| v as u32),
            order_by: None,
        })
    }

    // Helper functions

    fn parse_node_label(&self, label: &str) -> Result<NodeLabel, String> {
        NodeLabel::from_str(label).ok_or_else(|| {
            format!(
                "Unknown node label: {}. Available labels: gl_group, gl_project, gl_branch, gl_user, gl_issue, gl_issue_description, gl_issue_note, gl_mr, gl_mr_description, gl_mr_note, gl_epic, gl_epic_description, gl_ci_pipeline, gl_ci_stage, gl_ci_job, gl_ci_pipeline_variable, gl_ci_runner, gl_ci_runner_machine, gl_vulnerability, gl_vulnerability_finding, gl_vulnerability_scanner, gl_vulnerability_identifier, gl_vulnerability_feedback",
                label
            )
        })
    }

    fn parse_filters(&self, filters_json: &JsonValue) -> Result<HashMap<String, Filter>, String> {
        let mut filters = HashMap::new();

        if let Some(obj) = filters_json.as_object() {
            for (key, value) in obj {
                let filter = self.parse_filter_value(value)?;
                filters.insert(key.clone(), filter);
            }
        }

        Ok(filters)
    }

    fn parse_filter_value(&self, value: &JsonValue) -> Result<Filter, String> {
        // Check if it's an advanced filter (has "op" field)
        if let Some(obj) = value.as_object() {
            if let Some(op) = obj.get("op").and_then(|v| v.as_str()) {
                // Advanced filter
                // For unary operators (is_null, is_not_null), value field is optional
                let val = if op == "is_null" || op == "is_not_null" {
                    obj.get("value").unwrap_or(&JsonValue::Null)
                } else {
                    obj.get("value").ok_or("Advanced filter missing value")?
                };
                return self.parse_advanced_filter(op, val);
            }
        }

        // Simple filter
        let filter_val = self.parse_simple_value(value)?;
        Ok(Filter::Simple(filter_val))
    }

    fn parse_advanced_filter(&self, op: &str, value: &JsonValue) -> Result<Filter, String> {
        let prop_filter = match op {
            // Unary operators that don't need a value
            "is_null" => PropertyFilter::IsNull,
            "is_not_null" => PropertyFilter::IsNotNull,
            // Binary operators that need a value
            "eq" => PropertyFilter::Eq(self.parse_simple_value(value)?),
            "gt" => PropertyFilter::Gt(self.parse_simple_value(value)?),
            "lt" => PropertyFilter::Lt(self.parse_simple_value(value)?),
            "gte" => PropertyFilter::Gte(self.parse_simple_value(value)?),
            "lte" => PropertyFilter::Lte(self.parse_simple_value(value)?),
            "in" => {
                let arr = value.as_array().ok_or("in operator expects array")?;
                let vals = arr
                    .iter()
                    .map(|v| self.parse_simple_value(v))
                    .collect::<Result<Vec<_>, _>>()?;
                PropertyFilter::In(vals)
            }
            "contains" => PropertyFilter::Contains(
                value
                    .as_str()
                    .ok_or("contains operator expects string")?
                    .to_string(),
            ),
            "starts_with" => PropertyFilter::StartsWith(
                value
                    .as_str()
                    .ok_or("starts_with operator expects string")?
                    .to_string(),
            ),
            "ends_with" => PropertyFilter::EndsWith(
                value
                    .as_str()
                    .ok_or("ends_with operator expects string")?
                    .to_string(),
            ),
            _ => return Err(format!("Unknown filter operator: {}", op)),
        };

        Ok(Filter::Advanced(prop_filter))
    }

    fn parse_simple_value(&self, value: &JsonValue) -> Result<FilterValue, String> {
        match value {
            JsonValue::String(s) => Ok(FilterValue::String(s.clone())),
            JsonValue::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Ok(FilterValue::Int64(i))
                } else {
                    Err("Number must be i64".to_string())
                }
            }
            JsonValue::Bool(b) => Ok(FilterValue::Boolean(*b)),
            JsonValue::Array(arr) => {
                let vals = arr
                    .iter()
                    .map(|v| self.parse_simple_value(v))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(FilterValue::List(vals))
            }
            _ => Err(format!("Unsupported value type: {:?}", value)),
        }
    }

    fn parse_aggregation(
        &self,
        agg_json: &JsonValue,
        has_group_by: bool,
    ) -> Result<Aggregation, String> {
        let function = agg_json
            .get("function")
            .and_then(|v| v.as_str())
            .ok_or("aggregation missing function")?;

        let agg_func = match function {
            "count" => AggFunction::Count,
            "sum" => AggFunction::Sum,
            "avg" => AggFunction::Avg,
            "min" => AggFunction::Min,
            "max" => AggFunction::Max,
            "collect" => AggFunction::Collect,
            _ => return Err(format!("Unknown aggregation function: {}", function)),
        };

        let property = agg_json
            .get("property")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        Ok(Aggregation {
            function: agg_func,
            target: Some("n".to_string()),
            group_by: if has_group_by {
                Some("group".to_string())
            } else {
                None
            },
            property,
        })
    }

    fn parse_order_by(&self, order_json: &JsonValue) -> Result<OrderBy, String> {
        let property = order_json
            .get("property")
            .and_then(|v| v.as_str())
            .ok_or("order_by missing property")?;

        let direction = order_json
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("asc");

        Ok(OrderBy {
            node: "n".to_string(),
            property: property.to_string(),
            direction: if direction == "desc" {
                OrderDirection::DESC
            } else {
                OrderDirection::ASC
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::namespace_graph::querying::QueryingService;
    use database::{
        kuzu::database::KuzuDatabase, querying::service::DatabaseQueryingService as DbQueryService,
    };
    use std::sync::{Arc, RwLock};
    use tempfile::tempdir;

    fn create_test_adapter() -> NamespaceGraphMcpAdapter {
        let dir = tempdir().unwrap();
        let db_path = Arc::new(RwLock::new(dir.path().join("test.db")));

        // Create KuzuDatabase
        let kuzu_db = Arc::new(KuzuDatabase::new());
        let db_service = Box::new(DbQueryService::new(kuzu_db));
        let querying_service = Arc::new(Mutex::new(QueryingService::new(db_service)));

        NamespaceGraphMcpAdapter::new(querying_service, db_path, None, None)
    }

    #[test]
    fn test_chain_pattern_creates_intermediate_nodes() {
        let adapter = create_test_adapter();

        // Create a chain pattern with 3 relationships:
        // from -> n1 -> n2 -> to
        // This should create 4 nodes total:
        // 1. from node (created first)
        // 2. n1 (intermediate)
        // 3. n2 (intermediate)
        // 4. to node (final)
        let args = serde_json::json!({
            "from_nodes": {
                "label": "gl_issue",
                "node_ids": [1]
            },
            "to_nodes": {
                "label": "gl_project"
            },
            "relationships": [
                {"type": "BLOCKS", "max_hops": 2},  // Multi-hop (chain pattern)
                {"type": "RELATES_TO", "max_hops": 2},  // Multi-hop (chain pattern)
                {"type": "BELONGS_TO", "max_hops": 1}  // Final hop (chain pattern)
            ]
        });

        let result = adapter.parse_traverse_relationships(args);
        assert!(result.is_ok(), "Expected successful parsing");

        let tool_call = result.unwrap();

        // Should have 4 nodes: from + n1 + n2 + to
        assert_eq!(
            tool_call.nodes.len(),
            4,
            "Chain pattern with 3 relationships should create 4 nodes (from, n1, n2, to)"
        );

        // Verify node IDs are correct
        assert_eq!(tool_call.nodes[0].id, "from");
        assert_eq!(tool_call.nodes[1].id, "n1");
        assert_eq!(tool_call.nodes[2].id, "n2");
        assert_eq!(tool_call.nodes[3].id, "to");

        // Verify relationships are correct
        assert_eq!(tool_call.relationships.len(), 3);
        assert_eq!(tool_call.relationships[0].from, "from");
        assert_eq!(tool_call.relationships[0].to, "n1");
        assert_eq!(tool_call.relationships[1].from, "n1");
        assert_eq!(tool_call.relationships[1].to, "n2");
        assert_eq!(tool_call.relationships[2].from, "n2");
        assert_eq!(tool_call.relationships[2].to, "to");
    }

    #[test]
    fn test_fan_out_pattern_creates_multiple_targets() {
        let adapter = create_test_adapter();

        // Create a fan-out pattern with 3 single-hop relationships:
        // from -> to_0
        // from -> to_1
        // from -> to_2
        let args = serde_json::json!({
            "from_nodes": {
                "label": "gl_issue",
                "node_ids": [1]
            },
            "to_nodes": {
                "label": "gl_project"
            },
            "relationships": [
                {"type": "BELONGS_TO", "max_hops": 1},  // Single-hop (fan-out)
                {"type": "RELATES_TO", "max_hops": 1},  // Single-hop (fan-out)
                {"type": "DEPENDS_ON", "max_hops": 1}   // Single-hop (fan-out)
            ]
        });

        let result = adapter.parse_traverse_relationships(args);
        assert!(result.is_ok(), "Expected successful parsing");

        let tool_call = result.unwrap();

        // Should have 4 nodes: from + to_0 + to_1 + to_2
        assert_eq!(
            tool_call.nodes.len(),
            4,
            "Fan-out pattern with 3 relationships should create 4 nodes (from, to_0, to_1, to_2)"
        );

        // Verify node IDs are correct
        assert_eq!(tool_call.nodes[0].id, "from");
        assert_eq!(tool_call.nodes[1].id, "to_0");
        assert_eq!(tool_call.nodes[2].id, "to_1");
        assert_eq!(tool_call.nodes[3].id, "to_2");

        // Verify all relationships start from "from"
        assert_eq!(tool_call.relationships.len(), 3);
        assert_eq!(tool_call.relationships[0].from, "from");
        assert_eq!(tool_call.relationships[0].to, "to_0");
        assert_eq!(tool_call.relationships[1].from, "from");
        assert_eq!(tool_call.relationships[1].to, "to_1");
        assert_eq!(tool_call.relationships[2].from, "from");
        assert_eq!(tool_call.relationships[2].to, "to_2");
    }

    #[test]
    fn test_is_not_null_filter_without_value() {
        let adapter = create_test_adapter();

        // Test that is_not_null filter works without a value field
        let args = serde_json::json!({
            "node_label": "gl_mr",
            "property_filters": {
                "merged_at": {
                    "op": "is_not_null"
                }
            }
        });

        let result = adapter.parse_find_nodes(args);
        assert!(
            result.is_ok(),
            "Expected successful parsing of is_not_null filter without value"
        );

        let tool_call = result.unwrap();
        assert_eq!(tool_call.nodes.len(), 1);
        assert!(tool_call.nodes[0].filters.contains_key("merged_at"));

        // Verify the filter is correctly parsed as IsNotNull
        match tool_call.nodes[0].filters.get("merged_at") {
            Some(Filter::Advanced(PropertyFilter::IsNotNull)) => {}
            _ => panic!("Expected IsNotNull filter"),
        }
    }

    #[test]
    fn test_is_null_filter_without_value() {
        let adapter = create_test_adapter();

        // Test that is_null filter works without a value field
        let args = serde_json::json!({
            "node_label": "gl_mr",
            "property_filters": {
                "merged_at": {
                    "op": "is_null"
                }
            }
        });

        let result = adapter.parse_find_nodes(args);
        assert!(
            result.is_ok(),
            "Expected successful parsing of is_null filter without value"
        );

        let tool_call = result.unwrap();
        assert_eq!(tool_call.nodes.len(), 1);
        assert!(tool_call.nodes[0].filters.contains_key("merged_at"));

        // Verify the filter is correctly parsed as IsNull
        match tool_call.nodes[0].filters.get("merged_at") {
            Some(Filter::Advanced(PropertyFilter::IsNull)) => {}
            _ => panic!("Expected IsNull filter"),
        }
    }

    #[test]
    fn test_ci_and_vulnerability_node_labels() {
        let adapter = create_test_adapter();

        // Test CI pipeline node label
        let ci_pipeline_args = serde_json::json!({
            "node_label": "gl_ci_pipeline",
            "property_filters": {
                "status": "success"
            }
        });

        let result = adapter.parse_find_nodes(ci_pipeline_args);
        assert!(
            result.is_ok(),
            "Expected successful parsing of gl_ci_pipeline label"
        );
        let tool_call = result.unwrap();
        assert_eq!(tool_call.nodes[0].label, Some(NodeLabel::CiPipeline));

        // Test vulnerability node label
        let vulnerability_args = serde_json::json!({
            "node_label": "gl_vulnerability",
            "property_filters": {
                "severity": "critical"
            }
        });

        let result = adapter.parse_find_nodes(vulnerability_args);
        assert!(
            result.is_ok(),
            "Expected successful parsing of gl_vulnerability label"
        );
        let tool_call = result.unwrap();
        assert_eq!(tool_call.nodes[0].label, Some(NodeLabel::Vulnerability));

        // Test vulnerability finding node label
        let finding_args = serde_json::json!({
            "node_label": "gl_vulnerability_finding",
            "limit": 10
        });

        let result = adapter.parse_find_nodes(finding_args);
        assert!(
            result.is_ok(),
            "Expected successful parsing of gl_vulnerability_finding label"
        );
        let tool_call = result.unwrap();
        assert_eq!(
            tool_call.nodes[0].label,
            Some(NodeLabel::VulnerabilityFinding)
        );
    }

    #[tokio::test]
    async fn test_explore_neighborhood_returns_bidirectional_results() {
        use crate::namespace_graph::data_model::{
            NAMESPACE_NODE_TABLES, NAMESPACE_RELATIONSHIP_TABLES,
        };
        use database::schema::types::KuzuDataType;
        use kuzu::Connection;

        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test_neighborhood.db");

        let kuzu_db = Arc::new(KuzuDatabase::new());
        let database = kuzu_db
            .force_new_database(db_path.to_str().unwrap(), None)
            .expect("Failed to create test database");

        let conn = Connection::new(&database).unwrap();

        for node_table in NAMESPACE_NODE_TABLES {
            let mut create_stmt = format!("CREATE NODE TABLE IF NOT EXISTS {} (", node_table.name);
            let mut primary_key_col = None;
            for (i, col) in node_table.columns.iter().enumerate() {
                if i > 0 {
                    create_stmt.push_str(", ");
                }
                let kuzu_type = match &col.data_type {
                    KuzuDataType::String => "STRING",
                    KuzuDataType::Int64 => "INT64",
                    KuzuDataType::Int32 => "INT32",
                    KuzuDataType::Timestamp => "TIMESTAMP",
                    _ => "STRING",
                };
                create_stmt.push_str(&format!("{} {}", col.name, kuzu_type));
                if col.is_primary_key {
                    primary_key_col = Some(col.name);
                }
            }
            if let Some(pk) = primary_key_col {
                create_stmt.push_str(&format!(", PRIMARY KEY({})", pk));
            }
            create_stmt.push(')');
            conn.query(&create_stmt).unwrap();
        }

        for rel_table in NAMESPACE_RELATIONSHIP_TABLES {
            for (from, to) in rel_table.from_to_pairs {
                let create_stmt = format!(
                    "CREATE REL TABLE IF NOT EXISTS {}(FROM {} TO {})",
                    rel_table.name, from.name, to.name
                );
                conn.query(&create_stmt).unwrap();
            }
        }

        conn.query("CREATE (u:gl_user {id: 100, username: 'alice'})")
            .unwrap();
        conn.query("CREATE (p:gl_project {id: 10, name: 'Test Project'})")
            .unwrap();
        conn.query("CREATE (i:gl_issue {id: 1, project_id: 10})")
            .unwrap();
        conn.query(
            "MATCH (u:gl_user {id: 100}), (i:gl_issue {id: 1}) CREATE (u)-[:AUTHORED_ISSUE]->(i)",
        )
        .unwrap();
        conn.query("MATCH (i:gl_issue {id: 1}), (p:gl_project {id: 10}) CREATE (i)-[:ISSUE_IN_PROJECT]->(p)").unwrap();

        let db_service = Box::new(DbQueryService::new(kuzu_db.clone()));
        let querying_service = Arc::new(Mutex::new(QueryingService::new(db_service)));
        let db_path_arc = Arc::new(RwLock::new(db_path));

        let adapter =
            NamespaceGraphMcpAdapter::new(querying_service, db_path_arc.clone(), None, None);

        let args = serde_json::json!({
            "start_node": {
                "label": "gl_issue",
                "node_id": 1
            },
            "max_hops": 1
        });

        let result = adapter
            .handle_explore_neighborhood(db_path_arc.read().unwrap().clone(), args)
            .await;

        assert!(
            result.is_ok(),
            "explore_neighborhood should succeed: {:?}",
            result.err()
        );

        let call_result = result.unwrap();
        assert!(!call_result.content.is_empty(), "Should return content");
        assert!(
            call_result.is_error.is_none() || !call_result.is_error.unwrap(),
            "Should not be an error"
        );

        // Ensure JSON payload includes nodes/relationships
        let response_text = call_result
            .content
            .first()
            .and_then(|c| c.as_text().map(|t| t.text.clone()))
            .expect("Response should include text content");
        let response_json: serde_json::Value =
            serde_json::from_str(&response_text).expect("Response should be valid JSON");

        assert!(
            response_json["node_count"].as_u64().unwrap_or(0) > 0,
            "Expected neighborhood nodes in response"
        );
        assert!(
            response_json["relationship_count"].as_u64().unwrap_or(0) > 0,
            "Expected neighborhood relationships in response"
        );
    }
}
