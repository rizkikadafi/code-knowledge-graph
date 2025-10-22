use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use database::querying::QueryingService;
use rmcp::model::{CallToolResult, Content, ErrorCode, JsonObject, Tool, object};
use serde_json::json;
use server_common::project_resolution_trait::ProjectResolver;
use server_common::project_resolver::ProjectResolverParams;

use crate::tools::types::KnowledgeGraphTool;

use super::constants::{
    DEFAULT_DEPTH, DEFAULT_PAGE, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE, MIN_PAGE,
    REPO_MAP_TOOL_DESCRIPTION, REPO_MAP_TOOL_NAME,
};
use super::input::RepoMapInput;
use super::output::{RepoMapItem, build_repo_map_xml};
use super::repository::collect_paths_ignore;
use super::service::RepoMapService;
use crate::tools::file_reader_utils::read_file_chunks_with_provider;
use tokio::time::{Duration, timeout};

pub struct RepoMapTool {
    pub query_service: Arc<dyn QueryingService>,
    pub project_resolver: Arc<dyn ProjectResolver>,
}

impl RepoMapTool {
    pub fn new(
        query_service: Arc<dyn QueryingService>,
        project_resolver: Arc<dyn ProjectResolver>,
    ) -> Self {
        Self {
            query_service,
            project_resolver,
        }
    }

    fn build_input_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "project_id": { "type": "string", "description": "GitLab project ID or full project path. Use with 'branch' parameter." },
                "branch": { "type": "string", "description": "Git branch name. Default to 'main'." },
                "relative_paths": { "type": "array", "description": "Project-relative paths; each item may be a file or a directory under the project root. Directories are expanded recursively to files.", "items": { "type": "string" }, "minItems": 1 },
                "depth": { "type": "integer", "description": "Desired nesting depth for showing definition nodes for files under directories (advisory, included in output). 1 = top-level only. Maximum 3.", "default": DEFAULT_DEPTH, "minimum": 1, "maximum": 3 },
                "show_directories": { "type": "boolean", "description": "Whether to include the directories list.", "default": true },
                "show_definitions": { "type": "boolean", "description": "Whether to include files and their definitions.", "default": true },
                "page": { "type": "integer", "description": "Page number starting from 1.", "default": DEFAULT_PAGE, "minimum": MIN_PAGE },
                "page_size": { "type": "integer", "description": "Number of definitions per page (global across all files).", "default": DEFAULT_PAGE_SIZE, "minimum": 1, "maximum": MAX_PAGE_SIZE }
            },
            "required": ["relative_paths"],
            "additionalProperties": false
        })
    }
}

#[async_trait::async_trait]
impl KnowledgeGraphTool for RepoMapTool {
    fn name(&self) -> &str {
        REPO_MAP_TOOL_NAME
    }

    fn to_mcp_tool(&self) -> Tool {
        Tool {
            name: Cow::Borrowed(REPO_MAP_TOOL_NAME),
            description: Some(Cow::Borrowed(REPO_MAP_TOOL_DESCRIPTION)),
            input_schema: Arc::new(object(self.build_input_schema())),
            output_schema: None,
            annotations: None,
            title: None,
            icons: None,
        }
    }

