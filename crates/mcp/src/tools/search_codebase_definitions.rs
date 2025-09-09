use std::{borrow::Cow, cmp::max, path::PathBuf, sync::Arc};

use database::querying::QueryLibrary;
use rmcp::model::{CallToolResult, Content, ErrorCode, Tool, object};
use serde_json::{Map, Value, json};
use tokio::time::{Duration, timeout};

use crate::tools::{
    file_reader_utils::read_file_chunks,
    types::{KnowledgeGraphTool, KnowledgeGraphToolInput},
    utils::get_database_path,
};
use workspace_manager::WorkspaceManager;

pub const SEARCH_CODEBASE_DEFINITIONS_TOOL_NAME: &str = "search_codebase_definitions";
const SEARCH_CODEBASE_DEFINITIONS_TOOL_DESCRIPTION: &str = "
Efficiently searches the codebase for functions, classes, methods, constants, interfaces that contain one or more search terms. \
Start with an overview of the signatures, then drill down into the full implementation bodies if needed. \
Returns the definition signatures with optional full implementation bodies. \
Supports exact matches, partial matches, and case-sensitive/insensitive search modes. \
Use this tool for code exploration, refactoring, debugging, and understanding code structure.
";

#[derive(Debug, Clone)]
pub struct ResultItem {
    pub name: String,
    pub fqn: String,
    pub definition_type: String,
    pub location: String,
    pub context: Option<String>,
    pub body: Option<String>,
}

#[derive(Debug)]
struct SearchError {
    pub message: String,
    pub source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for SearchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|e| &**e as &(dyn std::error::Error + 'static))
    }
}

impl From<SearchError> for rmcp::ErrorData {
    fn from(err: SearchError) -> Self {
        rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, err.message, None)
    }
}

// Configuration constants
const DEFAULT_LIMIT: u64 = 10;
const DEFAULT_INCLUDE_FULL_BODY: bool = false;
const MAX_LIMIT: u64 = 50;
const MIN_LIMIT: u64 = 1;

const DEFAULT_CONTEXT_LINES: usize = 1;
const MIN_CONTEXT_LINES: usize = 1;

const FILE_READ_TIMEOUT_SECONDS: u64 = 10;

pub struct SearchCodebaseDefinitionsTool {
    pub query_service: Arc<dyn database::querying::QueryingService>,
    pub workspace_manager: Arc<WorkspaceManager>,
}

impl SearchCodebaseDefinitionsTool {
    pub fn new(
        query_service: Arc<dyn database::querying::QueryingService>,
        workspace_manager: Arc<WorkspaceManager>,
    ) -> Self {
        Self {
            query_service,
            workspace_manager,
        }
    }

    /// Executes database queries and populates file content in one clean step
    async fn search_and_populate_content(
        &self,
        database_path: &PathBuf,
        search_terms: &[String],
        context_lines_before_definition: usize,
        context_lines_after_definition: usize,
        limit: u64,
        include_full_body: bool,
    ) -> Result<Vec<ResultItem>, SearchError> {
        // Collect all database results first
        let mut query_results = Vec::with_capacity(limit as usize);
        let per_term_limit = (limit as f64 / search_terms.len() as f64).ceil() as u64;

        for search_term in search_terms {
            if query_results.len() >= limit as usize {
                break;
            }

            let query = QueryLibrary::get_search_definitions_query();
            let mut query_params = Map::new();
            query_params.insert(
                "search_term".to_string(),
                Value::String(search_term.clone()),
            );
            query_params.insert("limit".to_string(), Value::Number(per_term_limit.into()));

            let mut query_result = self
                .query_service
                .execute_query(database_path.clone(), query.query, query_params)
                .map_err(|e| SearchError {
                    message: format!("Database query failed for term '{}': {}.", search_term, e),
                    source: None,
                })?;

            while let Some(row) = query_result.next() {
                if query_results.len() >= limit as usize {
                    break;
                }

                let name = row.get_string_value(0).unwrap_or_default();
                let fqn = row.get_string_value(1).unwrap_or_default();
                let definition_type = row.get_string_value(2).unwrap_or_default();
                let primary_file_path = row.get_string_value(3).unwrap_or_default();
                let start_line = row.get_int_value(4).unwrap_or(0) as usize;
                let end_line = row.get_int_value(5).unwrap_or(0) as usize;

                query_results.push((
                    name,
                    fqn,
                    definition_type,
                    primary_file_path,
                    start_line,
                    end_line,
                ));
            }
        }

        if query_results.is_empty() {
            return Ok(Vec::new());
        }

        // Prepare file chunks to read (with deduplication)
        let file_chunks: Vec<(String, usize, usize)> = query_results
            .iter()
            .map(|(_, _, _, file_path, start_line, end_line)| {
                if include_full_body {
                    (file_path.clone(), *start_line, *end_line)
                } else {
                    let context_start = max(
                        start_line.saturating_sub(context_lines_before_definition),
                        1,
                    );
                    let context_end = max(start_line + context_lines_after_definition, *end_line);
                    (file_path.clone(), context_start, context_end)
                }
            })
            .collect();

        // Read all files concurrently
        let file_contents = timeout(
            Duration::from_secs(FILE_READ_TIMEOUT_SECONDS),
            read_file_chunks(file_chunks),
        )
        .await
        .map_err(|_| SearchError {
            message: "File reading operation timed out.".to_string(),
            source: None,
        })?
        .map_err(|e| SearchError {
            message: format!("Failed to read file chunks: {}.", e),
            source: None,
        })?;

        // Build final results with content
        let results: Vec<ResultItem> = query_results
            .into_iter()
            .zip(file_contents.into_iter())
            .map(
                |(
                    (name, fqn, definition_type, file_path, start_line, end_line),
                    content_result,
                )| {
                    let file_content = content_result.ok();
                    ResultItem {
                        name,
                        fqn,
                        definition_type,
                        location: format!("{}:L{}-{}", file_path, start_line, end_line),
                        context: if include_full_body {
                            None
                        } else {
                            file_content.clone()
                        },
                        body: if include_full_body {
                            file_content
                        } else {
                            None
                        },
                    }
                },
            )
            .collect();

        Ok(results)
    }
}

