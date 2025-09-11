use std::borrow::Cow;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use database::kuzu::connection::KuzuConnection;
use database::kuzu::database::KuzuDatabase;
use rmcp::model::{CallToolResult, Content, ErrorCode, JsonObject, Tool, object};
use serde_json::{Map, Value, json};
use workspace_manager::WorkspaceManager;

use crate::tools::file_reader_utils::{find_matching_line_numbers_sync, read_file_chunks};
use crate::tools::types::KnowledgeGraphTool;

pub const GET_DEFINITION_TOOL_NAME: &str = "get_definition";
const GET_DEFINITION_TOOL_DESCRIPTION: &str = r#"Go to definition for callable symbols (methods/functions) referenced on a specific line.

Behavior:
- Returns type "Definition" when the symbol is defined in the workspace.
- Returns type "ImportedSymbol" when the symbol is external (best-matching import statement).

Requirements:
- Provide the exact line from the file (whitespace preserved).
- Specify the callable symbol name you want to resolve.

Java example:
File: src/main/java/com/example/User.java
Line: var name = user.getFirstName() + user.getLastName();
Call:
{ "file_path": "src/main/java/com/example/User.java", "line": "var name = user.getFirstName() + user.getLastName();", "symbol_name": "getFirstName" }"#;

pub struct GetDefinitionTool {
    database: Arc<KuzuDatabase>,
    workspace_manager: Arc<WorkspaceManager>,
}

impl GetDefinitionTool {
    pub fn new(database: Arc<KuzuDatabase>, workspace_manager: Arc<WorkspaceManager>) -> Self {
        Self {
            database,
            workspace_manager,
        }
    }

    fn resolve_paths(
        &self,
        input_file_path: &str,
    ) -> Result<(PathBuf, workspace_manager::ProjectInfo, String), rmcp::ErrorData> {
        // Try as absolute first
        let abs_path = if Path::new(input_file_path).is_absolute() {
            PathBuf::from(input_file_path)
        } else {
            // Try to find a project containing this relative path
            let mut found: Option<PathBuf> = None;
            for project in self.workspace_manager.list_all_projects() {
                let candidate = Path::new(&project.project_path).join(input_file_path);
                if candidate.exists() {
                    found = Some(candidate);
                    break;
                }
            }
            found.ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    format!(
                        "File not found in any registered project: {}",
                        input_file_path
                    ),
                    None,
                )
            })?
        };

        let abs_path_str = abs_path
            .canonicalize()
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;
        let abs_path_str = abs_path_str.to_string_lossy().to_string();

        let project_info = self
            .workspace_manager
            .get_project_for_file(&abs_path_str)
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    "File not found in workspace manager".to_string(),
                    None,
                )
            })?;

        let relative = Path::new(&abs_path_str)
            .strip_prefix(&project_info.project_path)
            .map_err(|_| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    "Failed to compute relative file path".to_string(),
                    None,
                )
            })?
            .to_string_lossy()
            .to_string();

        Ok((PathBuf::from(abs_path_str), project_info, relative))
    }

    fn find_symbol_col_ranges(&self, line: &str, symbol_name: &str) -> Vec<(i64, i64)> {
        if symbol_name.is_empty() || line.is_empty() {
            return Vec::new();
        }

        let mut ranges = Vec::new();
        let mut search_start = 0usize;
        while let Some(pos) = line[search_start..].find(symbol_name) {
            let start = search_start + pos;
            let end_inclusive = start + symbol_name.len() - 1;
            ranges.push((start as i64, end_inclusive as i64));
            search_start = end_inclusive + 1;
            if search_start >= line.len() {
                break;
            }
        }
        ranges
    }
}

impl KnowledgeGraphTool for GetDefinitionTool {
    fn name(&self) -> &str {
        GET_DEFINITION_TOOL_NAME
    }

    fn to_mcp_tool(&self) -> Tool {
        let input_schema = json!({
            "type": "object",
            "properties": {
                "file_path": {
                    "type": "string",
                    "description": "Absolute or project-relative path to the file that contains the symbol usage. Example: src/main/java/com/example/User.java"
                },
                "line": {
                    "type": "string",
                    "description": "Exact line of code copied from the file (whitespace must match). Example: var name = user.getFirstName() + user.getLastName();"
                },
                "symbol_name": {
                    "type": "string",
                    "description": "Callable symbol to resolve (method/function name). Example: getFirstName"
                }
            },
            "required": ["file_path", "line", "symbol_name"]
        });

        Tool {
            name: Cow::Borrowed(GET_DEFINITION_TOOL_NAME),
            description: Some(Cow::Borrowed(GET_DEFINITION_TOOL_DESCRIPTION)),
            input_schema: Arc::new(object(input_schema)),
            output_schema: None,
            annotations: None,
        }
    }

