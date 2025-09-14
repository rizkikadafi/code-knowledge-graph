use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use log::info;
use rmcp::model::{CallToolResult, Content, ErrorCode, JsonObject, Tool, object};
use serde_json::{Map, Value, json};
use tokio::time::{Duration, timeout};

use workspace_manager::WorkspaceManager;

use crate::tools::file_reader_utils::read_file_chunks;
use crate::tools::types::{KnowledgeGraphTool, KnowledgeGraphToolInput};
use crate::tools::utils::get_database_path;
use crate::tools::xml::XmlBuilder;
use ignore::WalkBuilder;

pub const REPO_MAP_TOOL_NAME: &str = "repo_map";

const REPO_MAP_TOOL_DESCRIPTION: &str = r#"Generates a repository API map for selected files and directories.

Behavior:
- Accepts a mix of absolute file and directory paths (directories are expanded recursively).
- Returns per-file definitions with their kind, name, FQN, location, and a code snippet including the definition line plus the next two lines.
- Results are paginated globally across all matched definitions.

Inputs:
- project_absolute_path: Absolute path to the project root directory.
- absolute_paths: Absolute filesystem paths under the project; each entry may be a file or a directory.
- depth: Desired display depth for definition nodes when paths include directories (advisory; included in output for downstream renderers).
- page, page_size: Pagination parameters.

Use cases:
- Summarizing API surfaces across folders/files, similar to aider's repo map, without graph ranking.
"#;

// Defaults and limits
const DEFAULT_PAGE: u64 = 1;
const DEFAULT_PAGE_SIZE: u64 = 200;
const MAX_PAGE_SIZE: u64 = 1000;
const MIN_PAGE: u64 = 1;
const DEFAULT_DEPTH: u64 = 1;
const FILE_READ_TIMEOUT_SECONDS: u64 = 10;

#[derive(Clone, Debug)]
struct RepoMapItem {
    file_rel: String,
    fqn: String,
    def_type: String,
    start_line_1: usize,
    end_line_1: usize,
    snippet: Option<String>,
}

#[derive(Clone)]
pub struct RepoMapTool {
    pub query_service: Arc<dyn database::querying::QueryingService>,
    pub workspace_manager: Arc<WorkspaceManager>,
}

impl RepoMapTool {
    pub fn new(
        query_service: Arc<dyn database::querying::QueryingService>,
        workspace_manager: Arc<WorkspaceManager>,
    ) -> Self {
        Self {
            query_service,
            workspace_manager,
        }
    }

