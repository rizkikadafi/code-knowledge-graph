use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::Json,
};
use kuzu::{Connection, Value as KuzuValue};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::{error, info};

use crate::AppState;

#[derive(Debug, Serialize)]
pub struct NamespaceGraphResponse {
    pub rows: Vec<HashMap<String, serde_json::Value>>,
    pub data_types: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct NamespaceGraphQuery {
    #[serde(default = "default_limit")]
    pub limit: u32,
}

fn default_limit() -> u32 {
    100
}

pub async fn namespace_graph_initial_handler(
    State(state): State<AppState>,
    Query(query): Query<NamespaceGraphQuery>,
) -> Result<Json<NamespaceGraphResponse>, (StatusCode, String)> {
    info!(limit = query.limit, "Fetching initial namespace graph data");

    let namespace_graph_path = state
        .namespace_graph_path
        .read()
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to read namespace graph path: {}", e),
            )
        })?
        .clone();

    if !namespace_graph_path.exists() {
        return Err((
            StatusCode::NOT_FOUND,
            format!(
                "Namespace graph database not found at {}",
                namespace_graph_path.display()
            ),
        ));
    }

    let db = state
        .database
        .get_or_create_database(namespace_graph_path.to_str().unwrap(), None)
        .ok_or((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to open database".to_string(),
        ))?;

    let conn = Connection::new(&db).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to create connection: {}", e),
        )
    })?;

    let cypher_query = format!(
        "MATCH (a:gl_group)-[r]->(b) RETURN * LIMIT {}",
        query.limit.min(100)
    );

    let query_result = conn.query(&cypher_query).map_err(|e| {
        error!("Namespace graph query failed: {}", e);
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Query failed: {}", e),
        )
    })?;

    let column_names = query_result.get_column_names().to_vec();

    let mut data_types = HashMap::new();
    for name in &column_names {
        let data_type = if name == "r" { "REL" } else { "NODE" };
        data_types.insert(name.clone(), data_type.to_string());
    }

    let mut rows = Vec::new();
    for row_values in query_result {
        let mut row = HashMap::new();

        for (i, col_name) in column_names.iter().enumerate() {
            let value = kuzu_value_to_json(&row_values[i]);
            row.insert(col_name.clone(), value);
        }

        rows.push(row);
    }

    Ok(Json(NamespaceGraphResponse { rows, data_types }))
}

pub async fn namespace_graph_schema_handler(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let namespace_graph_path = state
        .namespace_graph_path
        .read()
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to read namespace graph path: {}", e),
            )
        })?
        .clone();

    let querying_service = crate::namespace_graph::QueryingService::new(Box::new(
        database::querying::service::DatabaseQueryingService::new(state.database.clone()),
    ));

    let schema = querying_service
        .get_schema(namespace_graph_path)
        .map_err(|e| {
            error!("Failed to get schema: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Schema query failed: {}", e),
            )
        })?;

    Ok(Json(serde_json::to_value(schema).unwrap()))
}

pub fn kuzu_value_to_json(value: &KuzuValue) -> serde_json::Value {
    match value {
        KuzuValue::Null(_) => serde_json::Value::Null,
        KuzuValue::Bool(b) => serde_json::Value::Bool(*b),
        KuzuValue::Int8(i) => serde_json::json!(i),
        KuzuValue::Int16(i) => serde_json::json!(i),
        KuzuValue::Int32(i) => serde_json::json!(i),
        KuzuValue::Int64(i) => serde_json::json!(i),
        KuzuValue::UInt8(i) => serde_json::json!(i),
        KuzuValue::UInt16(i) => serde_json::json!(i),
        KuzuValue::UInt32(i) => serde_json::json!(i),
        KuzuValue::UInt64(i) => serde_json::json!(i),
        KuzuValue::Float(f) => serde_json::json!(f),
        KuzuValue::Double(f) => serde_json::json!(f),
        KuzuValue::String(s) => serde_json::Value::String(s.clone()),
        KuzuValue::Date(d) => serde_json::json!(d.to_string()),
        KuzuValue::Timestamp(t) => serde_json::json!(t.to_string()),
        KuzuValue::Interval(i) => serde_json::json!(i.to_string()),
        KuzuValue::InternalID(id) => {
            serde_json::json!({
                "table": id.table_id,
                "offset": id.offset
            })
        }
        KuzuValue::Node(node) => {
            let mut obj = serde_json::Map::new();
            obj.insert(
                "_label".to_string(),
                serde_json::json!(node.get_label_name()),
            );
            obj.insert(
                "_id".to_string(),
                kuzu_value_to_json(&KuzuValue::InternalID(node.get_node_id().clone())),
            );

            for (key, val) in node.get_properties() {
                if !matches!(val, KuzuValue::Null(_)) {
                    obj.insert(key.clone(), kuzu_value_to_json(val));
                }
            }

            serde_json::Value::Object(obj)
        }
        KuzuValue::Rel(rel) => {
            let mut obj = serde_json::Map::new();
            obj.insert(
                "_label".to_string(),
                serde_json::json!(rel.get_label_name()),
            );
            obj.insert(
                "_src".to_string(),
                kuzu_value_to_json(&KuzuValue::InternalID(rel.get_src_node().clone())),
            );
            obj.insert(
                "_dst".to_string(),
                kuzu_value_to_json(&KuzuValue::InternalID(rel.get_dst_node().clone())),
            );

            for (key, val) in rel.get_properties() {
                if !matches!(val, KuzuValue::Null(_)) {
                    obj.insert(key.clone(), kuzu_value_to_json(val));
                }
            }

            serde_json::Value::Object(obj)
        }
        KuzuValue::List(_, items) => {
            serde_json::Value::Array(items.iter().map(kuzu_value_to_json).collect())
        }
        KuzuValue::Struct(fields) => {
            let mut obj = serde_json::Map::new();
            for (key, val) in fields {
                obj.insert(key.clone(), kuzu_value_to_json(val));
            }
            serde_json::Value::Object(obj)
        }
        _ => serde_json::json!(value.to_string()),
    }
}
