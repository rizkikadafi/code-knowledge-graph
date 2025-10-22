use super::schema_from_model::get_schema_from_model;
use super::schema_from_model::GraphSchema;
use super::types::{QueryError, QueryMetadata, QueryResponse};
use crate::namespace_graph::tools::{GraphToolCall, ToolTranslator};
use anyhow::Result;
use database::querying::QueryingService as DatabaseQueryingService;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;
use tracing::{debug, error, info};

/// Service for executing graph queries against namespace graphs
/// Leverages the database crate's QueryingService infrastructure
pub struct QueryingService {
    translator: ToolTranslator,
    db_service: Box<dyn DatabaseQueryingService>,
}

impl QueryingService {
    pub fn new(db_service: Box<dyn DatabaseQueryingService>) -> Self {
        Self {
            translator: ToolTranslator::new(),
            db_service,
        }
    }

    /// Get the schema of the graph database from the data model
    /// This is more efficient and consistent than Kuzu introspection
    pub fn get_schema(&self, _db_path: PathBuf) -> Result<GraphSchema, QueryError> {
        get_schema_from_model()
            .map_err(|e| QueryError::new(format!("Schema generation failed: {}", e)))
    }

    /// Execute a tool call against a namespace graph
    pub fn execute_tool_call(
        &mut self,
        db_path: PathBuf,
        tool_call: &GraphToolCall,
    ) -> Result<QueryResponse, QueryError> {
        // Validate the tool call
        self.validate_tool_call(tool_call)?;

        // Translate tool call to Cypher
        let cypher = self
            .translator
            .translate(tool_call)
            .map_err(|e| QueryError::new(format!("Translation error: {}", e)))?;

        debug!("Translated tool call to Cypher: {}", cypher);

        // Execute the query
        self.execute_cypher(db_path, &cypher, Some(tool_call))
    }

    /// Validate a tool call for security and resource constraints
    fn validate_tool_call(&self, tool_call: &GraphToolCall) -> Result<(), QueryError> {
        const MAX_HOPS: u32 = 3;
        const MAX_LIMIT: u32 = 30;

        // Validate relationships don't exceed max hops
        for rel in &tool_call.relationships {
            if rel.max_hops > MAX_HOPS {
                return Err(QueryError::new(format!(
                    "Maximum hops exceeded: {} > {}. To prevent resource exhaustion, \
                    multi-hop traversals are limited to {} hops.",
                    rel.max_hops, MAX_HOPS, MAX_HOPS
                ))
                .with_details(format!("Relationship from '{}' to '{}'", rel.from, rel.to)));
            }

            if rel.min_hops == 0 {
                return Err(QueryError::new(
                    "Invalid hop range: min_hops cannot be 0. Use min_hops=1 for single \
                    or variable-length relationships."
                        .to_string(),
                )
                .with_details(format!("Relationship from '{}' to '{}'", rel.from, rel.to)));
            }

            if rel.min_hops > rel.max_hops {
                return Err(QueryError::new(format!(
                    "Invalid hop range: min_hops ({}) > max_hops ({})",
                    rel.min_hops, rel.max_hops
                )));
            }
        }

        // Validate path finding doesn't exceed max depth
        if let Some(path) = &tool_call.path {
            if path.max_depth > MAX_HOPS {
                return Err(QueryError::new(format!(
                    "Maximum path depth exceeded: {} > {}. To prevent resource exhaustion, \
                    path finding is limited to {} hops.",
                    path.max_depth, MAX_HOPS, MAX_HOPS
                ))
                .with_details(format!("Path from '{}' to '{}'", path.from, path.to)));
            }
        }

        // Validate limit if present
        if let Some(limit) = tool_call.limit {
            if limit > MAX_LIMIT {
                return Err(QueryError::new(format!(
                    "Result limit too large: {} > {}. Maximum allowed is {}.",
                    limit, MAX_LIMIT, MAX_LIMIT
                )));
            }
        }

        // Validate nodes list is not empty
        if tool_call.nodes.is_empty() {
            return Err(QueryError::new(
                "Tool call must include at least one node selector".to_string(),
            ));
        }

        Ok(())
    }

