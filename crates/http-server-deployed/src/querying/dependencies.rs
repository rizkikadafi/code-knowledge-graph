use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::Deserialize;
use serde::Serialize;
use tracing::info;
use database::querying::{QueryLibrary, QueryingService, service::DatabaseQueryingService};

use crate::{AppState, DATABASE_PATH};
#[derive(Debug, Deserialize)]
pub struct DependencyAnalysisRequest {
    repo_id: u64,
    package_name: String,
    version: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DependencyReference {
    file: String,
    line: i32,
    text: String,
}

#[derive(Debug, Serialize)]
pub struct DependencyDefinition {
    file: String,
    line: i32,
    symbol: String,
}

#[derive(Debug, Serialize)]
pub struct DependencyImport {
    file: String,
    line: i32,
    text: String,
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
    let db_path = state
        .data_root
        .nested_repo_base(req.repo_id)
        .join(DATABASE_PATH);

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
        serde_json::Value::Array(tokens.iter().map(|t| serde_json::Value::String(t.clone())).collect()),
    );
    params.insert("limit".to_string(), serde_json::Value::Number(200.into()));
    let dep_query = QueryLibrary::get_dependency_fuzzy_query();
    
    info!("executing query: {}", dep_query.query);
    info!("with params: {:?}", params);

    let mut imports: Vec<DependencyImport> = Vec::new();
    let definitions: Vec<DependencyDefinition> = Vec::new();
    let references: Vec<DependencyReference> = Vec::new();

    if let Ok(mut result) = query_service.execute_query(db_path_buf, dep_query.query, params) {
        while let Some(row) = result.next() {
            let file = row.get_string_value(0).unwrap_or_default(); // file_path
            let import_path = row.get_string_value(1).unwrap_or_default(); // import_path
            let name = row.get_string_value(2).unwrap_or_default(); // name
            let _alias = row.get_string_value(3).unwrap_or_default(); // alias
            let line = row.get_int_value(4).unwrap_or_default() as i32; // line_number
            
            // Use import_path if available, otherwise name
            let text = if !import_path.is_empty() { import_path } else { name };
            imports.push(DependencyImport { file, line, text });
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
        .split(|c| c == ':' || c == '/')
        .filter_map(|t| {
            let s = t.trim().to_lowercase();
            if s.len() >= 2 { Some(s) } else { None }
        })
        .collect();
    tokens.sort();
    tokens.dedup();
    tokens
}

// Note: consolidated query lives in QueryLibrary::get_dependency_fuzzy_query()



