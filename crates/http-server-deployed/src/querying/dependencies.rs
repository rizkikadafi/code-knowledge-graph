use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use database::graph::relationship::RelationshipType;
use database::querying::{service::DatabaseQueryingService, QueryLibrary, QueryingService};
use gitaly::{GitalyClient, GitalyConfig};
use serde::Deserialize;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use tracing::info;

use crate::types::GitalyConnectionInfo;
use crate::{AppState, DATABASE_PATH};
#[derive(Debug, Deserialize)]
pub struct DependencyAnalysisRequest {
    repo_id: u64,
    package_name: String,
    version: Option<String>,
    #[serde(default)]
    gitaly: Option<GitalyConnectionInfo>,
    #[serde(default)]
    branch: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DependencyReference {
    file: String,
    line: i32,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DependencyDefinition {
    file: String,
    line: i32,
    symbol: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DependencyImport {
    file: String,
    start_line: i32,
    end_line: i32,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DependencyAnalysisResponse {
    package_name: String,
    version: Option<String>,
    imports: Vec<DependencyImport>,
    definitions: Vec<DependencyDefinition>,
    references: Vec<DependencyReference>,
}

pub async fn get_dependency_analysis(
    State(state): State<AppState>,
    Json(req): Json<DependencyAnalysisRequest>,
) -> impl IntoResponse {
    // Locate the database for this repo
    let db_path = if let Some(branch) = req.branch.as_deref() {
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

    let db_dir = db_path.to_string_lossy().to_string();
    // Build deeper queries using dynamic tokenized fuzzy matching
    let query_service = DatabaseQueryingService::new(state.database.clone());
    let db_path_buf = std::path::PathBuf::from(db_dir);

    info!("db_path_buf: {:?}", db_path_buf);

    let tokens = tokenize_package(&req.package_name);
    info!("extracted tokens: {:?}", tokens);
    // Build params for consolidated dependency fuzzy query
    let mut params = serde_json::Map::new();
    params.insert(
        "tokens".to_string(),
        serde_json::Value::Array(
            tokens
                .iter()
                .map(|t| serde_json::Value::String(t.clone()))
                .collect(),
        ),
    );
    params.insert("limit".to_string(), serde_json::Value::Number(200.into()));
    let dep_query = QueryLibrary::get_dependency_fuzzy_query();

    info!("executing query: {}", dep_query.query);
    info!("with params: {:?}", params);

    let mut imports: Vec<DependencyImport> = Vec::new();
    let definitions: Vec<DependencyDefinition> = Vec::new();
    let mut references: Vec<DependencyReference> = Vec::new();
    let mut import_pairs: HashSet<(String, String)> = HashSet::new();

    if let Ok(mut result) =
        query_service.execute_query(db_path_buf.clone(), dep_query.query, params)
    {
        while let Some(row) = result.next() {
            let file = row.get_string_value(0).unwrap_or_default(); // file_path
            let import_path = row.get_string_value(1).unwrap_or_default(); // import_path
            let name = row.get_string_value(2).unwrap_or_default(); // name
            let _alias = row.get_string_value(3).unwrap_or_default(); // alias
            let start_line = row.get_int_value(4).unwrap_or_default() as i32; // start_line
            let end_line = row.get_int_value(5).unwrap_or_default() as i32; // end_line

            // Use import_path if available, otherwise name
            let text = if !import_path.is_empty() {
                import_path.clone()
            } else {
                name.clone()
            };
            imports.push(DependencyImport {
                file,
                start_line,
                end_line,
                text,
                content: None,
            });

            if !import_path.is_empty() && !name.is_empty() {
                import_pairs.insert((import_path, name));
            }
        }
    }

    // Find references for each unique import (import_path, name)
    let calls_type_id = RelationshipType::Calls.as_string();
    let ambiguous_calls_type_id = RelationshipType::AmbiguouslyCalls.as_string();

    let refs_query = QueryLibrary::get_import_references_query();
    let mut ref_ranges: Vec<(usize, String, i32, i32)> = Vec::new();

    for (import_path, import_name) in &import_pairs {
        let mut ref_params = serde_json::Map::new();
        ref_params.insert(
            "import_path".to_string(),
            serde_json::Value::String(import_path.clone()),
        );
        ref_params.insert(
            "import_name".to_string(),
            serde_json::Value::String(import_name.clone()),
        );
        ref_params.insert(
            "calls_type_id".to_string(),
            serde_json::Value::String(calls_type_id.clone()),
        );
        ref_params.insert(
            "ambiguous_calls_type_id".to_string(),
            serde_json::Value::String(ambiguous_calls_type_id.clone()),
        );
        ref_params.insert("limit".to_string(), serde_json::Value::Number(200.into()));

        if let Ok(mut ref_result) =
            query_service.execute_query(db_path_buf.clone(), refs_query.query.clone(), ref_params)
        {
            while let Some(row) = ref_result.next() {
                let ref_file = row.get_string_value(0).unwrap_or_default();
                let ref_start_line = row.get_int_value(1).unwrap_or_default() as i32;
                let ref_end_line = row.get_int_value(2).unwrap_or_default() as i32;
                let ref_fqn = row.get_string_value(3).unwrap_or_default();

                let idx = references.len();
                references.push(DependencyReference {
                    file: ref_file.clone(),
                    line: ref_start_line,
                    text: ref_fqn,
                    content: None,
                });
                let effective_end = if ref_end_line > 0 {
                    ref_end_line
                } else {
                    ref_start_line
                };
                ref_ranges.push((idx, ref_file, ref_start_line, effective_end));
            }
        }
    }

    // If gitaly info was provided, fetch full files and slice content for imports and references
    let revision = req.branch.as_deref().unwrap_or("HEAD");

    if let Some(gi) = req.gitaly {
        let cfg = GitalyConfig {
            address: gi.address,
            storage_name: gi.storage,
            relative_path: gi.path,
            token: gi.token,
        };
        if let Ok(client) = GitalyClient::connect(&cfg).await {
            let mut file_cache: HashMap<String, String> = HashMap::new();

            // Populate imports content with start..=end slice
            for imp in &mut imports {
                let content = if let Some(cached) = file_cache.get(&imp.file) {
                    Some(cached.clone())
                } else {
                    match client
                        .get_file_at_revision(&cfg, revision, &imp.file, None)
                        .await
                    {
                        Ok(bytes) => {
                            let s = String::from_utf8_lossy(&bytes).to_string();
                            file_cache.insert(imp.file.clone(), s.clone());
                            Some(s)
                        }
                        Err(_) => None,
                    }
                };

                if let Some(full) = content {
                    let lines: Vec<&str> = full.lines().collect();
                    let total = lines.len() as i32;
                    let start =
                        (imp.start_line.max(1)).min(total.saturating_sub(1)).max(0) as usize;
                    let end_line = if imp.end_line > 0 {
                        imp.end_line
                    } else {
                        imp.start_line
                    };
                    let end = (end_line.max(1)).min(total.saturating_sub(1)).max(0) as usize;
                    if start <= end && start < lines.len() {
                        let slice = lines[start..=end].join("\n");
                        imp.content = Some(slice);
                    }
                }
            }

            // Populate references content with start..=end slice
            for (idx, ref_file, start_line, end_line) in ref_ranges {
                let content = if let Some(cached) = file_cache.get(&ref_file) {
                    Some(cached.clone())
                } else {
                    match client
                        .get_file_at_revision(&cfg, revision, &ref_file, None)
                        .await
                    {
                        Ok(bytes) => {
                            let s = String::from_utf8_lossy(&bytes).to_string();
                            file_cache.insert(ref_file.clone(), s.clone());
                            Some(s)
                        }
                        Err(_) => None,
                    }
                };

                if let Some(full) = content {
                    let lines: Vec<&str> = full.lines().collect();
                    let total = lines.len() as i32;
                    let start = (start_line.max(1)).min(total.saturating_sub(1)).max(0) as usize;
                    let end = (end_line.max(1)).min(total.saturating_sub(1)).max(0) as usize;
                    if start <= end && start < lines.len() {
                        let slice = lines[start..=end].join("\n");
                        if let Some(r) = references.get_mut(idx) {
                            r.content = Some(slice);
                        }
                    }
                }
            }
        }
    }

    let response = DependencyAnalysisResponse {
        package_name: req.package_name.clone(),
        version: req.version.clone(),
        imports,
        definitions,
        references,
    };
    info!("response: {:?}", response);

    (StatusCode::OK, Json(response)).into_response()
}

fn tokenize_package(package: &str) -> Vec<String> {
    let mut tokens: Vec<String> = package
        .split([':', '/'])
        .filter_map(|t| {
            let s = t.trim().to_lowercase();
            if s.len() >= 2 {
                Some(s)
            } else {
                None
            }
        })
        .collect();
    tokens.sort();
    tokens.dedup();
    tokens
}

// Note: consolidated query lives in QueryLibrary::get_dependency_fuzzy_query()