    /// Execute a raw Cypher query using database crate infrastructure
    pub fn execute_cypher(
        &self,
        db_path: PathBuf,
        cypher: &str,
        tool_call: Option<&GraphToolCall>,
    ) -> Result<QueryResponse, QueryError> {
        let start = Instant::now();

        // Use database crate's QueryingService
        let mut result = self
            .db_service
            .execute_query(db_path, cypher.to_string(), serde_json::Map::new())
            .map_err(|e| {
                QueryError::new(format!("Query execution failed: {}", e))
                    .with_cypher(cypher)
                    .with_details(format!("{:?}", e))
            })?;

        // Extract column names
        let columns = result.get_column_names().clone();

        // Extract rows using the database crate's QueryResult trait
        let mut rows = Vec::new();
        while let Some(row) = result.next() {
            match self.extract_row(row.as_ref(), &columns) {
                Ok(row_data) => rows.push(row_data),
                Err(e) => {
                    error!("Error extracting row: {}", e);
                    continue;
                }
            }
        }

        let execution_time_ms = start.elapsed().as_millis() as u64;
        let row_count = rows.len();

        info!(
            "Query executed successfully: {} rows in {}ms",
            row_count, execution_time_ms
        );

        Ok(QueryResponse {
            cypher: cypher.to_string(),
            columns,
            rows,
            row_count,
            metadata: QueryMetadata {
                execution_time_ms,
                truncated: false,
                tool_call: tool_call.map(|tc| serde_json::to_value(tc).unwrap_or_default()),
            },
        })
    }

    fn extract_row(
        &self,
        row: &dyn database::querying::QueryResultRow,
        columns: &[String],
    ) -> Result<HashMap<String, serde_json::Value>> {
        let mut row_data = HashMap::with_capacity(columns.len());

        for (idx, column_name) in columns.iter().enumerate() {
            if let Ok(Some(json_val)) = row.get_json_value(idx) {
                if let Some(sanitized) = Self::sanitize_json_value(json_val) {
                    row_data.insert(column_name.clone(), sanitized);
                }
                continue;
            }

            let value = self.extract_value(row, idx)?;

            // Skip null values and empty strings to reduce column bloat from union types
            // Kuzu returns all properties from union types, most as empty strings
            if value.is_null() {
                continue;
            }
            if let Some(s) = value.as_str() {
                if s.is_empty() {
                    continue;
                }
            }

            if let Some(sanitized) = Self::sanitize_json_value(value) {
                row_data.insert(column_name.clone(), sanitized);
            }
        }

        Ok(row_data)
    }

    fn extract_value(
        &self,
        row: &dyn database::querying::QueryResultRow,
        idx: usize,
    ) -> Result<serde_json::Value> {
        // Try to extract value - use string representation as fallback
        if let Ok(s) = row.get_string_value(idx) {
            // Try to parse as JSON first
            if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&s) {
                return Ok(json_val);
            }
            return Ok(serde_json::Value::String(s));
        }

        if let Ok(i) = row.get_int_value(idx) {
            return Ok(serde_json::Value::Number(i.into()));
        }

        if let Ok(u) = row.get_uint_value(idx) {
            return Ok(serde_json::Value::Number(u.into()));
        }

