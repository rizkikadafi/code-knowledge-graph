use std::borrow::Cow;
use std::sync::Arc;

use database::querying::QueryingService;
use rmcp::model::{CallToolResult, Content, JsonObject, Tool, object};
use serde_json::json;
use workspace_manager::WorkspaceManager;

use crate::tools::get_references::constants::{
    ABSOLUTE_FILE_PATH_FIELD, DEFAULT_LIMIT, DEFAULT_OFFSET, DEFAULT_SURROUNDING_LINES,
    DEFINITION_NAME_FIELD, GET_REFERENCES_TOOL_DESCRIPTION, GET_REFERENCES_TOOL_NAME, LIMIT_FIELD,
    MAX_LIMIT, MAX_SURROUNDING_LINES, MIN_LIMIT, MIN_OFFSET, MIN_SURROUNDING_LINES, OFFSET_FIELD,
    SURROUNDING_LINES_FIELD,
};
use crate::tools::get_references::input::GetReferencesToolInput;
use crate::tools::{get_references::service::GetReferencesService, types::KnowledgeGraphTool};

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
            Content::json(serde_json::to_value(output).unwrap()).unwrap(),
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

    use crate::tools::{get_references::tool::GetReferencesTool, types::KnowledgeGraphTool};

    #[tracing_test::traced_test]
    #[tokio::test(flavor = "multi_thread")]
    async fn test_finds_method_call_references() {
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

        // Test finding references to the "bar" method in Foo.java
        let result = tool
            .call(object(json!({
                "definition_name": "bar",
                "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
                "surrounding_lines": 2,
                "offset": 0,
                "limit": 10,
            })))
            .unwrap();

        let content = result.content.expect("Expected content in result");
        let rmcp::model::Annotated { raw, .. } = &content[0];
        let json_str = match raw {
            rmcp::model::RawContent::Text(text_content) => &text_content.text,
            _ => panic!("Expected text content"),
        };

        let parsed: serde_json::Value =
            serde_json::from_str(json_str).expect("Expected valid JSON in content");

        // Check the references and summary
        let references = parsed["references"].as_array().unwrap();
        let summary = &parsed["summary"];
        assert_eq!(
            summary["total_returned"].as_u64().unwrap(),
            references.len() as u64
        );
        assert_eq!(
            summary["total_found"].as_u64().unwrap(),
            references.len() as u64
        );
        assert_eq!(summary["has_more"].as_bool().unwrap(), false);

        // Check the first reference
        let first_ref = &references[0];
        assert_eq!(first_ref["reference_type"].as_str().unwrap(), "CALLS");
        assert_eq!(
            first_ref["location"].as_str().unwrap(),
            project.project_path.clone() + "/main/src/com/example/app/Main.java:L17-17"
        );
        assert_eq!(
            first_ref["context"].as_str().unwrap(),
            "@Traceable\n    public void main() {\n        if (this.myParameter.bar() instanceof Bar bar) {\n            bar.baz();\n        }"
        );

        // Check info section
        let info = &first_ref["info"];
        assert_eq!(info["referenced_by"].as_str().unwrap(), "main");
        assert_eq!(
            info["referenced_by_location"].as_str().unwrap(),
            project.project_path.clone() + "/main/src/com/example/app/Main.java:L15-44"
        );
        assert_eq!(info["referenced_by_type"].as_str().unwrap(), "Method");
        assert_eq!(
            info["referenced_by_fqn"].as_str().unwrap(),
            "com.example.app.Main.main"
        );

        setup.cleanup();
    }

    #[tracing_test::traced_test]
    #[tokio::test(flavor = "multi_thread")]
    async fn test_finds_class_constructor_references() {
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

        // Test finding references to the "Foo" class constructor
        let result = tool
            .call(object(json!({
                "definition_name": "Foo",
                "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
                "surrounding_lines": 2,
                "offset": 0,
                "limit": 10,
            })))
            .unwrap();

        let content = result.content.expect("Expected content in result");
        let rmcp::model::Annotated { raw, .. } = &content[0];
        let json_str = match raw {
            rmcp::model::RawContent::Text(text_content) => &text_content.text,
            _ => panic!("Expected text content"),
        };

        let parsed: serde_json::Value =
            serde_json::from_str(json_str).expect("Expected valid JSON in content");

        // Check the references and summary for Foo class
        let references = parsed["references"].as_array().unwrap();
        let summary = &parsed["summary"];
        assert_eq!(
            summary["total_returned"].as_u64().unwrap(),
            references.len() as u64
        );
        assert_eq!(
            summary["total_found"].as_u64().unwrap(),
            references.len() as u64
        );
        assert_eq!(summary["has_more"].as_bool().unwrap(), false);

        // Check the first reference to Foo class (constructor call in Main.java line 12: "new Foo()")
        let first_ref = &references[0];
        assert_eq!(first_ref["reference_type"].as_str().unwrap(), "CALLS");
        assert_eq!(
            first_ref["location"].as_str().unwrap(),
            project.project_path.clone() + "/main/src/com/example/app/Main.java:L12-12"
        );
        assert_eq!(
            first_ref["context"].as_str().unwrap(),
            "public Main() {\n        myParameter = new Foo();\n    }"
        );

        // Check info section for Foo reference
        let info = &first_ref["info"];
        assert_eq!(info["referenced_by"].as_str().unwrap(), "Main");
        assert_eq!(
            info["referenced_by_location"].as_str().unwrap(),
            project.project_path.clone() + "/main/src/com/example/app/Main.java:L11-13"
        );
        assert_eq!(info["referenced_by_type"].as_str().unwrap(), "Constructor");
        assert_eq!(
            info["referenced_by_fqn"].as_str().unwrap(),
            "com.example.app.Main.Main"
        );

        setup.cleanup();
    }

    #[tracing_test::traced_test]
    #[tokio::test(flavor = "multi_thread")]
    async fn test_pagination_limits_results_correctly() {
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

        // First, get all results to see total count
        let result_all = tool
            .call(object(json!({
                "definition_name": "Foo",
                "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
                "surrounding_lines": 1,
                "offset": 0,
                "limit": 1,
            })))
            .unwrap();

        let content_all = result_all.content.expect("Expected content in result");
        let rmcp::model::Annotated { raw, .. } = &content_all[0];
        let json_str_all = match raw {
            rmcp::model::RawContent::Text(text_content) => &text_content.text,
            _ => panic!("Expected text content"),
        };
        let parsed_all: serde_json::Value =
            serde_json::from_str(json_str_all).expect("Expected valid JSON in content");

        assert_eq!(
            parsed_all["summary"]["has_more"].as_bool().unwrap(),
            true,
            "Expected has_more to be true"
        );
        assert_eq!(
            parsed_all["summary"]["total_returned"].as_u64().unwrap(),
            1,
            "Expected 1 total returned"
        );
        assert_eq!(
            parsed_all["summary"]["total_found"].as_u64().unwrap(),
            2,
            "Expected 2 total references to exist"
        );

        // Test pagination by limiting to 1 result
        let result_limited = tool
            .call(object(json!({
                "definition_name": "Foo",
                "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
                "surrounding_lines": 1,
                "offset": 1,
                "limit": 1,
            })))
            .unwrap();

        let content_limited = result_limited.content.expect("Expected content in result");
        let rmcp::model::Annotated { raw, .. } = &content_limited[0];
        let json_str_limited = match raw {
            rmcp::model::RawContent::Text(text_content) => &text_content.text,
            _ => panic!("Expected text content"),
        };

        let parsed_limited: serde_json::Value =
            serde_json::from_str(json_str_limited).expect("Expected valid JSON in content");
        let limited_summary = &parsed_limited["summary"];

        assert_eq!(limited_summary["total_found"].as_u64().unwrap(), 2);
        assert_eq!(limited_summary["total_returned"].as_u64().unwrap(), 2);
        assert_eq!(limited_summary["has_more"].as_bool().unwrap(), false);

        setup.cleanup();
    }

    #[tracing_test::traced_test]
    #[tokio::test(flavor = "multi_thread")]
    async fn test_returns_empty_result_for_nonexistent_definition() {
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

        // Test finding references to a non-existent method
        let result = tool
            .call(object(json!({
                "definition_name": "nonExistentMethod",
                "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
                "surrounding_lines": 2,
                "offset": 0,
                "limit": 10,
            })))
            .unwrap();

        let content = result.content.expect("Expected content in result");
        assert!(!content.is_empty(), "Expected non-empty content");

        let rmcp::model::Annotated { raw, .. } = &content[0];
        let json_str = match raw {
            rmcp::model::RawContent::Text(text_content) => &text_content.text,
            _ => panic!("Expected text content"),
        };

        let parsed: serde_json::Value =
            serde_json::from_str(json_str).expect("Expected valid JSON in content");

        let references = parsed["references"].as_array().unwrap();
        let summary = &parsed["summary"];

        assert_eq!(
            references.len(),
            0,
            "Expected no references for non-existent method"
        );
        assert_eq!(summary["total_found"].as_u64().unwrap(), 0);
        assert_eq!(summary["total_returned"].as_u64().unwrap(), 0);
        assert_eq!(summary["has_more"].as_bool().unwrap(), false);

        setup.cleanup();
    }

    #[tracing_test::traced_test]
    #[tokio::test(flavor = "multi_thread")]
    async fn test_returns_error_for_file_not_in_workspace() {
        let database = Arc::new(KuzuDatabase::new());
        let setup = setup_java_reference_pipeline(&database).await;

        database
            .get_or_create_database(&setup.database_path, None)
            .expect("Failed to create database");

        let tool: &dyn KnowledgeGraphTool = &GetReferencesTool::new(
            Arc::new(DatabaseQueryingService::new(database)),
            Arc::new(setup.workspace_manager.clone()),
        );

        // Test with a file that doesn't exist in the project
        let result = tool.call(object(json!({
            "definition_name": "bar",
            "absolute_file_path": "/non/existent/path/NonExistent.java",
            "surrounding_lines": 2,
            "offset": 0,
            "limit": 10,
        })));

        // This should return an error since the file is not in the workspace
        assert!(result.is_err(), "Expected error for invalid file path");

        setup.cleanup();
    }

    #[tracing_test::traced_test]
    #[tokio::test(flavor = "multi_thread")]
    async fn test_handles_invalid_parameter_values_gracefully() {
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

        let result_negative_lines = tool.call(object(json!({
            "definition_name": "bar",
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": -5,
            "offset": 0,
            "limit": 10,
        })));
        assert!(
            result_negative_lines.is_ok(),
            "Should handle negative surrounding_lines gracefully"
        );

        let result_large_limit = tool.call(object(json!({
            "definition_name": "bar",
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": 2,
            "offset": 0,
            "limit": 999999,
        })));
        assert!(
            result_large_limit.is_ok(),
            "Should handle oversized limit gracefully"
        );

        let result_zero_limit = tool.call(object(json!({
            "definition_name": "bar",
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": 2,
            "offset": 0,
            "limit": 0,
        })));
        assert!(
            result_zero_limit.is_ok(),
            "Should handle zero limit gracefully"
        );

        let result_negative_offset = tool.call(object(json!({
            "definition_name": "bar",
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": 2,
            "offset": -10,
            "limit": 10,
        })));
        assert!(
            result_negative_offset.is_ok(),
            "Should handle negative offset gracefully"
        );

        let result_large_surrounding = tool.call(object(json!({
            "definition_name": "bar",
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": 999,
            "offset": 0,
            "limit": 10,
        })));
        assert!(
            result_large_surrounding.is_ok(),
            "Should handle oversized surrounding_lines gracefully"
        );

        let result_missing_definition = tool.call(object(json!({
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": 2,
            "offset": 0,
            "limit": 10,
        })));
        assert!(
            result_missing_definition.is_err(),
            "Should return error for missing definition_name"
        );

        let result_missing_file_path = tool.call(object(json!({
            "definition_name": "bar",
            "surrounding_lines": 2,
            "offset": 0,
            "limit": 10,
        })));
        assert!(
            result_missing_file_path.is_err(),
            "Should return error for missing absolute_file_path"
        );

        let result_empty_definition = tool.call(object(json!({
            "definition_name": "",
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": 2,
            "offset": 0,
            "limit": 10,
        })));
        assert!(
            result_empty_definition.is_err(),
            "Should return error for empty definition_name"
        );

        let result_wrong_type_limit = tool.call(object(json!({
            "definition_name": "bar",
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": 2,
            "offset": 0,
            "limit": "not_a_number",
        })));
        assert!(
            result_wrong_type_limit.is_ok(),
            "Should handle non-numeric limit gracefully by using default"
        );

        let result_wrong_type_offset = tool.call(object(json!({
            "definition_name": "bar",
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": 2,
            "offset": "invalid",
            "limit": 10,
        })));
        assert!(
            result_wrong_type_offset.is_ok(),
            "Should handle non-numeric offset gracefully by using default"
        );

        let result_wrong_type_surrounding = tool.call(object(json!({
            "definition_name": "bar",
            "absolute_file_path": project.project_path.clone() + "/main/src/com/example/app/Foo.java",
            "surrounding_lines": "invalid",
            "offset": 0,
            "limit": 10,
        })));
        assert!(
            result_wrong_type_surrounding.is_ok(),
            "Should handle non-numeric surrounding_lines gracefully by using default"
        );

        setup.cleanup();
    }
}
