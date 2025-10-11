use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::Json,
};
use kuzu::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::{error, info};

use crate::endpoints::namespace_graph::kuzu_value_to_json;
use crate::AppState;

#[derive(Debug, Serialize)]
pub struct NamespaceNeighborsResponse {
    pub nodes: Vec<HashMap<String, serde_json::Value>>,
    pub relationships: Vec<HashMap<String, serde_json::Value>>,
}

#[derive(Debug, Deserialize)]
pub struct NamespaceNeighborsQuery {
    pub node_label: String,
    pub node_id: i64,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

fn default_limit() -> u32 {
    30
}

pub async fn namespace_graph_neighbors_handler(
    State(state): State<AppState>,
    Query(query): Query<NamespaceNeighborsQuery>,
) -> Result<Json<NamespaceNeighborsResponse>, (StatusCode, String)> {
    info!(
        node_label = query.node_label,
        node_id = query.node_id,
        limit = query.limit,
        "Fetching namespace graph neighbors"
    );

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

    let id_property = get_id_property(&query.node_label);

    let incoming_query = format!(
        "MATCH (dst)-[r]->(src:{}) WHERE src.{} = {} RETURN r, dst LIMIT {}",
        query.node_label,
        id_property,
        query.node_id,
        query.limit.min(100)
    );

    let outgoing_query = format!(
        "MATCH (src:{})-[r]->(dst) WHERE src.{} = {} RETURN r, dst LIMIT {}",
        query.node_label,
        id_property,
        query.node_id,
        query.limit.min(100)
    );

    let mut all_rows = Vec::new();

    for cypher_query in [incoming_query, outgoing_query] {
        let query_result = match conn.query(&cypher_query) {
            Ok(result) => result,
            Err(e) => {
                error!("Namespace graph neighbors query failed: {}", e);
                continue;
            }
        };

        for row_values in query_result {
            all_rows.push(row_values);
        }
    }

    let mut nodes_map: HashMap<String, HashMap<String, serde_json::Value>> = HashMap::new();
    let mut relationships = Vec::new();

    for row_values in all_rows {
        if row_values.len() < 2 {
            continue;
        }

        let rel = kuzu_value_to_json(&row_values[0]);
        let neighbor_node = kuzu_value_to_json(&row_values[1]);

        if let serde_json::Value::Object(neighbor_obj) = &neighbor_node {
            if let Some(id_val) = neighbor_obj.get("_id") {
                let key = format!("{:?}", id_val);
                nodes_map
                    .entry(key)
                    .or_insert_with(|| neighbor_obj.clone().into_iter().collect());
            }
        }

        if let serde_json::Value::Object(rel_obj) = rel {
            relationships.push(rel_obj.into_iter().collect());
        }
    }

    let nodes: Vec<HashMap<String, serde_json::Value>> = nodes_map.into_values().collect();

    Ok(Json(NamespaceNeighborsResponse {
        nodes,
        relationships,
    }))
}

fn get_id_property(node_label: &str) -> &str {
    match node_label {
        "gl_group" => "group_id",
        _ => "id",
    }
}