impl KnowledgeGraphTool for SearchCodebaseDefinitionsTool {
    fn name(&self) -> &str {
        SEARCH_CODEBASE_DEFINITIONS_TOOL_NAME
    }

    fn to_mcp_tool(&self) -> Tool {
        let input_schema = json!({
            "type": "object",
            "properties": {
                "search_terms": {
                    "type": "array",
                    "description": "The texts, function names, variable names, or patterns to search for",
                    "items": {
                        "type": "string"
                    }
                },
                "include_full_body": {
                    "type": "boolean",
                    "description": "Whether to include the complete implementation/body of found definitions. If true, returns full function bodies, class implementations, etc. If false, returns only signatures/declarations. Takes precedence over context lines.",
                    "default": DEFAULT_INCLUDE_FULL_BODY
                },
                "context_lines_before_definition": {
                    "type": "number",
                    "description": "The number of lines of code before the definition to include. This parameter is ignored if `include_full_body` is true.",
                    "default": DEFAULT_CONTEXT_LINES,
                    "minimum": MIN_CONTEXT_LINES,
                },
                "context_lines_after_definition": {
                    "type": "number",
                    "description": "The number of lines of code after the definition to include. This parameter is ignored if `include_full_body` is true.",
                    "default": DEFAULT_CONTEXT_LINES,
                    "minimum": MIN_CONTEXT_LINES,
                },
                "project_absolute_path": {
                    "type": "string",
                    "description": "The absolute path to the current project directory."
                },
                "limit": {
                    "type": "number",
                    "description": "The maximum number of results to return",
                    "default": DEFAULT_LIMIT,
                    "minimum": MIN_LIMIT,
                    "maximum": MAX_LIMIT
                }
            },
            "required": ["search_terms", "project_absolute_path"],
        });

        Tool {
            name: Cow::Borrowed(SEARCH_CODEBASE_DEFINITIONS_TOOL_NAME),
            description: Some(Cow::Borrowed(SEARCH_CODEBASE_DEFINITIONS_TOOL_DESCRIPTION)),
            input_schema: Arc::new(object(input_schema)),
            output_schema: None,
            annotations: None,
        }
    }