    fn call(&self, params: JsonObject) -> Result<CallToolResult, rmcp::ErrorData> {
        let file_path = params
            .get("file_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    "Missing file_path".to_string(),
                    None,
                )
            })?;

        let line = params.get("line").and_then(|v| v.as_str()).ok_or_else(|| {
            rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, "Missing line".to_string(), None)
        })?;

        let symbol_name = params
            .get("symbol_name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    "Missing symbol_name".to_string(),
                    None,
                )
            })?;

        let (abs_path, project_info, relative_file_path) = self.resolve_paths(file_path)?;

        // TODO: Convert all tools to async execution
        let matching_lines = find_matching_line_numbers_sync(abs_path.to_str().unwrap(), line)
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        if matching_lines.is_empty() {
            let result = json!({
                "definitions": []
            });
            return Ok(CallToolResult::success(vec![
                Content::json(result).unwrap(),
            ]));
        }

        // Read exact line contents via async chunks API (work around sync context)
        let abs_path_str = abs_path.to_str().unwrap().to_string();
        let line_chunks: Vec<(String, usize, usize)> = matching_lines
            .iter()
            .map(|l| (abs_path_str.clone(), *l, *l))
            .collect();
        let line_results = if line_chunks.is_empty() {
            Vec::new()
        } else if let Ok(handle) = tokio::runtime::Handle::try_current() {
            tokio::task::block_in_place(|| {
                handle.block_on(read_file_chunks(line_chunks)).map_err(|e| {
                    rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
                })
            })?
        } else {
            let rt = tokio::runtime::Runtime::new().map_err(|e| {
                rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
            })?;
            rt.block_on(read_file_chunks(line_chunks))
                .map_err(|e| rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None))?
        };

        // Relationship type ids for Calls and AmbiguouslyCalls
        let (calls_type_id, ambiguous_calls_type_id) = {
            use database::graph::{RelationshipType, RelationshipTypeMapping};
            let mapping = RelationshipTypeMapping::new();
            (
                mapping.get_type_id(RelationshipType::Calls) as i64,
                mapping.get_type_id(RelationshipType::AmbiguouslyCalls) as i64,
            )
        };

        // Query DB for definitions
        let database = self
            .database
            .get_or_create_database(&project_info.database_path.to_string_lossy(), None)
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INTERNAL_ERROR,
                    "Failed to get database for workspace".to_string(),
                    None,
                )
            })?;

        let conn = KuzuConnection::new(&database)
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None))?;

        // Prepare shared params
        let mut base_params = Map::new();
        base_params.insert(
            "primary_file_path".to_string(),
            Value::String(relative_file_path),
        );
        base_params.insert(
            "calls_type_ids".to_string(),
            Value::Array(vec![
                Value::from(calls_type_id),
                Value::from(ambiguous_calls_type_id),
            ]),
        );
        // Note: we filter by definition name in Rust after query to avoid per-query param coupling
        // We will compute column ranges for each matched line using the actual file content

        // Builders for the 4 queries
        let q_def_from_def = r#"
            MATCH (source:DefinitionNode {primary_file_path: $primary_file_path})-[r:DEFINITION_RELATIONSHIPS]->(target:DefinitionNode)
            WHERE r.type IN $calls_type_ids
              AND r.source_start_line IN $source_lines
              AND r.source_start_col <= $start_col AND r.source_end_col >= $end_col
            RETURN 
              'Definition' as target_type,
              CAST(target.id AS INT64) as target_id,
              target.name as name,
              target.fqn as fqn,
              target.primary_file_path as path,
              CAST(target.start_line AS INT64) as start_line,
              CAST(target.end_line AS INT64) as end_line,
              CAST(r.source_start_col AS INT64) as rel_start_col,
              CAST(r.source_end_col AS INT64) as rel_end_col,
              CAST(r.type AS INT64) as rel_type
            LIMIT 100
        "#;

        let q_imp_from_def = r#"
            MATCH (source:DefinitionNode {primary_file_path: $primary_file_path})-[r:DEFINITION_RELATIONSHIPS]->(target:ImportedSymbolNode)
            WHERE r.type IN $calls_type_ids
              AND r.source_start_line IN $source_lines
              AND r.source_start_col <= $start_col AND r.source_end_col >= $end_col
            RETURN 
              'ImportedSymbol' as target_type,
              CAST(target.id AS INT64) as target_id,
              COALESCE(target.name, '') as name,
              '' as fqn,
              target.file_path as path,
              CAST(target.start_line AS INT64) as start_line,
              CAST(target.end_line AS INT64) as end_line,
              CAST(r.source_start_col AS INT64) as rel_start_col,
              CAST(r.source_end_col AS INT64) as rel_end_col,
              CAST(r.type AS INT64) as rel_type
            LIMIT 100
        "#;

        let q_def_from_file = r#"
            MATCH (file:FileNode {path: $primary_file_path})-[r:DEFINITION_RELATIONSHIPS]->(target:DefinitionNode)
            WHERE r.type IN $calls_type_ids
              AND r.source_start_line IN $source_lines
              AND r.source_start_col <= $start_col AND r.source_end_col >= $end_col
            RETURN 
              'Definition' as target_type,
              CAST(target.id AS INT64) as target_id,
              target.name as name,
              target.fqn as fqn,
              target.primary_file_path as path,
              CAST(target.start_line AS INT64) as start_line,
              CAST(target.end_line AS INT64) as end_line,
              CAST(r.source_start_col AS INT64) as rel_start_col,
              CAST(r.source_end_col AS INT64) as rel_end_col,
              CAST(r.type AS INT64) as rel_type
            LIMIT 100
        "#;

        let q_imp_from_file = r#"
            MATCH (file:FileNode {path: $primary_file_path})-[r:DEFINITION_RELATIONSHIPS]->(target:ImportedSymbolNode)
            WHERE r.type IN $calls_type_ids
              AND r.source_start_line IN $source_lines
              AND r.source_start_col <= $start_col AND r.source_end_col >= $end_col
            RETURN 
              'ImportedSymbol' as target_type,
              CAST(target.id AS INT64) as target_id,
              COALESCE(target.name, '') as name,
              '' as fqn,
              target.file_path as path,
              CAST(target.start_line AS INT64) as start_line,
              CAST(target.end_line AS INT64) as end_line,
              CAST(r.source_start_col AS INT64) as rel_start_col,
              CAST(r.source_end_col AS INT64) as rel_end_col,
              CAST(r.type AS INT64) as rel_type
            LIMIT 100
        "#;

        // Aggregate raw hits across all queries and column ranges
        struct RawHit {
            target_type: String,
            id: String,
            name: String,
            fqn: String,
            path: String,
            start_line_db: i64,
            end_line_db: i64,
            rel_start_col: i64,
            rel_end_col: i64,
            rel_type_id: i64,
        }

        let mut raw_hits: Vec<RawHit> = Vec::new();

        let multiple_line_matches = matching_lines.len() > 1;
        let mut multiple_symbol_occurrences = false;

        for (idx, line_1) in matching_lines.iter().enumerate() {
            let db_line = (*line_1 as i64) - 1;
            let actual_line = match line_results.get(idx) {
                Some(Ok(s)) => s.as_str(),
                _ => continue,
            };
            let ranges = self.find_symbol_col_ranges(actual_line, symbol_name);
            if ranges.len() > 1 {
                multiple_symbol_occurrences = true;
            }
            for (start_col, end_col) in ranges {
                let mut params = base_params.clone();
                params.insert(
                    "source_lines".to_string(),
                    Value::Array(vec![Value::from(db_line)]),
                );
                params.insert("start_col".to_string(), Value::from(start_col));
                params.insert("end_col".to_string(), Value::from(end_col));

                for (is_def_query, q) in [
                    (true, q_def_from_def),
                    (false, q_imp_from_def),
                    (true, q_def_from_file),
                    (false, q_imp_from_file),
                ] {
                    let qr = conn.generic_query(q, params.clone()).map_err(|e| {
                        rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None)
                    })?;
                    for row in qr.result.iter() {
                        if row.len() < 10 {
                            continue;
                        }
                        let raw = RawHit {
                            target_type: row[0].to_string(),
                            id: row[1].to_string(),
                            name: row[2].to_string(),
                            fqn: row[3].to_string(),
                            path: row[4].to_string(),
                            start_line_db: row[5].to_string().parse().unwrap_or(0),
                            end_line_db: row[6].to_string().parse().unwrap_or(0),
                            rel_start_col: row[7].to_string().parse().unwrap_or(0),
                            rel_end_col: row[8].to_string().parse().unwrap_or(0),
                            rel_type_id: row[9].to_string().parse().unwrap_or(0),
                        };
                        // Filter Definition targets by exact name match (case-insensitive)
                        if is_def_query {
                            if raw.name.eq_ignore_ascii_case(symbol_name) {
                                raw_hits.push(raw);
                            }
                        } else {
                            raw_hits.push(raw);
                        }
                    }
                }
            }
        }

        // Dedupe/selection rules:
        // - Definition: keep unique by id (first occurrence)
        // - ImportedSymbol: keep unique by id with minimal (rel_end_col - rel_start_col)
        let mut best_import_by_id: std::collections::HashMap<String, RawHit> =
            std::collections::HashMap::new();
        let mut definition_seen: HashSet<String> = HashSet::new();
        let mut selected: Vec<RawHit> = Vec::new();

        for hit in raw_hits.into_iter() {
            if hit.target_type == "Definition" {
                if definition_seen.insert(hit.id.clone()) {
                    selected.push(hit);
                }
            } else if hit.target_type == "ImportedSymbol" {
                let width = hit.rel_end_col - hit.rel_start_col;
                if let Some(existing) = best_import_by_id.get(&hit.id) {
                    let existing_width = existing.rel_end_col - existing.rel_start_col;
                    if width < existing_width {
                        best_import_by_id.insert(hit.id.clone(), hit);
                    }
                } else {
                    best_import_by_id.insert(hit.id.clone(), hit);
                }
            }
        }

        // Append best imports after definitions (stable order not guaranteed across groups)
        for (_, hit) in best_import_by_id.into_iter() {
            selected.push(hit);
        }

        // Build final definitions and chunk inputs
        let mut definitions: Vec<serde_json::Map<String, Value>> = Vec::new();
        let mut chunks_input: Vec<(String, usize, usize)> = Vec::new();

        for hit in selected.into_iter() {
            let abs_target_path = Path::new(&project_info.project_path)
                .join(&hit.path)
                .to_string_lossy()
                .to_string();
            let start_line_1 = (hit.start_line_db + 1).max(1) as usize;
            let end_line_1 = (hit.end_line_db + 1).max(hit.start_line_db + 1) as usize;
            chunks_input.push((abs_target_path.clone(), start_line_1, end_line_1));

            let mut obj = serde_json::Map::new();
            obj.insert("type".to_string(), Value::String(hit.target_type));
            obj.insert("id".to_string(), Value::String(hit.id));
            obj.insert("name".to_string(), Value::String(hit.name));
            obj.insert("fqn".to_string(), Value::String(hit.fqn));
            obj.insert("primary_file_path".to_string(), Value::String(hit.path));
            obj.insert(
                "absolute_file_path".to_string(),
                Value::String(abs_target_path),
            );
            obj.insert("start_line".to_string(), Value::from(hit.start_line_db));
            obj.insert("end_line".to_string(), Value::from(hit.end_line_db));
            obj.insert("rel_start_col".to_string(), Value::from(hit.rel_start_col));
            obj.insert("rel_end_col".to_string(), Value::from(hit.rel_end_col));
            // Mark ambiguous when relationship type is AmbiguouslyCalls
            let is_ambiguous = hit.rel_type_id == ambiguous_calls_type_id;
            obj.insert("isAmbiguos".to_string(), Value::from(is_ambiguous));
            definitions.push(obj);
        }

        // Read all code chunks
        let chunks_results = if chunks_input.is_empty() {
            Vec::new()
        } else {
            // If we're inside a runtime, spawn a blocking task to await the async read
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                // Best-effort: use block_in_place to avoid blocking the reactor
                tokio::task::block_in_place(|| {
                    handle
                        .block_on(read_file_chunks(chunks_input))
                        .map_err(|e| {
                            rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
                        })
                })?
            } else {
                let rt = tokio::runtime::Runtime::new().map_err(|e| {
                    rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
                })?;
                rt.block_on(read_file_chunks(chunks_input)).map_err(|e| {
                    rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
                })?
            }
        };

        // Attach code to definitions in order
        let enriched: Vec<Value> = definitions
            .into_iter()
            .enumerate()
            .map(|(i, mut obj)| {
                if let Some(code_res) = chunks_results.get(i) {
                    match code_res {
                        Ok(code) => {
                            obj.insert("code".to_string(), Value::String(code.clone()));
                        }
                        Err(err) => {
                            obj.insert("code_error".to_string(), Value::String(err.to_string()));
                        }
                    }
                }
                Value::Object(obj)
            })
            .collect();

        let mut top = serde_json::Map::new();
        top.insert("definitions".to_string(), Value::Array(enriched));

        if multiple_line_matches || multiple_symbol_occurrences {
            let mut parts = Vec::new();
            if multiple_line_matches {
                parts.push(format!(
                    "Multiple lines matched this code ({}).",
                    matching_lines.len()
                ));
            }
            if multiple_symbol_occurrences {
                parts.push("Multiple occurrences of the symbol on the line.".to_string());
            }
            top.insert("system_message".to_string(), Value::String(parts.join(" ")));
        }

        let result = Value::Object(top);
        Ok(CallToolResult::success(vec![
            Content::json(result).unwrap(),
        ]))
    }
}
