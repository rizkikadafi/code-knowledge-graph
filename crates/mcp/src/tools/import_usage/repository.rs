use std::path::{Path, PathBuf};
use std::sync::Arc;

use database::querying::{QueryLibrary, QueryingService};
use rmcp::model::ErrorCode;

#[derive(Debug, Clone)]
pub struct ImportHit {
    pub file_path: String,
    pub import_path: String,
    pub name: String,
    pub alias: String,
    pub start_line: i64,
    pub end_line: i64,
}

#[derive(Debug, Clone)]
pub struct ReferenceHit {
    pub file_path: String,
    pub start_line: i64,
    pub end_line: i64,
    pub fqn: String,
    pub def_start_line: i64,
}

pub struct ImportUsageRepository {
    querying_service: Arc<dyn QueryingService>,
}

impl ImportUsageRepository {
    pub fn new(querying_service: Arc<dyn QueryingService>) -> Self {
        Self { querying_service }
    }

    pub fn find_imports(
        &self,
        database_path: PathBuf,
        import_paths_exact: Vec<String>,
        file_filters: Option<&[String]>,
    ) -> Result<Vec<ImportHit>, rmcp::ErrorData> {
        let mut params = serde_json::Map::new();
        let lowercased: Vec<serde_json::Value> = import_paths_exact
            .into_iter()
            .map(|s| serde_json::Value::String(s.to_lowercase()))
            .collect();
        params.insert("paths_lc".to_string(), serde_json::Value::Array(lowercased));
        params.insert("limit".to_string(), serde_json::Value::Number(500.into()));

        let q = QueryLibrary::get_dependency_import_paths_query();
        let mut result = self
            .querying_service
            .execute_query(database_path, q.query, params)
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let mut hits = Vec::new();
        while let Some(row) = result.next() {
            let file_path = row.get_string_value(0).unwrap_or_default();
            if let Some(filters) = file_filters
                && !filters.is_empty() {
                    let mut matched = false;
                    for f in filters.iter() {
                        let file_path_path = Path::new(&file_path);
                        let filter_path = Path::new(f);
                        if file_path_path == filter_path || file_path_path.starts_with(filter_path)
                        {
                            matched = true;
                            break;
                        }
                    }
                    if !matched {
                        continue;
                    }
                }
            hits.push(ImportHit {
                file_path,
                import_path: row.get_string_value(1).unwrap_or_default(),
                name: row.get_string_value(2).unwrap_or_default(),
                alias: row.get_string_value(3).unwrap_or_default(),
                start_line: row.get_int_value(4).unwrap_or_default() + 1,
                end_line: row.get_int_value(5).unwrap_or_default() + 1,
            });
        }
        Ok(hits)
    }

    pub fn find_references_for_import(
        &self,
        database_path: PathBuf,
        import_path: &str,
        import_name: &str,
    ) -> Result<Vec<ReferenceHit>, rmcp::ErrorData> {
        use database::graph::{RelationshipType, RelationshipTypeMapping};
        let mapping = RelationshipTypeMapping::new();
        let calls_type_id = mapping.get_type_id(RelationshipType::Calls) as i64;
        let ambiguous_calls_type_id =
            mapping.get_type_id(RelationshipType::AmbiguouslyCalls) as i64;

        let q = if import_name.is_empty() {
            QueryLibrary::get_import_references_by_path_query()
        } else {
            QueryLibrary::get_import_references_query()
        };
        let mut params = serde_json::Map::new();
        params.insert(
            "import_path".to_string(),
            serde_json::Value::String(import_path.to_string()),
        );
        if !import_name.is_empty() {
            params.insert(
                "import_name".to_string(),
                serde_json::Value::String(import_name.to_string()),
            );
        }
        params.insert(
            "calls_type_id".to_string(),
            serde_json::Value::Number(calls_type_id.into()),
        );
        params.insert(
            "ambiguous_calls_type_id".to_string(),
            serde_json::Value::Number(ambiguous_calls_type_id.into()),
        );
        params.insert("limit".to_string(), serde_json::Value::Number(50.into()));

        let mut result = self
            .querying_service
            .execute_query(database_path, q.query, params)
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let mut hits = Vec::new();
        while let Some(row) = result.next() {
            hits.push(ReferenceHit {
                file_path: row.get_string_value(0).unwrap_or_default(),
                start_line: row.get_int_value(1).unwrap_or_default() + 1,
                end_line: row.get_int_value(2).unwrap_or_default() + 1,
                fqn: row.get_string_value(3).unwrap_or_default(),
                def_start_line: row.get_int_value(4).unwrap_or_default() + 1,
            });
        }
        Ok(hits)
    }
}
