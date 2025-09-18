use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use database::querying::{QueryLibrary, QueryingService};
use rmcp::model::{CallToolResult, Content, ErrorCode, JsonObject, Tool, object};
use serde_json::{Map, Value, json};
use workspace_manager::WorkspaceManager;

use crate::tools::file_reader_utils::read_file_chunks;
use crate::tools::types::{KnowledgeGraphTool, KnowledgeGraphToolInput};
use crate::tools::utils::get_database_path;
use crate::tools::xml::{ToXml, XmlBuilder};

const DEFAULT_LIMIT: u64 = 250;
const MAX_LIMIT: u64 = 1_000;

pub const LIST_API_ENDPOINTS_TOOL_NAME: &str = "list_api_endpoints";
const LIST_API_ENDPOINTS_TOOL_DESCRIPTION: &str = r#"Lists custom API endpoint nodes captured by the Knowledge Graph.

Behavior:
- Queries the knowledge graph for extracted API endpoints (e.g. Next.js routes).
- Returns method, route, file location, and definition details with source snippets.
- Allows optional filtering by HTTP method or route prefix.

Requirements:
- Provide the absolute filesystem path to the project root directory.

Optional Parameters:
- limit: Maximum number of endpoints to return (default 250, max 1000).
- methods: Array of HTTP methods (e.g. ["GET", "POST"]) to filter by.
- route_prefix: Only return endpoints whose route starts with this prefix.
- include_snippet: Whether to include code snippets for each definition (default true).
- import_path_contains: Only include endpoints whose implementation file imports a module whose path contains this substring.

Example:
{
  "project_absolute_path": "/Users/dev/projects/dub",
  "methods": ["GET", "POST"],
  "route_prefix": "/api/analytics"
}
"#;

#[derive(Debug)]
struct ListApiEndpointsInput {
    project_absolute_path: String,
    limit: u64,
    methods: Option<Vec<String>>,
    route_prefix: Option<String>,
    include_snippet: bool,
    import_path_contains: Option<String>,
}

impl TryFrom<JsonObject> for ListApiEndpointsInput {
    type Error = rmcp::ErrorData;

    fn try_from(params: JsonObject) -> Result<Self, Self::Error> {
        let input = KnowledgeGraphToolInput { params };
        let project_absolute_path = input.get_string("project_absolute_path")?.to_string();

        let limit = input
            .get_u64_optional("limit")
            .map(|value| value.min(MAX_LIMIT).max(1))
            .unwrap_or(DEFAULT_LIMIT);

        let methods = input
            .get_string_array_optional("methods")
            .map(|items| {
                items
                    .into_iter()
                    .map(|method| method.trim().to_uppercase())
                    .filter(|method| !method.is_empty())
                    .collect::<Vec<_>>()
            })
            .filter(|items| !items.is_empty());

        let route_prefix = input
            .params
            .get("route_prefix")
            .and_then(|value| value.as_str())
            .map(|prefix| prefix.trim().to_string())
            .filter(|prefix| !prefix.is_empty());

        let include_snippet = input
            .get_boolean_optional("include_snippet")
            .unwrap_or(true);

        let import_path_contains = input
            .params
            .get("import_path_contains")
            .and_then(|value| value.as_str())
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());

        Ok(Self {
            project_absolute_path,
            limit,
            methods,
            route_prefix,
            include_snippet,
            import_path_contains,
        })
    }
}

#[derive(Debug, Clone)]
struct DefinitionBlock {
    name: String,
    path: String,
    start_line: usize,
    end_line: usize,
    snippet: Option<String>,
}

#[derive(Debug, Clone)]
struct FileImport {
    name: String,
    import_path: String,
    alias: String,
    line_number: usize,
}

#[derive(Debug, Clone)]
struct ApiEndpointRecord {
    route: String,
    file_path: String,
    absolute_file_path: Option<String>,
    relationship: String,
    definition_type: String,
    definition: DefinitionBlock,
    imports: Vec<FileImport>,
}

#[derive(Debug)]
struct ListApiEndpointsOutput {
    endpoints: Vec<ApiEndpointRecord>,
    scanned_total: usize,
    applied_filters: Vec<String>,
}

