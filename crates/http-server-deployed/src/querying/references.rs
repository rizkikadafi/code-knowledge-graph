use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use database::querying::{service::DatabaseQueryingService, QueryingService};
use gitaly::{GitalyClient, GitalyConfig};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use tracing::debug;

use crate::querying::path::resolve_project_database_path;
use crate::types::GitalyConnectionInfo;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ReferencesRequest {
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
    match handle_references(&state, req).await {
        Ok(response) => (StatusCode::OK, Json(response)).into_response(),
        Err(message) => (StatusCode::BAD_REQUEST, Json(json!({"error": message}))).into_response(),
    }
}

async fn handle_references(
    state: &AppState,
    req: ReferencesRequest,
) -> Result<ReferencesResponse, String> {
    let (project_id, db_path) = resolve_project_database_path(
        state,
        req.project_id,
        req.project_path.as_deref(),
        req.branch.as_deref(),
    )
    .await?;
    let db_path_buf = db_path;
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
    let mut result = querying
        .execute_query(db_path_buf.clone(), query.to_string(), params)
        .map_err(|e| format!("Query execution failed: {e}"))?;

    while let Some(row) = result.next() {
        let source_fqn = match row.get_string_value(0) {
            Ok(v) => v,
            Err(e) => {
                debug!(error = %e, "Failed to read source FQN");
                continue;
            }
        };
        let source_file = match row.get_string_value(1) {
            Ok(v) => v,
            Err(e) => {
                debug!(error = %e, "Failed to read source file");
                continue;
            }
        };
        let start_line = match row.get_int_value(2) {
            Ok(v) => match i32::try_from(v) {
                Ok(i) => i,
                Err(_) => continue,
            },
            Err(_) => continue,
        };
        let end_line = match row.get_int_value(3) {
            Ok(v) => match i32::try_from(v) {
                Ok(i) => i,
                Err(_) => continue,
            },
            Err(_) => continue,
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

    if let Some(gi) = req.gitaly {
        let cfg = GitalyConfig {
            address: gi.address,
            storage_name: gi.storage,
            relative_path: gi.path,
            token: gi.token,
        };
        if let Ok(client) = GitalyClient::connect(&cfg).await {
            enrich_with_source_content(&cfg, revision, &mut hits, &client).await;
        }
    }

    debug!(
        project_id,
        definition_id = req.definition_id,
        reference_count = hits.len(),
        "Reference lookup complete"
    );

    Ok(ReferencesResponse {
        file_path: req.file_path,
        definition_id: req.definition_id,
        references: hits,
    })
}

async fn enrich_with_source_content(
    cfg: &GitalyConfig,
    revision: &str,
    hits: &mut [ReferenceHit],
    client: &GitalyClient,
) {
    let mut file_cache: HashMap<String, String> = HashMap::new();
    for hit in hits {
        if hit.source_start_line <= 0 || hit.source_end_line <= 0 {
            continue;
        }

        let content = if let Some(cached) = file_cache.get(&hit.source_file) {
            Some(cached.clone())
        } else {
            match client
                .get_file_at_revision(cfg, revision, &hit.source_file, None)
                .await
            {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes).to_string();
                    file_cache.insert(hit.source_file.clone(), text.clone());
                    Some(text)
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
                hit.content = Some(lines[start..=end].join("\n"));
            }
        }
    }
}
