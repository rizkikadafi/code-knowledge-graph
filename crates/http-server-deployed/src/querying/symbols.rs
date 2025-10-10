use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use database::querying::{service::DatabaseQueryingService, QueryingService};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use tracing::debug;

use crate::querying::path::resolve_project_database_path;
use crate::AppState;

#[derive(Debug, Serialize, Deserialize)]
pub struct SymbolsRequest {
    #[serde(alias = "repo_id", alias = "projectId")]
    pub project_id: Option<u64>,
    #[serde(
        default,
        alias = "absolute_project_path",
        alias = "projectPath",
        alias = "project_path"
    )]
    pub project_path: Option<String>,
    pub file_path: String,
    #[serde(default)]
    pub branch: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct SymbolNode {
    pub id: u32,
    pub name: String,
    pub fqn: String,
    pub kind: String,
    pub line: i32,
    pub children: Vec<SymbolNode>,
}

#[derive(Debug, Serialize)]
pub struct SymbolsResponse {
    pub file_path: String,
    pub symbols: Vec<SymbolNode>,
}

pub async fn get_symbols(
    State(state): State<AppState>,
    Json(req): Json<SymbolsRequest>,
) -> impl IntoResponse {
    match handle_symbols(&state, req).await {
        Ok(response) => (StatusCode::OK, Json(response)).into_response(),
        Err(message) => (StatusCode::BAD_REQUEST, Json(json!({"error": message}))).into_response(),
    }
}