impl ToXml for ListApiEndpointsOutput {
    fn to_xml(&self) -> Result<String, Box<dyn std::error::Error>> {
        let mut builder = XmlBuilder::new();

        builder.start_element("ToolResponse")?;
        builder.start_element("api-endpoints")?;
        builder.write_numeric_element("count", self.endpoints.len())?;
        builder.write_numeric_element("total-scanned", self.scanned_total)?;

        if !self.applied_filters.is_empty() {
            builder.write_cdata_element("filters", &self.applied_filters.join("; "))?;
        }

        for endpoint in &self.endpoints {
            builder.start_element("endpoint")?;
            builder.write_element("route", &endpoint.route)?;
            builder.write_element("file", &endpoint.file_path)?;
            builder.write_element("relationship", &endpoint.relationship)?;

            builder.start_element("definition")?;
            builder.write_element("name", &endpoint.definition.name)?;
            builder.write_element("type", &endpoint.definition_type)?;
            builder.start_element("file")?;
            builder.write_element("path", &endpoint.definition.path)?;
            builder.write_element(
                "start-line",
                &format!("L{}", endpoint.definition.start_line),
            )?;
            builder.write_element("end-line", &format!("L{}", endpoint.definition.end_line))?;
            builder.end_element("file")?;
            builder.write_optional_cdata_element("snippet", &endpoint.definition.snippet)?;
            builder.end_element("definition")?;

            builder.start_element("imports")?;
            for import in &endpoint.imports {
                builder.start_element("import")?;
                builder.write_element("path", &import.import_path)?;
                if !import.name.is_empty() {
                    builder.write_element("name", &import.name)?;
                }
                if !import.alias.is_empty() {
                    builder.write_element("alias", &import.alias)?;
                }
                builder.write_element("line", &format!("L{}", import.line_number))?;
                builder.end_element("import")?;
            }
            builder.end_element("imports")?;

            builder.end_element("endpoint")?;
        }

        builder.end_element("api-endpoints")?;

        let summary = if self.endpoints.is_empty() {
            "No API endpoints matched the current filters.".to_string()
        } else {
            format!(
                "Returned {} API endpoints (scanned {} custom nodes).",
                self.endpoints.len(),
                self.scanned_total
            )
        };
        builder.write_cdata_element("system-message", &summary)?;

        builder.end_element("ToolResponse")?;
        builder.finish()
    }
}

pub struct ListApiEndpointsTool {
    pub query_service: Arc<dyn QueryingService>,
    pub workspace_manager: Arc<WorkspaceManager>,
}

impl ListApiEndpointsTool {
    pub fn new(
        query_service: Arc<dyn QueryingService>,
        workspace_manager: Arc<WorkspaceManager>,
    ) -> Self {
        Self {
            query_service,
            workspace_manager,
        }
    }

    fn build_input_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "project_absolute_path": {
                    "type": "string",
                    "description": "Absolute path to the project root directory."
                },
                "limit": {
                    "type": "integer",
                    "description": "Maximum number of endpoints to return (default 250, max 1000).",
                    "minimum": 1,
                    "maximum": MAX_LIMIT,
                    "default": DEFAULT_LIMIT
                },
                "methods": {
                    "type": "array",
                    "description": "Optional list of HTTP methods to include (e.g. ['GET','POST']).",
                    "items": { "type": "string" }
                },
                "route_prefix": {
                    "type": "string",
                    "description": "Optional route prefix filter (e.g. '/api/analytics')."
                },
                "include_snippet": {
                    "type": "boolean",
                    "description": "Include a snippet from the definition file (default true).",
                    "default": true
                },
                "import_path_contains": {
                    "type": "string",
                    "description": "Optional substring filter applied to the file's import paths."
                }
            },
            "required": ["project_absolute_path"],
            "additionalProperties": false
        })
    }

    fn parse_metadata(metadata: &str) -> (String, String, String) {
        let mut method = String::new();
        let mut route_path = String::new();
        let mut file_path = String::new();

        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(metadata) {
            if let Some(Value::String(value)) = map.get("method") {
                method = value.trim().to_uppercase();
            }
            if let Some(Value::String(value)) = map.get("route_path") {
                route_path = value.trim().to_string();
            }
            if let Some(Value::String(value)) = map.get("file_path") {
                file_path = value.trim().to_string();
            }
        }

        (method, route_path, file_path)
    }

    fn normalize_route(route: &str) -> String {
        let mut normalized = route.trim().to_string();
        if normalized.is_empty() {
            return normalized;
        }
        if !normalized.starts_with('/') {
            normalized = format!("/{}", normalized);
        }
        while normalized.contains("//") {
            normalized = normalized.replace("//", "/");
        }
        normalized
    }

    fn should_include(
        method: &str,
        route: &str,
        methods_filter: &Option<Vec<String>>,
        route_prefix: &Option<String>,
    ) -> bool {
        if let Some(filter_methods) = methods_filter {
            if !filter_methods.iter().any(|candidate| candidate == method) {
                return false;
            }
        }

        if let Some(prefix) = route_prefix {
            if !route.starts_with(prefix) {
                return false;
            }
        }

        true
    }

    fn absolute_path_for_endpoint(project_root: &Path, endpoint: &ApiEndpointRecord) -> String {
        if let Some(abs) = &endpoint.absolute_file_path {
            abs.clone()
        } else {
            let joined = project_root.join(&endpoint.definition.path);
            joined
                .canonicalize()
                .unwrap_or(joined)
                .to_string_lossy()
                .to_string()
        }
    }

    fn fetch_file_imports(
        &self,
        database_path: &Path,
        file_path: &str,
    ) -> Result<Vec<FileImport>, rmcp::ErrorData> {
        let mut params = Map::new();
        params.insert(
            "file_path".to_string(),
            Value::String(file_path.to_string()),
        );
        params.insert("limit".to_string(), Value::Number(1000.into()));

        let query = QueryLibrary::get_file_imports_query();
        let mut result = self
            .query_service
            .execute_query(database_path.to_path_buf(), query.query, params)
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let mut imports = Vec::new();
        while let Some(row) = result.next() {
            let name = row.get_string_value(0).unwrap_or_default();
            let import_path = row.get_string_value(1).unwrap_or_default();
            let alias = row.get_string_value(2).unwrap_or_default();
            let line_number = row.get_int_value(3).unwrap_or_default().max(0) as usize + 1;

            imports.push(FileImport {
                name,
                import_path,
                alias,
                line_number,
            });
        }

        Ok(imports)
    }
}

