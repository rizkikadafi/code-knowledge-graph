use super::schema_from_model::get_schema_from_model;
use super::schema_from_model::GraphSchema;
use super::types::{QueryError, QueryMetadata, QueryResponse};
use crate::namespace_graph::tools::{GraphToolCall, ToolTranslator};
use anyhow::Result;
use clickhouse::Client as ClickHouseClient;
use database::querying::QueryingService as DatabaseQueryingService;
use serde_json::Value;
use std::collections::HashMap;
use std::env;
use std::path::PathBuf;
use std::time::Instant;
use tokio::runtime::{Builder as RuntimeBuilder, Handle};
use tokio::task::block_in_place;
use tracing::{debug, error, info};

/// Service for executing graph queries against namespace graphs
/// Leverages the database crate's QueryingService infrastructure
pub struct QueryingService {
    translator: ToolTranslator,
    db_service: Box<dyn DatabaseQueryingService>,
    clickhouse: Option<ClickHouseClient>,
}

impl QueryingService {
    pub fn new(db_service: Box<dyn DatabaseQueryingService>) -> Self {
        Self {
            translator: ToolTranslator::new(),
            db_service,
            clickhouse: init_clickhouse_client(),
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

        // Translate tool call to ClickHouse SQL
        let query = self
            .translator
            .translate(tool_call)
            .map_err(|e| QueryError::new(format!("Translation error: {}", e)))?;

        debug!("Translated tool call to SQL: {}", query.sql);

        // Execute the query
        self.execute_sql(db_path, &query.sql, Some(tool_call))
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

    /// Execute a ClickHouse SQL query using database crate infrastructure
    pub fn execute_sql(
        &self,
        db_path: PathBuf,
        sql: &str,
        tool_call: Option<&GraphToolCall>,
    ) -> Result<QueryResponse, QueryError> {
        let start = Instant::now();

        if let Some(client) = &self.clickhouse {
            let (columns, rows) = self.execute_clickhouse_query(client, sql)?;
            let execution_time_ms = start.elapsed().as_millis() as u64;
            let row_count = rows.len();

            info!(
                "ClickHouse query executed successfully: {} rows in {}ms",
                row_count, execution_time_ms
            );

            return Ok(QueryResponse {
                sql: sql.to_string(),
                columns,
                rows,
                row_count,
                metadata: QueryMetadata {
                    execution_time_ms,
                    truncated: false,
                    tool_call: tool_call.map(|tc| serde_json::to_value(tc).unwrap_or(Value::Null)),
                },
            });
        }

        // Use database crate's QueryingService
        let mut result = self
            .db_service
            .execute_query(db_path, sql.to_string(), serde_json::Map::new())
            .map_err(|e| {
                QueryError::new(format!("Query execution failed: {}", e))
                    .with_sql(sql)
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
            sql: sql.to_string(),
            columns,
            rows,
            row_count,
            metadata: QueryMetadata {
                execution_time_ms,
                truncated: false,
                tool_call: tool_call.map(|tc| serde_json::to_value(tc).unwrap_or(Value::Null)),
            },
        })
    }

    /// Backwards compatible wrapper for legacy callers expecting Cypher queries
    pub fn execute_cypher(
        &self,
        db_path: PathBuf,
        query: &str,
        tool_call: Option<&GraphToolCall>,
    ) -> Result<QueryResponse, QueryError> {
        self.execute_sql(db_path, query, tool_call)
    }

    fn execute_clickhouse_query(
        &self,
        client: &ClickHouseClient,
        sql: &str,
    ) -> Result<(Vec<String>, Vec<HashMap<String, serde_json::Value>>), QueryError> {
        let sql_owned = sql.to_string();
        let future = async {
            let mut cursor = client
                .query(&sql_owned)
                .fetch_bytes("JSONEachRow")
                .map_err(|err| {
                    QueryError::new(format!("ClickHouse query prepare failed: {}", err))
                        .with_sql(sql_owned.clone())
                })?;

            let raw = cursor.collect().await.map_err(|err| {
                QueryError::new(format!("ClickHouse query failed: {}", err))
                    .with_sql(sql_owned.clone())
            })?;

            let text = String::from_utf8(raw.to_vec()).map_err(|err| {
                QueryError::new(format!("ClickHouse returned invalid UTF-8: {}", err))
                    .with_sql(sql_owned.clone())
            })?;

            let mut columns: Vec<String> = Vec::new();
            let mut rows: Vec<HashMap<String, serde_json::Value>> = Vec::new();

            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                let value: serde_json::Value = serde_json::from_str(line).map_err(|err| {
                    QueryError::new(format!("Failed to parse ClickHouse JSON row: {}", err))
                        .with_sql(sql_owned.clone())
                        .with_details(line.to_string())
                })?;

                match value {
                    serde_json::Value::Object(map) => {
                        if columns.is_empty() {
                            columns = map.keys().cloned().collect();
                        }
                        rows.push(map.into_iter().collect());
                    }
                    other => {
                        if columns.is_empty() {
                            columns.push("value".to_string());
                        }
                        let mut map = HashMap::new();
                        map.insert("value".to_string(), other);
                        rows.push(map);
                    }
                }
            }

            Ok::<_, QueryError>((columns, rows))
        };

        self.block_on_query(future)
    }

    fn block_on_query<T>(
        &self,
        future: impl std::future::Future<Output = Result<T, QueryError>>,
    ) -> Result<T, QueryError> {
        match Handle::try_current() {
            Ok(handle) => block_in_place(|| handle.block_on(future)),
            Err(_) => {
                let runtime = RuntimeBuilder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|err| {
                        QueryError::new(format!("Failed to create Tokio runtime: {}", err))
                    })?;
                runtime.block_on(future)
            }
        }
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

fn init_clickhouse_client() -> Option<ClickHouseClient> {
    let url = match env::var("NAMESPACE_GRAPH_CLICKHOUSE_URL") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => return None,
    };

    let mut client = ClickHouseClient::default().with_url(url).with_database(
        env::var("NAMESPACE_GRAPH_CLICKHOUSE_DATABASE")
            .unwrap_or_else(|_| "namespace_graph".to_string()),
    );

    if let Ok(user) = env::var("NAMESPACE_GRAPH_CLICKHOUSE_USER") {
        if !user.is_empty() {
            client = client.with_user(user);
        }
    }

    if let Ok(password) = env::var("NAMESPACE_GRAPH_CLICKHOUSE_PASSWORD") {
        if !password.is_empty() {
            client = client.with_password(password);
        }
    }

    info!("ClickHouse client initialized for namespace graph tool calls");
    Some(client)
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
            aggregation_sort: None,
        };

        let result = service.execute_tool_call(db_path, &tool_call);
        assert!(result.is_ok(), "Query failed: {:?}", result.err());

        let response = result.unwrap();
        assert!(response.row_count > 0);
        assert!(response.sql.contains("state = 'opened'"));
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
            aggregation_sort: None,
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
            aggregation_sort: None,
        };

        let result = service.execute_tool_call(db_path, &tool_call);
        assert!(result.is_err());

        let err = result.unwrap_err();
        assert!(err.error.contains("Maximum hops exceeded"));
    }
}
