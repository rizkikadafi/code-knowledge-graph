use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use database::graph::relationship::RelationshipType;
use database::querying::{service::DatabaseQueryingService, QueryLibrary, QueryingService};
use gitaly::{GitalyClient, GitalyConfig};
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use tracing::debug;

use crate::querying::path::resolve_project_database_path;
use crate::types::GitalyConnectionInfo;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct DependencyAnalysisRequest {
    #[serde(alias = "repo_id", alias = "projectId")]
    project_id: Option<u64>,
    #[serde(
        default,
        alias = "absolute_project_path",
        alias = "projectPath",
        alias = "project_path"
    )]
    project_path: Option<String>,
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
    match handle_dependency_analysis(&state, req).await {
        Ok(response) => (StatusCode::OK, Json(response)).into_response(),
        Err(message) => (StatusCode::BAD_REQUEST, Json(json!({"error": message}))).into_response(),
    }
}

async fn handle_dependency_analysis(
    state: &AppState,
    req: DependencyAnalysisRequest,
) -> Result<DependencyAnalysisResponse, String> {
    let (project_id, db_path) = resolve_project_database_path(
        state,
        req.project_id,
        req.project_path.as_deref(),
        req.branch.as_deref(),
    )
    .await?;
    let db_path_buf = db_path;
    let query_service = DatabaseQueryingService::new(state.database.clone());

    let tokens = tokenize_package(&req.package_name);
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
    let mut imports: Vec<DependencyImport> = Vec::new();
    let mut references: Vec<DependencyReference> = Vec::new();
    let definitions: Vec<DependencyDefinition> = Vec::new();
    let mut import_pairs: HashSet<(String, String)> = HashSet::new();

    if let Ok(mut result) =
        query_service.execute_query(db_path_buf.clone(), dep_query.query, params)
    {
        while let Some(row) = result.next() {
            let file = row.get_string_value(0).unwrap_or_default();
            let import_path = row.get_string_value(1).unwrap_or_default();
            let name = row.get_string_value(2).unwrap_or_default();
            let start_line = row.get_int_value(4).unwrap_or_default() as i32;
            let end_line = row.get_int_value(5).unwrap_or_default() as i32;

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
    } else {
        return Err("Failed to query dependency information".to_string());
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

    let revision = req.branch.as_deref().unwrap_or("HEAD");

    if let Some(gi) = req.gitaly {
        let cfg = GitalyConfig {
            address: gi.address,
            storage_name: gi.storage,
            relative_path: gi.path,
            token: gi.token,
        };
        if let Ok(client) = GitalyClient::connect(&cfg).await {
            enrich_imports_with_content(&cfg, revision, &mut imports, &client).await;
            enrich_references_with_content(&cfg, revision, &mut references, &ref_ranges, &client)
                .await;
        }
    }

    debug!(
        project_id,
        package_name = %req.package_name,
        import_count = imports.len(),
        reference_count = references.len(),
        "Dependency analysis completed"
    );

    Ok(DependencyAnalysisResponse {
        package_name: req.package_name,
        version: req.version,
        imports,
        definitions,
        references,
    })
}

async fn enrich_imports_with_content(
    cfg: &GitalyConfig,
    revision: &str,
    imports: &mut [DependencyImport],
    client: &GitalyClient,
) {
    let mut file_cache: HashMap<String, String> = HashMap::new();
    for import in imports {
        if let Some(content) = fetch_slice(
            cfg,
            revision,
            &import.file,
            import.start_line,
            import.end_line,
            &mut file_cache,
            client,
        )
        .await
        {
            import.content = Some(content);
        }
    }
}

async fn enrich_references_with_content(
    cfg: &GitalyConfig,
    revision: &str,
    references: &mut [DependencyReference],
    ranges: &[(usize, String, i32, i32)],
    client: &GitalyClient,
) {
    let mut file_cache: HashMap<String, String> = HashMap::new();
    for (idx, file, start, end) in ranges {
        if let Some(slice) =
            fetch_slice(cfg, revision, file, *start, *end, &mut file_cache, client).await
        {
            if let Some(reference) = references.get_mut(*idx) {
                reference.content = Some(slice);
            }
        }
    }
}

async fn fetch_slice(
    cfg: &GitalyConfig,
    revision: &str,
    file: &str,
    start_line: i32,
    end_line: i32,
    cache: &mut HashMap<String, String>,
    client: &GitalyClient,
) -> Option<String> {
    let content = if let Some(existing) = cache.get(file) {
        Some(existing.clone())
    } else {
        match client.get_file_at_revision(cfg, revision, file, None).await {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).to_string();
                cache.insert(file.to_string(), text.clone());
                Some(text)
            }
            Err(_) => None,
        }
    }?;

    let lines: Vec<&str> = content.lines().collect();
    let total = lines.len() as i32;
    let start_idx = (start_line.max(1)).min(total.saturating_sub(1)).max(0) as usize;
    let end_idx = (end_line.max(1)).min(total.saturating_sub(1)).max(0) as usize;
    if start_idx <= end_idx && start_idx < lines.len() {
        Some(lines[start_idx..=end_idx].join("\n"))
    } else {
        None
    }
}

fn tokenize_package(package_name: &str) -> Vec<String> {
    package_name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| token.to_string())
        .collect()
}