    fn call(
        &self,
        params: rmcp::model::JsonObject,
    ) -> Result<rmcp::model::CallToolResult, rmcp::ErrorData> {
        let input = KnowledgeGraphToolInput { params };

        // Extract and validate parameters with better error messages
        let search_terms = input.get_string_array("search_terms")?;
        let project_absolute_path = input.get_string("project_absolute_path")?;

        let limit = input
            .get_u64("limit")
            .unwrap_or(DEFAULT_LIMIT)
            .clamp(MIN_LIMIT, MAX_LIMIT);
        let include_full_body = input
            .get_boolean("include_full_body")
            .unwrap_or(DEFAULT_INCLUDE_FULL_BODY);
        let context_lines_before_definition = input
            .get_usize("context_lines_before_definition")
            .unwrap_or(DEFAULT_CONTEXT_LINES)
            .clamp(MIN_CONTEXT_LINES, usize::MAX);
        let context_lines_after_definition = input
            .get_usize("context_lines_after_definition")
            .unwrap_or(DEFAULT_CONTEXT_LINES)
            .clamp(MIN_CONTEXT_LINES, usize::MAX);

        let database_path = get_database_path(&self.workspace_manager, project_absolute_path)?;

        // Execute the search with proper async runtime
        let rt = tokio::runtime::Handle::current();
        let results = rt.block_on(async {
            self.search_and_populate_content(
                &database_path,
                &search_terms,
                context_lines_before_definition,
                context_lines_after_definition,
                limit,
                include_full_body,
            )
            .await
        })?;

        // Convert results to JSON content
        let mut content = Vec::with_capacity(results.len());
        for item in results {
            let json_value = json!({
                "name": item.name,
                "fqn": item.fqn,
                "definition_type": item.definition_type,
                "location": item.location,
                "context": item.context,
                "body": item.body
            });

            content.push(Content::json(json_value).map_err(|e| {
                rmcp::ErrorData::new(
                    ErrorCode::INTERNAL_ERROR,
                    format!("Failed to serialize result to JSON: {}.", e),
                    None,
                )
            })?);
        }

        Ok(CallToolResult::success(content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use database::testing::MockQueryingService;
    use std::sync::Arc;
    use tempfile::TempDir;
    use testing::repository::TestRepository;

    fn create_test_workspace_manager() -> (Arc<WorkspaceManager>, String) {
        let temp_workspace_dir = TempDir::new().unwrap();
        let workspace_path = temp_workspace_dir.path().join("test_workspace");
        std::fs::create_dir_all(&workspace_path).unwrap();

        let test_project_path = workspace_path.join("test_project");
        TestRepository::new(&test_project_path, Some("test-repo"));

        let temp_data_dir = TempDir::new().unwrap();
        let manager = Arc::new(
            WorkspaceManager::new_with_directory(temp_data_dir.path().to_path_buf()).unwrap(),
        );

        manager.register_workspace_folder(&workspace_path).unwrap();

        let projects = manager.list_all_projects();
        let project_path = projects[0].project_path.clone();

        (manager, project_path)
    }

    #[test]
    fn test_search_codebase_with_multiple_search_terms() {
        let search_results_1 = vec![vec![
            "1".to_string(),
            "DefinitionNode".to_string(),
            "UserModel".to_string(),
            "app/models/user_model.rb".to_string(),
            "".to_string(),
            "".to_string(),
            "app.models.user_model.UserModel".to_string(),
            "class".to_string(),
            "".to_string(),
            "".to_string(),
            "4".to_string(),
            "100".to_string(),
            "200".to_string(),
            "1".to_string(),
            "".to_string(),
            "".to_string(),
            "".to_string(),
        ]];

        let search_results_2 = vec![vec![
            "2".to_string(),
            "FileNode".to_string(),
            "base_model.rb".to_string(),
            "app/models/base_model.rb".to_string(),
            "/project/app/models/base_model.rb".to_string(),
            "test-repo".to_string(),
            "".to_string(),
            "".to_string(),
            "ruby".to_string(),
            "rb".to_string(),
            "0".to_string(),
            "0".to_string(),
            "0".to_string(),
            "0".to_string(),
            "".to_string(),
            "".to_string(),
            "".to_string(),
        ]];

        let column_names = vec![
            "id".to_string(),
            "node_type".to_string(),
            "name".to_string(),
            "path".to_string(),
            "absolute_path".to_string(),
            "repository_name".to_string(),
            "fqn".to_string(),
            "definition_type".to_string(),
            "language".to_string(),
            "extension".to_string(),
            "start_line".to_string(),
            "primary_start_byte".to_string(),
            "primary_end_byte".to_string(),
            "total_locations".to_string(),
            "import_type".to_string(),
            "import_path".to_string(),
            "import_alias".to_string(),
        ];

        let mock_query_service = MockQueryingService::new()
            .with_return_data(column_names.clone(), search_results_2)
            .with_return_data(column_names, search_results_1);

        let (workspace_manager, project_path) = create_test_workspace_manager();
        let tool =
            SearchCodebaseDefinitionsTool::new(Arc::new(mock_query_service), workspace_manager);

        let mut params = Map::new();
        params.insert(
            "project_absolute_path".to_string(),
            Value::String(project_path),
        );
        params.insert(
            "search_terms".to_string(),
            Value::Array(vec![
                Value::String("UserModel".to_string()),
                Value::String("BaseModel".to_string()),
            ]),
        );
        params.insert("limit".to_string(), Value::Number(100.into()));

        let result = tool.call(params).unwrap();
        assert!(result.content.is_some());
        let content = result.content.unwrap();
        assert_eq!(content.len(), 2); // Two search terms, two results

        // Verify first result contains UserModel
        let first_result = &content[0];
        let first_json: Value =
            serde_json::from_str(&first_result.raw.as_text().unwrap().text).unwrap();
        let first_array = first_json.as_array().unwrap();
        assert_eq!(first_array.len(), 1);
        let first_item = &first_array[0];
        assert_eq!(first_item["name"], "UserModel");
        assert_eq!(first_item["node_type"], "DefinitionNode");

        // Verify second result contains BaseModel
        let second_result = &content[1];
        let second_json: Value =
            serde_json::from_str(&second_result.raw.as_text().unwrap().text).unwrap();
        let second_array = second_json.as_array().unwrap();
        assert_eq!(second_array.len(), 1);
        let second_item = &second_array[0];
        assert_eq!(second_item["name"], "base_model.rb");
        assert_eq!(second_item["node_type"], "FileNode");
    }

    #[test]
    fn test_search_codebase_with_single_search_term() {
        let search_results = vec![
            vec![
                "1".to_string(),
                "DefinitionNode".to_string(),
                "UserModel".to_string(),
                "app/models/user_model.rb".to_string(),
                "".to_string(),
                "".to_string(),
                "app.models.user_model.UserModel".to_string(),
                "class".to_string(),
                "".to_string(),
                "".to_string(),
                "4".to_string(),
                "100".to_string(),
                "200".to_string(),
                "1".to_string(),
                "".to_string(),
                "".to_string(),
                "".to_string(),
            ],
            vec![
                "2".to_string(),
                "DefinitionNode".to_string(),
                "full_name".to_string(),
                "app/models/user_model.rb".to_string(),
                "".to_string(),
                "".to_string(),
                "app.models.user_model.UserModel.full_name".to_string(),
                "method".to_string(),
                "".to_string(),
                "".to_string(),
                "5".to_string(),
                "150".to_string(),
                "180".to_string(),
                "1".to_string(),
                "".to_string(),
                "".to_string(),
                "".to_string(),
            ],
        ];

        let column_names = vec![
            "id".to_string(),
            "node_type".to_string(),
            "name".to_string(),
            "path".to_string(),
            "absolute_path".to_string(),
            "repository_name".to_string(),
            "fqn".to_string(),
            "definition_type".to_string(),
            "language".to_string(),
            "extension".to_string(),
            "start_line".to_string(),
            "primary_start_byte".to_string(),
            "primary_end_byte".to_string(),
            "total_locations".to_string(),
            "import_type".to_string(),
            "import_path".to_string(),
            "import_alias".to_string(),
        ];

        let mock_query_service =
            MockQueryingService::new().with_return_data(column_names, search_results);

        let (workspace_manager, project_path) = create_test_workspace_manager();
        let tool =
            SearchCodebaseDefinitionsTool::new(Arc::new(mock_query_service), workspace_manager);

        let mut params = Map::new();
        params.insert(
            "project_absolute_path".to_string(),
            Value::String(project_path),
        );
        params.insert(
            "search_terms".to_string(),
            Value::Array(vec![Value::String("UserModel".to_string())]),
        );

        let result = tool.call(params).unwrap();
        assert!(result.content.is_some());
        let content = result.content.unwrap();
        assert_eq!(content.len(), 1); // One search term, one result

        let first_result = &content[0];
        let first_json: Value =
            serde_json::from_str(&first_result.raw.as_text().unwrap().text).unwrap();
        let first_array = first_json.as_array().unwrap();
        assert_eq!(first_array.len(), 2); // Two matching nodes found

        // Verify first match
        let first_item = &first_array[0];
        assert_eq!(first_item["name"], "UserModel");
        assert_eq!(first_item["node_type"], "DefinitionNode");
        assert_eq!(first_item["definition_type"], "class");

        // Verify second match
        let second_item = &first_array[1];
        assert_eq!(second_item["name"], "full_name");
        assert_eq!(second_item["node_type"], "DefinitionNode");
        assert_eq!(second_item["definition_type"], "method");
    }

    #[test]
    fn test_search_codebase_with_no_search_terms() {
        let mock_query_service = MockQueryingService::new();
        let (workspace_manager, project_path) = create_test_workspace_manager();
        let tool =
            SearchCodebaseDefinitionsTool::new(Arc::new(mock_query_service), workspace_manager);

        let mut params = Map::new();
        params.insert(
            "project_absolute_path".to_string(),
            Value::String(project_path),
        );
        params.insert("search_terms".to_string(), Value::Array(vec![]));

        let result = tool.call(params).unwrap();
        assert!(result.content.is_some());
        let content = result.content.unwrap();
        assert_eq!(content.len(), 0); // No search terms, no results
    }

    #[test]
    fn test_search_codebase_hits_limit() {
        // Create search results - first query returns 1 result, second would return 2 more
        let search_results_1 = vec![vec![
            "1".to_string(),
            "DefinitionNode".to_string(),
            "UserModel1".to_string(),
            "app/models/user_model1.rb".to_string(),
            "".to_string(),
            "".to_string(),
            "app.models.user_model1.UserModel1".to_string(),
            "class".to_string(),
            "".to_string(),
            "".to_string(),
            "4".to_string(),
            "100".to_string(),
            "200".to_string(),
            "1".to_string(),
            "".to_string(),
            "".to_string(),
            "".to_string(),
        ]];

        let search_results_2 = vec![
            vec![
                "2".to_string(),
                "DefinitionNode".to_string(),
                "AnotherModel1".to_string(),
                "app/models/another_model1.rb".to_string(),
                "".to_string(),
                "".to_string(),
                "app.models.another_model1.AnotherModel1".to_string(),
                "class".to_string(),
                "".to_string(),
                "".to_string(),
                "5".to_string(),
                "300".to_string(),
                "400".to_string(),
                "1".to_string(),
                "".to_string(),
                "".to_string(),
                "".to_string(),
            ],
            vec![
                "3".to_string(),
                "DefinitionNode".to_string(),
                "AnotherModel2".to_string(),
                "app/models/another_model2.rb".to_string(),
                "".to_string(),
                "".to_string(),
                "app.models.another_model2.AnotherModel2".to_string(),
                "class".to_string(),
                "".to_string(),
                "".to_string(),
                "6".to_string(),
                "500".to_string(),
                "600".to_string(),
                "1".to_string(),
                "".to_string(),
                "".to_string(),
                "".to_string(),
            ],
        ];

        let column_names = vec![
            "id".to_string(),
            "node_type".to_string(),
            "name".to_string(),
            "path".to_string(),
            "absolute_path".to_string(),
            "repository_name".to_string(),
            "fqn".to_string(),
            "definition_type".to_string(),
            "language".to_string(),
            "extension".to_string(),
            "start_line".to_string(),
            "primary_start_byte".to_string(),
            "primary_end_byte".to_string(),
            "total_locations".to_string(),
            "import_type".to_string(),
            "import_path".to_string(),
            "import_alias".to_string(),
        ];

        let mock_query_service = MockQueryingService::new()
            .with_return_data(column_names.clone(), search_results_2)
            .with_return_data(column_names, search_results_1);

        let (workspace_manager, project_path) = create_test_workspace_manager();
        let tool =
            SearchCodebaseDefinitionsTool::new(Arc::new(mock_query_service), workspace_manager);

        let mut params = Map::new();
        params.insert(
            "project_absolute_path".to_string(),
            Value::String(project_path),
        );
        params.insert(
            "search_terms".to_string(),
            Value::Array(vec![
                Value::String("UserModel".to_string()),
                Value::String("AnotherModel".to_string()),
                Value::String("ThirdModel".to_string()),
            ]),
        );
        params.insert("limit".to_string(), Value::Number(1.into())); // Limit to 1 search term

        let result = tool.call(params).unwrap();
        assert!(result.content.is_some());
        let content = result.content.unwrap();
        assert_eq!(content.len(), 1); // Should process only one search term due to limit

        // Verify the first result
        let first_result = &content[0];
        let first_json: Value =
            serde_json::from_str(&first_result.raw.as_text().unwrap().text).unwrap();
        let first_array = first_json.as_array().unwrap();
        assert_eq!(first_array.len(), 1); // One result from first search term
        assert_eq!(first_array[0]["name"], "UserModel1");
    }
}