        // Fallback to null
        Ok(serde_json::Value::Null)
    }

    fn sanitize_json_value(value: serde_json::Value) -> Option<serde_json::Value> {
        match value {
            serde_json::Value::Null => None,
            serde_json::Value::Array(items) => {
                let sanitized: Vec<_> = items
                    .into_iter()
                    .filter_map(Self::sanitize_json_value)
                    .collect();
                if sanitized.is_empty() {
                    None
                } else {
                    Some(serde_json::Value::Array(sanitized))
                }
            }
            serde_json::Value::Object(map) => {
                let sanitized: serde_json::Map<_, _> = map
                    .into_iter()
                    .filter_map(|(k, v)| Self::sanitize_json_value(v).map(|sv| (k, sv)))
                    .collect();
                if sanitized.is_empty() {
                    None
                } else {
                    Some(serde_json::Value::Object(sanitized))
                }
            }
            other => Some(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::namespace_graph::tools::schema::*;
    use database::{
        kuzu::{connection::KuzuConnection, database::KuzuDatabase},
        querying::service::DatabaseQueryingService as DbQueryService,
    };
    use std::sync::Arc;
    use tempfile::tempdir;

    fn create_test_service() -> (tempfile::TempDir, QueryingService) {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test.db");

        // Create KuzuDatabase
        let kuzu_db = Arc::new(KuzuDatabase::new());

        // Create the database
        let database = kuzu_db
            .get_or_create_database(db_path.to_str().unwrap(), None)
            .unwrap();
        let conn = KuzuConnection::new(&database).unwrap();

        // Create schema using correct GitLab table names (gl_issue, gl_project)
        conn.query("CREATE NODE TABLE IF NOT EXISTS gl_issue(id INT64, title STRING, state STRING, PRIMARY KEY(id))")
            .unwrap();
        conn.query(
            "CREATE NODE TABLE IF NOT EXISTS gl_project(id INT64, name STRING, PRIMARY KEY(id))",
        )
        .unwrap();
        conn.query("CREATE REL TABLE IF NOT EXISTS BELONGS_TO(FROM gl_issue TO gl_project)")
            .unwrap();

        // Seed data
        conn.query("CREATE (i:gl_issue {id: 1, title: 'Test Issue 1', state: 'opened'})")
            .unwrap();
        conn.query("CREATE (i:gl_issue {id: 2, title: 'Test Issue 2', state: 'closed'})")
            .unwrap();
        conn.query("CREATE (p:gl_project {id: 10, name: 'Test Project'})")
            .unwrap();
        conn.query(
            "MATCH (i:gl_issue {id: 1}), (p:gl_project {id: 10}) CREATE (i)-[:BELONGS_TO]->(p)",
        )
        .unwrap();
        conn.query(
            "MATCH (i:gl_issue {id: 2}), (p:gl_project {id: 10}) CREATE (i)-[:BELONGS_TO]->(p)",
        )
        .unwrap();

        let db_service = Box::new(DbQueryService::new(kuzu_db));
        let service = QueryingService::new(db_service);

        (dir, service)
    }

    #[test]
    fn test_execute_simple_tool_call() {
        let (dir, mut service) = create_test_service();
        let db_path = dir.path().join("test.db");

        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![NodeSelector {
                id: "i".to_string(),
                label: Some(NodeLabel::Issue),
                filters: [(
                    "state".to_string(),
                    Filter::Simple(FilterValue::String("opened".to_string())),
                )]
                .iter()
                .cloned()
                .collect(),
                node_ids: None,
                id_range: None,
                id_property: None,
            }],
            relationships: vec![],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let result = service.execute_tool_call(db_path, &tool_call);
        assert!(result.is_ok(), "Query failed: {:?}", result.err());

        let response = result.unwrap();
        assert!(response.row_count > 0);
        assert!(response.cypher.contains("state = 'opened'"));
    }

    #[test]
    fn test_validate_min_hops_zero_rejected() {
        let (_dir, mut service) = create_test_service();
        let db_path = _dir.path().join("test.db");

        // Create a tool call with min_hops = 0 (should be rejected)
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![RelationshipSelector {
                rel_type: RelationshipType::Single("BELONGS_TO".to_string()),
                from: "i".to_string(),
                to: "p".to_string(),
                min_hops: 0, // Invalid!
                max_hops: 3,
                direction: Direction::Outgoing,
                filters: HashMap::new(),
            }],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let result = service.execute_tool_call(db_path, &tool_call);
        assert!(result.is_err());

        let err = result.unwrap_err();
        assert!(err.error.contains("min_hops cannot be 0"));
    }

    #[test]
    fn test_validate_max_hops_exceeded() {
        let (_dir, mut service) = create_test_service();
        let db_path = _dir.path().join("test.db");

        // Create a tool call with max_hops > 3 (should be rejected)
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![RelationshipSelector {
                rel_type: RelationshipType::Single("BELONGS_TO".to_string()),
                from: "i".to_string(),
                to: "p".to_string(),
                min_hops: 1,
                max_hops: 5, // Too many!
                direction: Direction::Outgoing,
                filters: HashMap::new(),
            }],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let result = service.execute_tool_call(db_path, &tool_call);
        assert!(result.is_err());

        let err = result.unwrap_err();
        assert!(err.error.contains("Maximum hops exceeded"));
    }
}
