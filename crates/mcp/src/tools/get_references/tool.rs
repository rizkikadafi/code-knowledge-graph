use std::borrow::Cow;
use std::sync::Arc;

use database::querying::QueryingService;
use rmcp::model::{CallToolResult, Content, JsonObject, Tool, object};
use serde_json::json;
use workspace_manager::WorkspaceManager;

use crate::tools::get_references::constants::{
    ABSOLUTE_FILE_PATH_FIELD, GET_REFERENCES_TOOL_DESCRIPTION, LIMIT_FIELD, OFFSET_FIELD,
};
use crate::tools::get_references::input::GetReferencesToolInput;
use crate::tools::{
    constants::{
        DEFAULT_LIMIT, DEFAULT_OFFSET, DEFAULT_SURROUNDING_LINES, DEFINITION_NAME_FIELD,
        GET_REFERENCES_TOOL_NAME, MAX_LIMIT, MAX_SURROUNDING_LINES, MIN_LIMIT, MIN_OFFSET,
        MIN_SURROUNDING_LINES, SURROUNDING_LINES_FIELD,
    },
    service::GetReferencesService,
    types::KnowledgeGraphTool,
};

pub struct GetReferencesTool {
    workspace_manager: Arc<WorkspaceManager>,
    service: GetReferencesService,
}

impl GetReferencesTool {
    pub fn new(
        querying_service: Arc<dyn QueryingService>,
        workspace_manager: Arc<WorkspaceManager>,
    ) -> Self {
        Self {
            workspace_manager: Arc::clone(&workspace_manager),
            service: GetReferencesService::new(querying_service),
        }
    }
}

impl KnowledgeGraphTool for GetReferencesTool {
    fn name(&self) -> &str {
        GET_REFERENCES_TOOL_NAME
    }

    fn to_mcp_tool(&self) -> Tool {
        let input_schema = json!({
            "type": "object",
            "properties": {
                DEFINITION_NAME_FIELD: {
                    "type": "string",
                    "description": "The exact identifier name to search for (e.g., 'myFunction', 'MyClass'). Must match the symbol name exactly as it appears in code, without namespace prefixes or file extensions."
                },
                SURROUNDING_LINES_FIELD: {
                    "type": "integer",
                    "description": "Number of lines to include before and after each call site to show surrounding code context. Only applies when 'call' is in reference_types. Set to 0 to return just the call line itself.",
                    "default": DEFAULT_SURROUNDING_LINES,
                    "minimum": MIN_SURROUNDING_LINES,
                    "maximum": MAX_SURROUNDING_LINES
                },
                ABSOLUTE_FILE_PATH_FIELD: {
                    "type": "string",
                    "description": "Absolute filesystem path to the file where the definition is declared."
                },
                OFFSET_FIELD: {
                    "type": "integer",
                    "description": "Number of results to skip from the beginning, useful for pagination through large result sets. Set to 0 to start from the first result.",
                    "default": DEFAULT_OFFSET,
                    "minimum": MIN_OFFSET
                },
                LIMIT_FIELD: {
                    "type": "integer",
                    "description": "Maximum number of reference results to return in this request. Use smaller values (10-20) for initial exploration, larger values (50-100) for comprehensive analysis.",
                    "default": DEFAULT_LIMIT,
                    "minimum": MIN_LIMIT,
                    "maximum": MAX_LIMIT
                }
            },
            "required": [ABSOLUTE_FILE_PATH_FIELD, DEFINITION_NAME_FIELD],
            "additionalProperties": false
        });

        Tool {
            name: Cow::Borrowed(GET_REFERENCES_TOOL_NAME),
            description: Some(Cow::Borrowed(GET_REFERENCES_TOOL_DESCRIPTION)),
            input_schema: Arc::new(object(input_schema)),
            output_schema: None,
            annotations: None,
        }
    }

    fn call(&self, params: JsonObject) -> Result<CallToolResult, rmcp::ErrorData> {
        let input = GetReferencesToolInput::new(params, &self.workspace_manager)?;

        let output = self.service.get_references(input)?;

        Ok(CallToolResult::success(vec![
            Content::json("TODO").unwrap(),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use database::{kuzu::database::KuzuDatabase, querying::DatabaseQueryingService};
    use indexer::analysis::languages::java::setup_java_reference_pipeline;
    use rmcp::model::object;
    use serde_json::json;

    use crate::tools::{tool::GetReferencesTool, types::KnowledgeGraphTool};

    #[tracing_test::traced_test]
    #[tokio::test(flavor = "multi_thread")]
    async fn test_get_references() {
        let database = Arc::new(KuzuDatabase::new());
        let setup = setup_java_reference_pipeline(&database).await;

        database
            .get_or_create_database(&setup.database_path, None)
            .expect("Failed to create database");

        let tool: &dyn KnowledgeGraphTool = &GetReferencesTool::new(
            Arc::new(DatabaseQueryingService::new(database)),
            Arc::new(setup.workspace_manager.clone()),
        );

        let project = &setup.workspace_manager.clone().list_all_projects()[0];

        let result = tool
            .call(object(json!({
                "project_absolute_path": project.project_path.clone(),
                "definition_name": "bar",
                "absolute_file_path": project.project_path.clone() + "main/src/com/example/app/Foo.java",
                "surrounding_lines": 2,
                "offset": 0,
                "limit": 10,
            })))
            .unwrap();

        setup.cleanup();
    }
}