    fn build_input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "project_absolute_path": {
                    "type": "string",
                    "description": "Absolute path to the project root directory."
                },
                "relative_paths": {
                    "type": "array",
                    "description": "Project-relative paths; each item may be a file or a directory under the project root. Directories are expanded recursively to files.",
                    "items": { "type": "string" },
                    "minItems": 1
                },
                "depth": {
                    "type": "integer",
                    "description": "Desired nesting depth for showing definition nodes for files under directories (advisory, included in output). 1 = top-level only. Maximum 3.",
                    "default": DEFAULT_DEPTH,
                    "minimum": 1,
                    "maximum": 3
                },
                "show_directories": {
                    "type": "boolean",
                    "description": "Whether to include the directories list.",
                    "default": true
                },
                "show_definitions": {
                    "type": "boolean",
                    "description": "Whether to include files and their definitions.",
                    "default": true
                },
                "page": {
                    "type": "integer",
                    "description": "Page number starting from 1.",
                    "default": DEFAULT_PAGE,
                    "minimum": MIN_PAGE
                },
                "page_size": {
                    "type": "integer",
                    "description": "Number of definitions per page (global across all files).",
                    "default": DEFAULT_PAGE_SIZE,
                    "minimum": 1,
                    "maximum": MAX_PAGE_SIZE
                }
            },
            "required": ["project_absolute_path", "relative_paths"],
            "additionalProperties": false
        })
    }

    // Use ignore::WalkBuilder to traverse directories with .gitignore support and collect files and directories
    fn collect_paths_ignore(
        &self,
        project_root: &Path,
        relative_paths: &[String],
        dir_depth: u64,
    ) -> Result<(Vec<String>, Vec<String>), rmcp::ErrorData> {
        let mut files_abs: Vec<String> = Vec::new();
        let mut directories_rel_set: HashSet<String> = HashSet::new();
        let mut seen_files_abs: HashSet<String> = HashSet::new();

        for rel in relative_paths {
            let abs_path = project_root.join(rel);
            let canon = match abs_path.canonicalize() {
                Ok(c) => c,
                Err(e) => {
                    info!("Skipping path: {} (error: {})", abs_path.display(), e);
                    continue;
                }
            };
            if !canon.starts_with(project_root) {
                continue;
            }

            if canon.is_file() {
                // File input: include the file and its parent directory
                let s = canon.to_string_lossy().to_string();
                if seen_files_abs.insert(s.clone()) {
                    files_abs.push(s);
                }
                if let Some(parent) = canon.parent()
                    && let Ok(relp) = parent.strip_prefix(project_root) {
                        directories_rel_set.insert(relp.to_string_lossy().to_string());
                    }
                continue;
            }

            if canon.is_dir() {
                let mut builder = WalkBuilder::new(&canon);
                builder.add(&canon);
                builder.follow_links(false);
                builder.standard_filters(true);
                // keep default hidden handling (ignore hidden like .git)
                builder.git_global(true).git_ignore(true).git_exclude(true);
                // Walk full depth for files; we'll cap directory listings by dir_depth
                builder.max_depth(None);

                let walker = builder.build();
                for dent in walker {
                    let dent = match dent {
                        Ok(d) => d,
                        Err(_) => continue,
                    };
                    let depth = dent.depth();

                    if let Some(ft) = dent.file_type() {
                        if ft.is_dir() {
                            // Child directories only (exclude the root at depth 0) and up to dir_depth
                            if depth >= 1 && depth <= dir_depth as usize
                                && let Ok(relp) = dent.path().strip_prefix(project_root) {
                                    directories_rel_set.insert(relp.to_string_lossy().to_string());
                                }
                        } else if ft.is_file() {
                            // Include all files; pagination will bound output size
                            let p = dent.path();
                            if let Ok(cp) = p.canonicalize() {
                                let s = cp.to_string_lossy().to_string();
                                if seen_files_abs.insert(s.clone()) {
                                    files_abs.push(s);
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut directories_rel: Vec<String> = directories_rel_set.into_iter().collect();
        directories_rel.sort();
        Ok((files_abs, directories_rel))
    }

    fn to_relative(&self, project_root: &Path, absolute: &str) -> Option<String> {
        let abs = Path::new(absolute);
        if let Ok(rel) = abs.strip_prefix(project_root) {
            return Some(rel.to_string_lossy().to_string());
        }
        None
    }

    fn build_repo_map_xml(
        &self,
        items: Vec<RepoMapItem>,
        directories: Vec<String>,
        show_directories: bool,
        show_definitions: bool,
        next_page: Option<u64>,
        depth: u64,
        system_message: String,
    ) -> Result<String, Box<dyn std::error::Error>> {
        // Group by relative file path for nicer layout
        let mut grouped: BTreeMap<String, Vec<RepoMapItem>> = BTreeMap::new();
        for item in items {
            grouped.entry(item.file_rel.clone()).or_default().push(item);
        }

        let mut builder = XmlBuilder::new();
        builder.start_element("ToolResponse")?;

        builder.start_element("repo-map")?;
        builder.write_numeric_element("depth", depth)?;

        // Directories (condensed list)
        if show_directories {
            let mut dirs_text = String::new();
            for d in directories.iter() {
                let display = if d.is_empty() || d == "." {
                    ".".to_string()
                } else {
                    d.clone()
                };
                if display != "." && !display.ends_with('/') {
                    dirs_text.push_str(&(display.clone() + "/"));
                } else {
                    dirs_text.push_str(&display);
                }
                dirs_text.push('\n');
            }
            builder.write_cdata_element("directories", &dirs_text)?;
        }

        // Files and definitions
        if show_definitions {
            builder.start_element("files")?;
            for (file_path, defs) in grouped.iter() {
                builder.start_element("file")?;
                builder.write_element("path", file_path)?;
                let mut defs_text = String::new();
                let mut printed_lines: HashSet<usize> = HashSet::new();
                for d in defs {
                    defs_text.push_str(&format!(
                        "{} {} L{}-{}\n",
                        d.def_type.to_lowercase(),
                        d.fqn,
                        d.start_line_1,
                        d.end_line_1
                    ));
                    if let Some(snippet) = &d.snippet {
                        let snippet_start = d.start_line_1;
                        let snippet_end = std::cmp::min(d.start_line_1 + 2, d.end_line_1);
                        for (offset, line) in snippet.lines().enumerate() {
                            let ln = snippet_start + offset;
                            if ln < snippet_start || ln > snippet_end {
                                continue;
                            }
                            if printed_lines.insert(ln) {
                                defs_text.push('│');
                                defs_text.push(' ');
                                defs_text.push_str(line);
                                defs_text.push('\n');
                            }
                        }
                    }
                    defs_text.push('\n');
                }
                builder.write_cdata_element("definitions", &defs_text)?;
                builder.end_element("file")?;
            }
            builder.end_element("files")?;
        }

        builder.end_element("repo-map")?;

        builder.write_optional_numeric_element("next-page", &next_page)?;
        builder.write_cdata_element("system-message", &system_message)?;

        builder.end_element("ToolResponse")?;
        builder.finish()
    }
}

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
        }
    }

    fn call(&self, params: JsonObject) -> Result<CallToolResult, rmcp::ErrorData> {
        let input = KnowledgeGraphToolInput { params };

        let project_absolute_path = input.get_string("project_absolute_path")?;
        let relative_paths = input.get_string_array("relative_paths")?;
        let page = input.get_u64("page").unwrap_or(DEFAULT_PAGE).max(MIN_PAGE);
        let mut page_size = input.get_u64("page_size").unwrap_or(DEFAULT_PAGE_SIZE);
        if page_size == 0 {
            page_size = DEFAULT_PAGE_SIZE;
        }
        if page_size > MAX_PAGE_SIZE {
            page_size = MAX_PAGE_SIZE;
        }
        let depth = input.get_u64("depth").unwrap_or(DEFAULT_DEPTH).max(1);
        let show_directories = input
            .get_boolean_optional("show_directories")
            .unwrap_or(true);
        let show_definitions = input
            .get_boolean_optional("show_definitions")
            .unwrap_or(true);

        // Resolve database path and canonical project root
        let database_path = get_database_path(&self.workspace_manager, project_absolute_path)?;
        let project_root = Path::new(project_absolute_path)
            .canonicalize()
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let (expanded_files, collected_directories_rel) =
            self.collect_paths_ignore(&project_root, &relative_paths, depth)?;

        if expanded_files.is_empty() {
            let xml = self.build_repo_map_xml(
                Vec::new(),
                collected_directories_rel.clone(),
                show_directories,
                show_definitions,
                None,
                depth,
                "No files found within the specified project. Ensure paths are relative to the project root and exist.".to_string(),
            ).map_err(|e| rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None))?;
            return Ok(CallToolResult::success(vec![Content::text(xml)]));
        }

        // Derive relative paths for DB matching
        let mut relative_files: Vec<String> = Vec::with_capacity(expanded_files.len());
        for abs in &expanded_files {
            if let Some(rel) = self.to_relative(&project_root, abs) {
                relative_files.push(rel);
            }
        }

        // Build and execute a single query for definitions across files
        let skip = (page - 1) * page_size;
        let query = r#"
            MATCH (d:DefinitionNode)
            WHERE d.primary_file_path IN $relative_files
            RETURN 
                d.fqn as fqn,
                d.definition_type as definition_type,
                d.primary_file_path as file_path,
                d.start_line as start_line,
                d.end_line as end_line
            ORDER BY d.primary_file_path, d.start_line
            SKIP $skip
            LIMIT $limit
        "#;

        let mut params = Map::new();
        params.insert(
            "relative_files".to_string(),
            Value::Array(
                relative_files
                    .iter()
                    .map(|s| Value::String(s.clone()))
                    .collect(),
            ),
        );
        params.insert("skip".to_string(), Value::Number(skip.into()));
        params.insert("limit".to_string(), Value::Number(page_size.into()));

        let mut query_result = self
            .query_service
            .execute_query(database_path.clone(), query.to_string(), params)
            .map_err(|e| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    format!("Database query failed: {}.", e),
                    None,
                )
            })?;

        let mut interim: Vec<(String, String, String, usize, usize)> =
            Vec::with_capacity(page_size as usize);
        while let Some(row) = query_result.next() {
            let fqn = row.get_string_value(0).unwrap_or_default();
            let def_type = row.get_string_value(1).unwrap_or_default();
            let file_rel = row.get_string_value(2).unwrap_or_default();
            let start_line_0 = row.get_int_value(3).unwrap_or(0) as usize;
            let end_line_0 = row.get_int_value(4).unwrap_or(0) as usize;
            interim.push((fqn, def_type, file_rel, start_line_0, end_line_0));
        }

        if interim.is_empty() {
            let msg = format!(
                "No indexed definitions found for the requested paths under project {}. depth= {}.",
                project_root.display(),
                depth
            );
            let xml = self
                .build_repo_map_xml(
                    Vec::new(),
                    collected_directories_rel.clone(),
                    show_directories,
                    show_definitions,
                    None,
                    depth,
                    msg,
                )
                .map_err(|e| {
                    rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
                })?;
            return Ok(CallToolResult::success(vec![Content::text(xml)]));
        }

        // Prepare file chunk reads for code snippets
        // snippet includes definition line and next two lines, clamped to end_line
        let mut chunks: Vec<(String, usize, usize)> = Vec::with_capacity(interim.len());
        let mut abs_paths: Vec<String> = Vec::with_capacity(interim.len());
        for (_fqn, _t, file_rel, start0, end0) in &interim {
            let file_abs = {
                let rel_path = Path::new(file_rel);
                let candidate = if rel_path.is_absolute() {
                    rel_path.to_path_buf()
                } else {
                    project_root.join(rel_path)
                };
                candidate.to_string_lossy().to_string()
            };
            let start_1 = start0 + 1;
            let end_1 = end0 + 1;
            let snippet_start = start_1;
            let snippet_end = std::cmp::min(start_1 + 2, end_1);
            chunks.push((file_abs.clone(), snippet_start, snippet_end));
            abs_paths.push(file_abs);
        }

        let file_contents: Vec<std::io::Result<String>> = if chunks.is_empty() {
            Vec::new()
        } else if let Ok(handle) = tokio::runtime::Handle::try_current() {
            tokio::task::block_in_place(|| {
                handle.block_on(async {
                    match timeout(
                        Duration::from_secs(FILE_READ_TIMEOUT_SECONDS),
                        read_file_chunks(chunks),
                    )
                    .await
                    {
                        Ok(Ok(results)) => Ok(results),
                        Ok(Err(e)) => Err(rmcp::ErrorData::new(
                            ErrorCode::INTERNAL_ERROR,
                            format!("Failed to read file chunks: {}.", e),
                            None,
                        )),
                        Err(_) => Err(rmcp::ErrorData::new(
                            ErrorCode::INTERNAL_ERROR,
                            "File reading operation timed out.".to_string(),
                            None,
                        )),
                    }
                })
            })?
        } else {
            let rt = tokio::runtime::Runtime::new().map_err(|e| {
                rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None)
            })?;
            rt.block_on(async {
                match timeout(
                    Duration::from_secs(FILE_READ_TIMEOUT_SECONDS),
                    read_file_chunks(chunks),
                )
                .await
                {
                    Ok(Ok(results)) => Ok(results),
                    Ok(Err(e)) => Err(rmcp::ErrorData::new(
                        ErrorCode::INTERNAL_ERROR,
                        format!("Failed to read file chunks: {}.", e),
                        None,
                    )),
                    Err(_) => Err(rmcp::ErrorData::new(
                        ErrorCode::INTERNAL_ERROR,
                        "File reading operation timed out.".to_string(),
                        None,
                    )),
                }
            })?
        };

        // Build final items with snippets
        let read_errors: Vec<String> = Vec::new();
        let mut items: Vec<RepoMapItem> = Vec::with_capacity(interim.len());
        for (idx, (fqn, def_type, file_rel, start0, end0)) in interim.into_iter().enumerate() {
            let start_line_1 = start0 + 1;
            let end_line_1 = end0 + 1;
            let snippet = match file_contents.get(idx) {
                Some(Ok(s)) => Some(s.trim_end_matches('\n').to_string()),
                Some(Err(_)) => {
                    /* Could log path here if needed */
                    None
                }
                None => None,
            };
            let file_rel_norm = if Path::new(&file_rel).is_absolute() {
                self.to_relative(&project_root, &file_rel)
                    .unwrap_or(file_rel)
            } else {
                file_rel
            };
            items.push(RepoMapItem {
                file_rel: file_rel_norm,
                fqn,
                def_type,
                start_line_1,
                end_line_1,
                snippet,
            });
        }

        let next_page = if items.len() as u64 == page_size {
            Some(page + 1)
        } else {
            None
        };

        let mut message = String::new();
        if !read_errors.is_empty() {
            message.push_str("Failed to read some files (they may have moved or been deleted):");
            for e in read_errors.iter() {
                message.push_str(&format!("\n- {}", e));
            }
            message.push_str(&format!(
                "\nIf important, re-index the project {} and try again.",
                project_root.display()
            ));
        }
        let summary = format!(
            "Returned {} definitions from {} input path(s). depth={}.{}",
            items.len(),
            relative_paths.len(),
            depth,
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

        // Directories come from collected child directories. If show_definitions is true,
        // also include parents of files so the UI can anchor files to their directories.
        let mut dir_set: HashSet<String> = collected_directories_rel.into_iter().collect();
        if show_definitions {
            for abs in &abs_paths {
                if let Some(parent) = Path::new(abs).parent()
                    && let Ok(relp) = parent.strip_prefix(&project_root) {
                        dir_set.insert(relp.to_string_lossy().to_string());
                    }
            }
        }
        let mut directories_sorted: Vec<String> = dir_set.into_iter().collect();
        directories_sorted.sort();

        let xml = self
            .build_repo_map_xml(
                items,
                directories_sorted,
                show_directories,
                show_definitions,
                next_page,
                depth,
                message,
            )
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None))?;

        Ok(CallToolResult::success(vec![Content::text(xml)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::tools::index_project::IndexProjectTool;
    use database::{kuzu::database::KuzuDatabase, querying::DatabaseQueryingService};
    use event_bus::EventBus;
    use rmcp::model::object;
    use serde_json::json;
    use tempfile::TempDir;
    use testing::repository::TestRepository;

    #[tracing_test::traced_test]
    #[tokio::test(flavor = "multi_thread")]
    async fn test_repo_map_typescript_fixtures() {
        // Create a workspace with a project containing the TypeScript fixtures
        let temp_workspace_dir = TempDir::new().unwrap();
        let workspace_path = temp_workspace_dir.path().join("ts_workspace");
        std::fs::create_dir_all(&workspace_path).unwrap();

        let project_path = workspace_path.join("ts_project");
        TestRepository::new(&project_path, Some("typescript/test-repo"));

        // Register workspace and project
        let temp_data_dir = TempDir::new().unwrap();
        let workspace_manager = Arc::new(
            WorkspaceManager::new_with_directory(temp_data_dir.path().to_path_buf()).unwrap(),
        );
        let _folder = workspace_manager
            .register_workspace_folder(&workspace_path)
            .unwrap();
        let projects = workspace_manager.list_all_projects();
        assert!(
            !projects.is_empty(),
            "Workspace should discover at least one project"
        );
        let registered_project_path = projects[0].project_path.clone();

        // Index the project using the IndexProject tool
        let database = Arc::new(KuzuDatabase::new());
        let event_bus = Arc::new(EventBus::new());
        let index_tool = IndexProjectTool::new(
            Arc::clone(&database),
            Arc::clone(&workspace_manager),
            Arc::clone(&event_bus),
        );
        let mut index_params = JsonObject::new();
        index_params.insert(
            "project".to_string(),
            serde_json::Value::String(registered_project_path.clone()),
        );
        let index_result = index_tool.call(index_params);
        if let Err(e) = &index_result {
            eprintln!("INDEX_DEBUG: indexing error={:?}", e);
        }
        assert!(index_result.is_ok(), "Indexing should succeed");

        // Run repo_map over the project root with depth=2; ensure base_model.ts is excluded
        let tool: &dyn KnowledgeGraphTool = &RepoMapTool::new(
            Arc::new(DatabaseQueryingService::new(database)),
            Arc::clone(&workspace_manager),
        );
        let result = tool
            .call(object(json!({
                "project_absolute_path": registered_project_path,
                "relative_paths": ["."],
                "depth": 2,
                "page": 1,
                "page_size": 200,
            })))
            .unwrap();
        let xml = match &result.content.unwrap()[0].raw {
            rmcp::model::RawContent::Text(t) => t.text.clone(),
            _ => panic!("Expected text content"),
        };
        eprintln!("TS_REPO_MAP_XML=\n{}", xml);

        // Verify TypeScript file names and class declarations appear
        assert!(xml.contains("app/models/base_model.ts"));
        assert!(xml.contains("app/models/user_model.ts"));
        assert!(xml.contains("main.ts"));
        assert!(xml.contains("export class BaseModel"));
        assert!(xml.contains("export class UserModel"));
        assert!(xml.contains("class Application"));
    }

    #[tracing_test::traced_test]
    #[tokio::test(flavor = "multi_thread")]
    async fn test_repo_map_directories_depth_respected() {
        // Create a workspace with a project containing the TypeScript fixtures
        let temp_workspace_dir = TempDir::new().unwrap();
        let workspace_path = temp_workspace_dir.path().join("ts_workspace_depth");
        std::fs::create_dir_all(&workspace_path).unwrap();

        let project_path = workspace_path.join("ts_project");
        TestRepository::new(&project_path, Some("typescript/test-repo"));

        // Register workspace and project
        let temp_data_dir = TempDir::new().unwrap();
        let workspace_manager = Arc::new(
            WorkspaceManager::new_with_directory(temp_data_dir.path().to_path_buf()).unwrap(),
        );
        let _folder = workspace_manager
            .register_workspace_folder(&workspace_path)
            .unwrap();
        let projects = workspace_manager.list_all_projects();
        assert!(
            !projects.is_empty(),
            "Workspace should discover at least one project"
        );
        let registered_project_path = projects[0].project_path.clone();

        // Index the project using the IndexProject tool
        let database = Arc::new(KuzuDatabase::new());
        let event_bus = Arc::new(EventBus::new());
        let index_tool = IndexProjectTool::new(
            Arc::clone(&database),
            Arc::clone(&workspace_manager),
            Arc::clone(&event_bus),
        );
        let mut index_params = JsonObject::new();
        index_params.insert(
            "project".to_string(),
            serde_json::Value::String(registered_project_path.clone()),
        );
        let index_result = index_tool.call(index_params);
        if let Err(e) = &index_result {
            eprintln!("INDEX_DEBUG: indexing error={:?}", e);
        }
        assert!(index_result.is_ok(), "Indexing should succeed");

        let tool: &dyn KnowledgeGraphTool = &RepoMapTool::new(
            Arc::new(DatabaseQueryingService::new(database)),
            Arc::clone(&workspace_manager),
        );

        // Depth = 1: should not include nested app/models/
        let result = tool
            .call(object(json!({
                "project_absolute_path": registered_project_path,
                "relative_paths": ["."],
                "depth": 1,
                "page": 1,
                "page_size": 200,
                "show_definitions": false,
                "show_directories": true,
            })))
            .unwrap();
        let xml_d1 = match &result.content.as_ref().unwrap()[0].raw {
            rmcp::model::RawContent::Text(t) => t.text.clone(),
            _ => panic!("Expected text content"),
        };
        eprintln!("DEPTH1_XML=\n{}", xml_d1);
        assert!(xml_d1.contains("\napp/\n"));
        assert!(xml_d1.contains("\nlib/\n"));
        assert!(
            !xml_d1.contains("app/models/"),
            "depth=1 should not list nested directories"
        );

        // Depth = 2: should include nested app/models/
        let result = tool
            .call(object(json!({
                "project_absolute_path": registered_project_path,
                "relative_paths": ["."],
                "depth": 2,
                "page": 1,
                "page_size": 200,
                "show_definitions": false,
                "show_directories": true,
            })))
            .unwrap();
        let xml_d2 = match &result.content.as_ref().unwrap()[0].raw {
            rmcp::model::RawContent::Text(t) => t.text.clone(),
            _ => panic!("Expected text content"),
        };
        eprintln!("DEPTH2_XML=\n{}", xml_d2);
        assert!(
            xml_d2.contains("app/models/"),
            "depth=2 should list nested directories"
        );
    }
}