    async fn call(&self, params: JsonObject) -> Result<CallToolResult, rmcp::ErrorData> {
        let service = RepoMapService {
            query_service: &*self.query_service,
        };
        let input = RepoMapInput::try_from(params.clone())?;

        // Extract project_id and branch from params
        let project_id = params
            .get("project_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    "project_id is required".to_string(),
                    None,
                )
            })?;

        let branch = params
            .get("branch")
            .and_then(|v| v.as_str())
            .unwrap_or("main");

        // Resolve project using ProjectResolver
        let resolver_params = ProjectResolverParams {
            project_id: Some(project_id.to_string()),
            branch: Some(branch.to_string()),
        };

        let resolved = self
            .project_resolver
            .resolve_project(&resolver_params)
            .await
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let database_path = resolved.database_path.clone();
        let file_provider = resolved.file_provider.as_ref();

        let (relative_files, collected_directories_rel) =
            collect_paths_ignore(file_provider, &input.relative_paths, input.depth).await?;

        if relative_files.is_empty() {
            let xml = build_repo_map_xml(Vec::new(), collected_directories_rel.clone(), input.show_directories, input.show_definitions, None, input.depth, "No files found within the specified project. Ensure paths are relative to the project root and exist.".to_string())
                .map_err(|e| rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None))?;
            return Ok(CallToolResult::success(vec![Content::text(xml)]));
        }

        let rows = service.query_definitions(
            database_path.clone(),
            relative_files.clone(),
            input.page,
            input.page_size.min(MAX_PAGE_SIZE),
        )?;
        if rows.is_empty() {
            let msg = format!(
                "No indexed definitions found for the requested paths. depth= {}.",
                input.depth
            );
            let xml = build_repo_map_xml(
                Vec::new(),
                collected_directories_rel.clone(),
                input.show_directories,
                input.show_definitions,
                None,
                input.depth,
                msg,
            )
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None))?;
            return Ok(CallToolResult::success(vec![Content::text(xml)]));
        }

        // Prepare snippet reads (use relative paths)
        let mut chunks: Vec<(String, usize, usize)> = Vec::with_capacity(rows.len());
        for row in &rows {
            let start_1 = row.start_line + 1;
            let end_1 = row.end_line + 1;
            let snippet_start = start_1;
            let snippet_end = std::cmp::min(start_1 + 2, end_1);
            chunks.push((row.file_path.clone(), snippet_start, snippet_end));
        }

        let file_contents = match timeout(
            Duration::from_secs(10),
            read_file_chunks_with_provider(&*file_provider, chunks),
        )
        .await
        {
            Ok(Ok(results)) => results
                .into_iter()
                .map(|r| r.map_err(|e| e.to_string()))
                .collect::<Vec<Result<String, String>>>(),
            Ok(Err(e)) => {
                return Err(rmcp::ErrorData::new(
                    ErrorCode::INTERNAL_ERROR,
                    e.to_string(),
                    None,
                ));
            }
            Err(_) => {
                return Err(rmcp::ErrorData::new(
                    ErrorCode::INTERNAL_ERROR,
                    "File reading operation timed out.".to_string(),
                    None,
                ));
            }
        };

        let mut items: Vec<RepoMapItem> = Vec::with_capacity(rows.len());
        for (idx, row) in rows.into_iter().enumerate() {
            let start_line_1 = row.start_line + 1;
            let end_line_1 = row.end_line + 1;
            let snippet = match file_contents.get(idx) {
                Some(Ok(s)) => Some(s.trim_end_matches('\n').to_string()),
                _ => None,
            };
            items.push(RepoMapItem {
                file_rel: row.file_path.clone(),
                fqn: row.fqn,
                def_type: row.definition_type,
                start_line_1,
                end_line_1,
                snippet,
            });
        }

        let next_page = if items.len() as u64 == input.page_size {
            Some(input.page + 1)
        } else {
            None
        };
        let mut message = String::new();
        let summary = format!(
            "Returned {} definitions from {} input path(s). depth={}.{}",
            items.len(),
            input.relative_paths.len(),
            input.depth,
            if next_page.is_some() {
                " More results available via next-page."
            } else {
                ""
            }
        );
        if !message.is_empty() {
            message.push('\n');
        }
        message.push_str(&summary);

        let mut dir_set: HashSet<String> = collected_directories_rel.into_iter().collect();
        if input.show_definitions {
            for item in &items {
                if let Some(parent) = Path::new(&item.file_rel).parent() {
                    let parent_str = parent.to_string_lossy().to_string();
                    if !parent_str.is_empty() {
                        dir_set.insert(parent_str);
                    }
                }
            }
        }
        let mut directories_sorted: Vec<String> = dir_set.into_iter().collect();
        directories_sorted.sort();

        let xml = build_repo_map_xml(
            items,
            directories_sorted,
            input.show_directories,
            input.show_definitions,
            next_page,
            input.depth,
            message,
        )
        .map_err(|e| rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None))?;
        Ok(CallToolResult::success(vec![Content::text(xml)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::test_utils::MockProjectResolver;
    use database::kuzu::database::KuzuDatabase;
    use database::querying::DatabaseQueryingService;
    use rmcp::model::object;
    use serde_json::json;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn setup_mock_project() -> (Arc<MockProjectResolver>, Arc<KuzuDatabase>, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let database_path = temp_dir
            .path()
            .join("test_project")
            .join("main")
            .join("graph.db");
        std::fs::create_dir_all(database_path.parent().unwrap()).unwrap();

        let resolver = Arc::new(MockProjectResolver::new());
        resolver.add_project(
            "test-project",
            "main",
            database_path.clone(),
            Some(temp_dir.path().join("test_project")),
        );

        // Add mock files
        resolver.file_provider().add_files(vec![
            ("main.ts", "class Application {\n  main() {}\n}"),
            (
                "app/models/user_model.ts",
                "export class UserModel {\n  getName() {}\n}",
            ),
            ("app/models/base_model.ts", "export class BaseModel {}"),
        ]);

        let database = Arc::new(KuzuDatabase::new());
        (resolver, database, database_path)
    }

    fn make_tool(
        database: Arc<KuzuDatabase>,
        project_resolver: Arc<MockProjectResolver>,
    ) -> impl KnowledgeGraphTool {
        RepoMapTool::new(
            Arc::new(DatabaseQueryingService::new(database)),
            project_resolver as Arc<dyn ProjectResolver>,
        )
    }

    #[tokio::test]
    #[ignore] // TODO: Implement proper database mocking for tests
    async fn test_repo_map_with_mock_resolver() {
        let (resolver, database, _db_path) = setup_mock_project();
        let tool = make_tool(Arc::clone(&database), Arc::clone(&resolver));

        // Test basic repo_map call
        let result = tool
            .call(object(json!({
                "project_id": "test-project",
                "branch": "main",
                "relative_paths": ["."],
                "depth": 2,
                "page": 1,
                "page_size": 200,
            })))
            .await;

        // For now, just verify it doesn't panic
        // Full implementation would require mocking the database queries
        match result {
            Ok(_) => {
                // Test passes if no error
            }
            Err(e) => {
                // Expected to fail without database setup
                println!("Expected test failure (no database): {:?}", e);
            }
        }
    }
}
