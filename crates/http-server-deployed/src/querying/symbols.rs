use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use database::querying::{service::DatabaseQueryingService, QueryingService};

use crate::{AppState, DATABASE_PATH};

#[derive(Debug, Serialize, Deserialize)]
pub struct SymbolsRequest {
    pub repo_id: u64,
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
    println!(
        "[get_symbols] start: repo_id={}, file_path={}",
        req.repo_id, req.file_path
    );
    let db_path: PathBuf = if let Some(branch) = req.branch.as_deref() {
        state
            .data_root
            .branch_repo_base(req.repo_id, branch)
            .join(DATABASE_PATH)
    } else {
        state
            .data_root
            .nested_repo_base(req.repo_id)
            .join(DATABASE_PATH)
    };

    let db_path_str = db_path.to_string_lossy().to_string();
    let db_path_buf = PathBuf::from(db_path_str);
    println!("[get_symbols] resolved db_path={}", db_path_buf.display());
    let querying = DatabaseQueryingService::new(state.database.clone());

    // We'll collect nodes keyed by FQN and build relationships from queries below
    let mut nodes: HashMap<String, SymbolNode> = HashMap::new(); // key by fqn

    // 2) Fetch top-level definitions via FILE_RELATIONSHIPS (file -> definition)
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

    match querying.execute_query(db_path_buf.clone(), top_level_query.to_string(), top_params) {
        Ok(mut result) => {
            println!(
                "[get_symbols] loading top-level definitions via FILE_RELATIONSHIPS for file_path={}",
                req.file_path
            );
            let mut row_count: usize = 0;
            while let Some(row) = result.next() {
                // indices per query return order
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
                row_count += 1;
            }
            println!("[get_symbols] loaded top-level definitions: {}", row_count);
        }
        Err(e) => {
            println!(
                "[get_symbols] ERROR executing top-level file relationships query: {}",
                e
            );
        }
    }

    // 3) Fetch definition->definition relationships (children)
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

    match querying.execute_query(
        db_path_buf.clone(),
        child_rel_query.to_string(),
        child_params,
    ) {
        Ok(mut result) => {
            println!(
                "[get_symbols] loading definition relationships for file_path={}",
                req.file_path
            );
            let mut rel_count: usize = 0;
            while let Some(row) = result.next() {
                let src_fqn = row.get_string_value(0).unwrap_or_default();
                let src_name = row.get_string_value(2).unwrap_or_default();
                let src_kind = row.get_string_value(3).unwrap_or_default();
                let src_line = row.get_int_value(4).unwrap_or_default() as i32;

                let dst_fqn = row.get_string_value(5).unwrap_or_default();
                let dst_name = row.get_string_value(7).unwrap_or_default();
                let dst_kind = row.get_string_value(8).unwrap_or_default();
                let dst_start_line = row.get_int_value(9).unwrap_or_default() as i32;
                let _dst_end_line = row.get_int_value(10).unwrap_or_default() as i32;
                let src_id = row.get_uint_value(11).unwrap_or_default() as u32;
                let dst_id = row.get_uint_value(12).unwrap_or_default() as u32;

                // Ensure nodes exist with dedup by (fqn, line, end_line)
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

                // Record parent -> child relationship
                parents
                    .entry(src_fqn.clone())
                    .or_default()
                    .insert(dst_fqn.clone());
                seen_child.insert(dst_fqn);
                rel_count += 1;
            }
            println!(
                "[get_symbols] loaded definition relationships: {}",
                rel_count
            );
        }
        Err(e) => {
            println!(
                "[get_symbols] ERROR executing definition relationships query: {}",
                e
            );
        }
    }

    // 4) Build tree: roots = top-level definitions from FILE_RELATIONSHIPS
    let mut roots: Vec<SymbolNode> = Vec::new();
    for (fqn, node) in nodes.iter() {
        if top_level_fqns.contains(fqn) && !seen_child.contains(fqn) {
            roots.push(node.clone());
        }
    }
    println!("[get_symbols] root count computed: {}", roots.len());

    // attach children recursively
    fn attach_children(
        current: &mut SymbolNode,
        nodes: &HashMap<String, SymbolNode>,
        parents: &HashMap<String, HashSet<String>>,
    ) {
        println!("[attach_children] entering for fqn='{}'", current.fqn);
        if let Some(children) = parents.get(&current.fqn) {
            println!(
                "[attach_children] '{}' has {} direct children",
                current.fqn,
                children.len()
            );
            let mut built: Vec<SymbolNode> = children
                .iter()
                .filter_map(|c| nodes.get(c))
                .cloned()
                .collect();
            for child in &mut built {
                println!("[attach_children] recursing into child='{}'", child.fqn);
                attach_children(child, nodes, parents);
            }
            built.sort_by_key(|n| n.line);
            println!(
                "[attach_children] '{}' children attached and sorted by line (count={})",
                current.fqn,
                built.len()
            );
            current.children = built;
        } else {
            println!("[attach_children] '{}' has no children", current.fqn);
        }
    }

    for r in &mut roots {
        println!("[get_symbols] building subtree for root='{}'", r.fqn);
        attach_children(r, &nodes, &parents);
        println!(
            "[get_symbols] finished subtree for root='{}' with {} children",
            r.fqn,
            r.children.len()
        );
    }
    roots.sort_by_key(|n| n.line);
    println!(
        "[get_symbols] sorted roots by line; total roots={}",
        roots.len()
    );

    println!(
        "[get_symbols] done: returning symbols for file={}",
        req.file_path
    );
    (
        StatusCode::OK,
        Json(SymbolsResponse {
            file_path: req.file_path,
            symbols: roots,
        }),
    )
        .into_response()
}