impl KnowledgeGraphTool for ListApiEndpointsTool {
    fn name(&self) -> &str {
        LIST_API_ENDPOINTS_TOOL_NAME
    }

    fn to_mcp_tool(&self) -> Tool {
        Tool {
            name: Cow::Borrowed(LIST_API_ENDPOINTS_TOOL_NAME),
            description: Some(Cow::Borrowed(LIST_API_ENDPOINTS_TOOL_DESCRIPTION)),
            input_schema: Arc::new(object(self.build_input_schema())),
            output_schema: None,
            annotations: None,
        }
    }

    fn call(&self, params: JsonObject) -> Result<CallToolResult, rmcp::ErrorData> {
        let input = ListApiEndpointsInput::try_from(params)?;

        let project_root = Path::new(&input.project_absolute_path)
            .canonicalize()
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let database_path =
            get_database_path(&self.workspace_manager, &input.project_absolute_path)?;

        let mut query_params = Map::new();
        query_params.insert("limit".to_string(), Value::Number(input.limit.into()));

        let query = QueryLibrary::get_custom_nodes_query();
        let mut query_result = self
            .query_service
            .execute_query(database_path.clone(), query.query, query_params)
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let mut endpoints = Vec::new();
        let mut scanned_total = 0usize;

        while let Some(row) = query_result.next() {
            scanned_total += 1;

            let metadata_raw = row.get_string_value(9).unwrap_or_default();
            let (mut method, mut route_path, mut file_path) = Self::parse_metadata(&metadata_raw);

            if method.is_empty() {
                method = row
                    .get_string_value(2)
                    .unwrap_or_default()
                    .trim()
                    .to_uppercase();
            }

            if route_path.is_empty() {
                route_path = row.get_string_value(21).unwrap_or_default();
            }

            if file_path.is_empty() {
                file_path = row.get_string_value(21).unwrap_or_default();
            }

            let method = method.trim().to_uppercase();
            let route_path = Self::normalize_route(&route_path);

            if method.is_empty() || route_path.is_empty() {
                continue;
            }

            if !Self::should_include(&method, &route_path, &input.methods, &input.route_prefix) {
                continue;
            }

            let definition_path = row.get_string_value(21).unwrap_or_default();
            let definition_name = row.get_string_value(20).unwrap_or_default();
            let definition_type = row.get_string_value(25).unwrap_or_default();

            let start_line = row.get_int_value(28).unwrap_or_default().max(0) as usize + 1;
            let end_line = row.get_int_value(29).unwrap_or_default().max(0) as usize + 1;

            let file_rel = if !file_path.is_empty() {
                file_path.clone()
            } else {
                definition_path.clone()
            };

            let absolute_path = if file_rel.is_empty() {
                None
            } else {
                let candidate = PathBuf::from(&file_rel);
                let joined = if candidate.is_absolute() {
                    candidate
                } else {
                    project_root.join(&candidate)
                };
                let canonical = joined
                    .canonicalize()
                    .unwrap_or(joined)
                    .to_string_lossy()
                    .to_string();
                Some(canonical)
            };

            endpoints.push(ApiEndpointRecord {
                route: route_path,
                file_path: file_rel,
                absolute_file_path: absolute_path,
                relationship: row.get_string_value(36).unwrap_or_default(),
                definition_type,
                definition: DefinitionBlock {
                    name: definition_name,
                    path: definition_path,
                    start_line,
                    end_line,
                    snippet: None,
                },
                imports: Vec::new(),
            });
        }

        // Build snippet requests while preserving ordering of endpoints
        let mut snippet_requests = Vec::new();
        let mut snippet_indices = Vec::new();
        if input.include_snippet {
            for (idx, endpoint) in endpoints.iter().enumerate() {
                if let Some(abs) = &endpoint.absolute_file_path {
                    let start = endpoint.definition.start_line;
                    let end = endpoint.definition.end_line.max(start);
                    if start <= end {
                        snippet_requests.push((abs.clone(), start, end));
                        snippet_indices.push(idx);
                    }
                }
            }
        }

        if !snippet_requests.is_empty() {
            let results = if let Ok(handle) = tokio::runtime::Handle::try_current() {
                tokio::task::block_in_place(|| {
                    handle.block_on(async {
                        read_file_chunks(snippet_requests).await.map_err(|e| {
                            rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
                        })
                    })
                })?
            } else {
                let runtime = tokio::runtime::Runtime::new().map_err(|e| {
                    rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
                })?;
                runtime.block_on(async {
                    read_file_chunks(snippet_requests).await.map_err(|e| {
                        rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
                    })
                })?
            };

            for (index, snippet_result) in snippet_indices.into_iter().zip(results.into_iter()) {
                if let Ok(snippet) = snippet_result {
                    if let Some(endpoint) = endpoints.get_mut(index) {
                        endpoint.definition.snippet = Some(snippet.trim_end().to_string());
                    }
                }
            }
        }

        let mut import_cache: HashMap<String, Vec<FileImport>> = HashMap::new();
        let filter_lower = input
            .import_path_contains
            .as_ref()
            .map(|value| value.to_lowercase());
        let mut filtered_endpoints = Vec::new();

        for mut endpoint in endpoints.into_iter() {
            let abs_path = Self::absolute_path_for_endpoint(&project_root, &endpoint);
            if endpoint.absolute_file_path.is_none() {
                endpoint.absolute_file_path = Some(abs_path.clone());
            }

            let imports = if let Some(cached) = import_cache.get(&abs_path) {
                cached.clone()
            } else {
                let fetched = self.fetch_file_imports(database_path.as_path(), &abs_path)?;
                import_cache.insert(abs_path.clone(), fetched.clone());
                fetched
            };

            if let Some(filter) = &filter_lower {
                if !imports
                    .iter()
                    .any(|import| import.import_path.to_lowercase().contains(filter))
                {
                    continue;
                }
            }

            endpoint.imports = imports;
            filtered_endpoints.push(endpoint);
        }

        endpoints = filtered_endpoints;

        let applied_filters = {
            let mut filters = Vec::new();
            if let Some(methods) = &input.methods {
                filters.push(format!("methods={{{}}}", methods.join(", ")));
            }
            if let Some(prefix) = &input.route_prefix {
                filters.push(format!("route_prefix={}", prefix));
            }
            if let Some(import_filter) = &input.import_path_contains {
                filters.push(format!("import_path_contains={}", import_filter));
            }
            filters
        };

        let output = ListApiEndpointsOutput {
            scanned_total,
            endpoints,
            applied_filters,
        };

        let xml_output = output
            .to_xml_without_cdata()
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None))?;

        Ok(CallToolResult::success(vec![Content::text(xml_output)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_xml_includes_definition_block() {
        let record = ApiEndpointRecord {
            route: "/api/demo".to_string(),
            file_path: "app/api/demo/route.ts".to_string(),
            absolute_file_path: None,
            relationship: "ENDPOINT_DEFINED_BY".to_string(),
            definition_type: "Function".to_string(),
            definition: DefinitionBlock {
                name: "GET".to_string(),
                path: "app/api/demo/route.ts".to_string(),
                start_line: 10,
                end_line: 40,
                snippet: Some("export const GET = () => {}".to_string()),
            },
            imports: vec![FileImport {
                name: "prisma".to_string(),
                import_path: "@dub/prisma".to_string(),
                alias: String::new(),
                line_number: 7,
            }],
        };

        let output = ListApiEndpointsOutput {
            endpoints: vec![record.clone()],
            scanned_total: 1,
            applied_filters: vec!["methods={GET}".to_string()],
        };

        let xml = output.to_xml().expect("xml serializes");
        assert!(xml.contains("<endpoint>"));
        assert!(xml.contains("<definition>"));
        assert!(xml.contains("<route>/api/demo</route>"));
        assert!(xml.contains("ENDPOINT_DEFINED_BY"));
        assert!(xml.contains("<total-scanned>1</total-scanned>"));
        assert!(xml.contains("<start-line>L10</start-line>"));
        assert!(xml.contains("<end-line>L40</end-line>"));
        assert!(xml.contains("system-message"));
        assert!(xml.contains("<imports>"));
        assert!(xml.contains("@dub/prisma"));
    }
}
