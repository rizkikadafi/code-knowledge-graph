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
use crate::namespace_graph::NAMESPACE_NODE_TABLES;
use crate::AppState;

#[derive(Debug, Serialize)]
pub struct NamespaceSearchResponse {
    pub nodes: Vec<HashMap<String, serde_json::Value>>,
}

#[derive(Debug, Deserialize)]
pub struct NamespaceSearchQuery {
    pub search_term: String,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

fn default_limit() -> u32 {
    30
}

pub async fn namespace_graph_search_handler(
    State(state): State<AppState>,
    Query(query): Query<NamespaceSearchQuery>,
) -> Result<Json<NamespaceSearchResponse>, (StatusCode, String)> {
    let search_term = query.search_term.trim();

    if search_term.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Search term cannot be empty".to_string(),
        ));
    }

    info!(
        search_term = search_term,
        limit = query.limit,
        "Searching namespace graph"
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

    let limit = query.limit.min(100);

    let search_queries = build_search_queries_from_model(search_term, limit);

    let mut all_nodes: HashMap<String, HashMap<String, serde_json::Value>> = HashMap::new();

    for cypher_query in search_queries {
        let query_result = match conn.query(&cypher_query) {
            Ok(result) => result,
            Err(e) => {
                error!("Search query failed: {} - {}", cypher_query, e);
                continue;
            }
        };

        for row_values in query_result {
            if row_values.is_empty() {
                continue;
            }

            let node = kuzu_value_to_json(&row_values[0]);

            if let serde_json::Value::Object(node_obj) = &node {
                if let Some(id_val) = node_obj.get("_id") {
                    let key = format!("{:?}", id_val);
                    all_nodes
                        .entry(key)
                        .or_insert_with(|| node_obj.clone().into_iter().collect());
                }
            }
        }

        if all_nodes.len() >= limit as usize {
            break;
        }
    }

    let mut nodes: Vec<HashMap<String, serde_json::Value>> = all_nodes.into_values().collect();
    nodes.truncate(limit as usize);

    Ok(Json(NamespaceSearchResponse { nodes }))
}

fn build_search_queries_from_model(search_term: &str, limit: u32) -> Vec<String> {
    let mut queries = Vec::new();

    for table in NAMESPACE_NODE_TABLES {
        let searchable_column = get_searchable_column(table);

        if searchable_column.is_none() {
            continue;
        }

        let col = searchable_column.unwrap();
        let query = format!(
            "MATCH (n:{}) WHERE n.{} CONTAINS '{}' RETURN n LIMIT {}",
            table.name, col, search_term, limit
        );

        queries.push(query);
    }

    queries
}

fn get_searchable_column(table: &database::schema::types::NodeTable) -> Option<&'static str> {
    let searchable_column_name = match table.name {
        "gl_group" => "name",
        "gl_project" => "name",
        "gl_user" => "username",
        "gl_issue" => "title",
        "gl_mr" => "title",
        "gl_epic" => "title",
        "gl_branch" => "name",
        "gl_ci_pipeline" => "ref",
        "gl_ci_runner" => "name",
        "gl_vulnerability" => "title",
        "gl_vulnerability_finding" => "name",
        _ => return None,
    };

    table
        .columns
        .iter()
        .find(|col| {
            col.name == searchable_column_name
                && matches!(col.data_type, database::schema::types::KuzuDataType::String)
        })
        .map(|col| col.name)
}