async fn handle_symbols(state: &AppState, req: SymbolsRequest) -> Result<SymbolsResponse, String> {
    let (project_id, db_path) = resolve_project_database_path(
        state,
        req.project_id,
        req.project_path.as_deref(),
        req.branch.as_deref(),
    )
    .await?;

    let db_path_buf = db_path;

    let querying = DatabaseQueryingService::new(state.database.clone());
    let mut nodes: HashMap<String, SymbolNode> = HashMap::new();

    // Top-level definitions for the file
    let top_level_query = r#"
        MATCH (src:FileNode)-[r:FILE_RELATIONSHIPS]->(dst:DefinitionNode)
        WHERE src.path = $file_path
        RETURN 
            src.path as node_id,
            'FileNode' as node_type,
            src.name as name,
            'file' as kind,
            dst.fqn as related_node_id,
            'DefinitionNode' as related_node_type,
            dst.name as related_name,
            dst.definition_type as related_kind,
            dst.start_line as related_line,
            r.type as relationship_type,
            dst.id as related_id
    "#;

    let mut top_params = serde_json::Map::new();
    top_params.insert(
        "file_path".to_string(),
        serde_json::Value::String(req.file_path.clone()),
    );

    let mut parents: HashMap<String, HashSet<String>> = HashMap::new();
    let mut seen_child: HashSet<String> = HashSet::new();
    let mut top_level_fqns: HashSet<String> = HashSet::new();
    let mut dedup_ids: HashSet<u32> = HashSet::new();

    if let Ok(mut result) =
        querying.execute_query(db_path_buf.clone(), top_level_query.to_string(), top_params)
    {
        while let Some(row) = result.next() {
            let related_fqn = row.get_string_value(4).unwrap_or_default();
            let related_name = row.get_string_value(6).unwrap_or_default();
            let related_kind = row.get_string_value(7).unwrap_or_default();
            let related_line = row.get_int_value(8).unwrap_or_default() as i32;
            let related_id = row.get_uint_value(10).unwrap_or_default() as u32;

            if dedup_ids.insert(related_id) {
                nodes.entry(related_fqn.clone()).or_insert(SymbolNode {
                    id: related_id,
                    name: related_name,
                    fqn: related_fqn.clone(),
                    kind: related_kind,
                    line: related_line + 1,
                    children: Vec::new(),
                });
            }
            top_level_fqns.insert(related_fqn);
        }
    } else {
        return Err("Failed to query top-level definitions".to_string());
    }

    // Definition relationships within the same file
    let child_rel_query = r#"
        MATCH (src:DefinitionNode)-[r:DEFINITION_RELATIONSHIPS]->(dst:DefinitionNode)
        WHERE src.primary_file_path = $file_path AND dst.primary_file_path = $file_path
        RETURN 
            src.fqn as node_id,
            'DefinitionNode' as node_type,
            src.name as name,
            src.definition_type as kind,
            src.start_line as line,
            dst.fqn as related_node_id,
            'DefinitionNode' as related_node_type,
            dst.name as related_name,
            dst.definition_type as related_kind,
            dst.start_line as related_start_line,
            dst.end_line as related_end_line,
            src.id as source_id,
            dst.id as target_id
    "#;

    let mut child_params = serde_json::Map::new();
    child_params.insert(
        "file_path".to_string(),
        serde_json::Value::String(req.file_path.clone()),
    );

    if let Ok(mut result) = querying.execute_query(
        db_path_buf.clone(),
        child_rel_query.to_string(),
        child_params,
    ) {
        while let Some(row) = result.next() {
            let src_fqn = row.get_string_value(0).unwrap_or_default();
            let src_name = row.get_string_value(2).unwrap_or_default();
            let src_kind = row.get_string_value(3).unwrap_or_default();
            let src_line = row.get_int_value(4).unwrap_or_default() as i32;

            let dst_fqn = row.get_string_value(5).unwrap_or_default();
            let dst_name = row.get_string_value(7).unwrap_or_default();
            let dst_kind = row.get_string_value(8).unwrap_or_default();
            let dst_start_line = row.get_int_value(9).unwrap_or_default() as i32;
            let src_id = row.get_uint_value(11).unwrap_or_default() as u32;
            let dst_id = row.get_uint_value(12).unwrap_or_default() as u32;

            if dedup_ids.insert(src_id) {
                nodes.entry(src_fqn.clone()).or_insert(SymbolNode {
                    id: src_id,
                    name: src_name,
                    fqn: src_fqn.clone(),
                    kind: src_kind,
                    line: src_line + 1,
                    children: Vec::new(),
                });
            }

            if dedup_ids.insert(dst_id) {
                nodes.entry(dst_fqn.clone()).or_insert(SymbolNode {
                    id: dst_id,
                    name: dst_name,
                    fqn: dst_fqn.clone(),
                    kind: dst_kind,
                    line: dst_start_line + 1,
                    children: Vec::new(),
                });
            }

            parents
                .entry(src_fqn.clone())
                .or_default()
                .insert(dst_fqn.clone());
            seen_child.insert(dst_fqn);
        }
    }

    // Node relationships (hierarchy)
    let node_rel_query = r#"
        MATCH (src:DefinitionNode)-[r:NODE_RELATIONSHIPS]->(dst:DefinitionNode)
        WHERE src.primary_file_path = $file_path AND dst.primary_file_path = $file_path
        RETURN 
            src.fqn as node_id,
            dst.fqn as related_node_id
    "#;

    let mut node_params = serde_json::Map::new();
    node_params.insert(
        "file_path".to_string(),
        serde_json::Value::String(req.file_path.clone()),
    );

    if let Ok(mut result) =
        querying.execute_query(db_path_buf.clone(), node_rel_query.to_string(), node_params)
    {
        while let Some(row) = result.next() {
            let src_fqn = row.get_string_value(0).unwrap_or_default();
            let dst_fqn = row.get_string_value(1).unwrap_or_default();
            parents.entry(src_fqn).or_default().insert(dst_fqn.clone());
            seen_child.insert(dst_fqn);
        }
    }

    // Build tree structure
    let mut roots: Vec<SymbolNode> = nodes
        .iter()
        .filter(|(fqn, _)| top_level_fqns.contains(*fqn) && !seen_child.contains(*fqn))
        .map(|(_, node)| node.clone())
        .collect();

    fn attach_children(
        current: &mut SymbolNode,
        nodes: &HashMap<String, SymbolNode>,
        parents: &HashMap<String, HashSet<String>>,
    ) {
        if let Some(children) = parents.get(&current.fqn) {
            let mut built: Vec<SymbolNode> = children
                .iter()
                .filter_map(|c| nodes.get(c))
                .cloned()
                .collect();
            for child in &mut built {
                attach_children(child, nodes, parents);
            }
            built.sort_by_key(|n| n.line);
            current.children = built;
        }
    }

    for root in &mut roots {
        attach_children(root, &nodes, &parents);
    }

    roots.sort_by_key(|n| n.line);

    debug!(
        project_id,
        file_path = %req.file_path,
        root_count = roots.len(),
        "Completed symbol extraction"
    );

    Ok(SymbolsResponse {
        file_path: req.file_path,
        symbols: roots,
    })
}
