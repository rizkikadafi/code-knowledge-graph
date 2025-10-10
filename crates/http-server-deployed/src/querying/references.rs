use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

use database::querying::{service::DatabaseQueryingService, QueryingService};

use crate::types::GitalyConnectionInfo;
use crate::{AppState, DATABASE_PATH};
use gitaly::{GitalyClient, GitalyConfig};

#[derive(Debug, Deserialize)]
pub struct ReferencesRequest {
    pub repo_id: u64,
    pub file_path: String,
    pub definition_id: u32,
    #[serde(default)]
    pub gitaly: Option<GitalyConnectionInfo>,
    #[serde(default)]
    pub branch: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ReferenceHit {
    pub source_fqn: String,
    pub source_file: String,
    pub source_start_line: i32,
    pub source_end_line: i32,
    pub start_line: i32,
    pub end_line: i32,
    pub target_fqn: Option<String>,
    pub target_import: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ReferencesResponse {
    pub file_path: String,
    pub definition_id: u32,
    pub references: Vec<ReferenceHit>,
}

pub async fn get_references(
    State(state): State<AppState>,
    Json(req): Json<ReferencesRequest>,
) -> impl IntoResponse {
    let resp = get_references_core(&state, req).await;
    (StatusCode::OK, Json(resp))
}

pub(crate) async fn get_references_core(
    state: &AppState,
    req: ReferencesRequest,
) -> ReferencesResponse {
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
    let querying = DatabaseQueryingService::new(state.database.clone());
    let revision = req.branch.as_deref().unwrap_or("HEAD");

    let query = r#"
        MATCH (src:DefinitionNode)-[r:DEFINITION_RELATIONSHIPS]->(dst:DefinitionNode)
        WHERE dst.id = $definition_id
        RETURN src.fqn,
               src.primary_file_path,
               COALESCE(r.source_start_line, src.start_line) AS s_start,
               COALESCE(r.source_end_line, src.end_line) AS s_end,
               dst.fqn AS target_fqn,
               '' AS target_import_path,
               '' AS target_import_name,
               r.source_start_line AS source_start_line,
               r.source_end_line AS source_end_line
        UNION
        MATCH (src:DefinitionNode)-[r:DEFINITION_RELATIONSHIPS]->(imp:ImportedSymbolNode)
        WHERE src.id = $definition_id
        RETURN src.fqn,
               src.primary_file_path,
               COALESCE(r.source_start_line, src.start_line) AS s_start,
               COALESCE(r.source_end_line, src.end_line) AS s_end,
               '' AS target_fqn,
               imp.import_path AS target_import_path,
               imp.name AS target_import_name,
               r.source_start_line AS source_start_line,
               r.source_end_line AS source_end_line
    "#;

    let mut params = serde_json::Map::new();
    params.insert(
        "definition_id".to_string(),
        serde_json::Value::Number((req.definition_id as i64).into()),
    );

    let mut hits: Vec<ReferenceHit> = Vec::new();
    match querying.execute_query(db_path_buf, query.to_string(), params) {
        Ok(mut result) => {
            while let Some(row) = result.next() {
                let source_fqn = match row.get_string_value(0) {
                    Ok(v) => v,
                    Err(e) => {
                        println!("[get_references] failed to read source_fqn: {}", e);
                        continue;
                    }
                };
                let source_file = match row.get_string_value(1) {
                    Ok(v) => v,
                    Err(e) => {
                        println!("[get_references] failed to read source_file: {}", e);
                        continue;
                    }
                };
                let start_line = match row.get_int_value(2) {
                    Ok(v) => match i32::try_from(v) {
                        Ok(i) => i,
                        Err(_) => {
                            println!("[get_references] start_line out of range: {}", v);
                            continue;
                        }
                    },
                    Err(e) => {
                        println!("[get_references] failed to read start_line: {}", e);
                        continue;
                    }
                };
                let end_line = match row.get_int_value(3) {
                    Ok(v) => match i32::try_from(v) {
                        Ok(i) => i,
                        Err(_) => {
                            println!("[get_references] end_line out of range: {}", v);
                            continue;
                        }
                    },
                    Err(e) => {
                        println!("[get_references] failed to read end_line: {}", e);
                        continue;
                    }
                };

                let target_fqn = row.get_string_value(4).ok();
                let target_import_path = row.get_string_value(5).ok();
                let target_import_name = row.get_string_value(6).ok();
                let target_import = match (target_import_path, target_import_name) {
                    (Some(path), Some(name)) if !path.is_empty() && !name.is_empty() => {
                        Some(format!("{}:{}", path, name))
                    }
                    (Some(path), _) if !path.is_empty() => Some(path),
                    _ => None,
                };

                let source_start_line = row.get_int_value(7).ok().map(|v| v as i32);
                let source_end_line = row.get_int_value(8).ok().map(|v| v as i32);

                hits.push(ReferenceHit {
                    source_start_line: source_start_line.unwrap_or(0),
                    source_end_line: source_end_line.unwrap_or(0),
                    source_fqn,
                    source_file,
                    start_line,
                    end_line,
                    target_fqn,
                    target_import,
                    content: None,
                });
            }
        }
        Err(e) => {
            println!("[get_references] ERROR executing references query: {}", e);
        }
    }

    // If gitaly info provided, fetch source slices only when both source_start_line and source_end_line are set
    if let Some(gi) = req.gitaly {
        let cfg = GitalyConfig {
            address: gi.address,
            storage_name: gi.storage,
            relative_path: gi.path,
            token: gi.token,
        };
        if let Ok(client) = GitalyClient::connect(&cfg).await {
            let mut file_cache: HashMap<String, String> = HashMap::new();
            for hit in &mut hits {
                if hit.source_start_line > 0 && hit.source_end_line > 0 {
                    let content = if let Some(cached) = file_cache.get(&hit.source_file) {
                        Some(cached.clone())
                    } else {
                        match client
                            .get_file_at_revision(&cfg, revision, &hit.source_file, None)
                            .await
                        {
                            Ok(bytes) => {
                                let s = String::from_utf8_lossy(&bytes).to_string();
                                file_cache.insert(hit.source_file.clone(), s.clone());
                                Some(s)
                            }
                            Err(_) => None,
                        }
                    };

                    if let Some(full) = content {
                        let lines: Vec<&str> = full.lines().collect();
                        let total = lines.len() as i32;
                        let start = (hit.source_start_line.max(1))
                            .min(total.saturating_sub(1))
                            .max(0) as usize;
                        let end = (hit.source_end_line.max(1))
                            .min(total.saturating_sub(1))
                            .max(0) as usize;
                        if start <= end && start < lines.len() {
                            let slice = lines[start..=end].join("\n");
                            hit.content = Some(slice);
                        }
                    }
                }
            }
        }
    }

    ReferencesResponse {
        file_path: req.file_path,
        definition_id: req.definition_id,
        references: hits,
    }
}
