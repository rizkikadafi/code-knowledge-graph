use std::{borrow::Cow, sync::Arc};

use database::querying::{QueryLibrary, QueryingService};
use rmcp::model::{CallToolResult, Content, ErrorCode, JsonObject, Tool};
use serde_json::{Map, Value};
use std::path::PathBuf;

use crate::tools::types::KnowledgeGraphTool;

pub const ANALYZE_CODE_FILE_TOOL_NAME: &str = "analyze_code_file";
const ANALYZE_CODE_FILE_TOOL_DESCRIPTION: &str = "Analyzes the structure and dependencies of code files. \
Lists all class/function definitions, imports, exports, and key components. \
Essential for understanding file organization, dependencies, and codebase architecture before making modifications or providing guidance.";

pub struct AnalyzeCodeFileTool {
    pub query_service: Arc<dyn QueryingService>,
}

impl AnalyzeCodeFileTool {
    pub fn new(query_service: Arc<dyn QueryingService>) -> Self {
        Self { query_service }
    }

    fn get_definitions(
        &self,
        project_absolute_path: &str,
        file_path: &str,
        limit: u64,
    ) -> Result<Value, rmcp::ErrorData> {
        let def_query = QueryLibrary::get_file_definitions_query();
        let mut def_params = Map::new();
        def_params.insert(
            "file_path".to_string(),
            Value::String(file_path.to_string()),
        );
        def_params.insert("limit".to_string(), Value::Number(limit.into()));

        let mut def_result = self
            .query_service
            .execute_query(
                PathBuf::from(project_absolute_path),
                def_query.query,
                def_params,
            )
            .map_err(|e| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    format!("Could not execute definitions query: {e}."),
                    None,
                )
            })?;

        def_result.to_json(&def_query.result).map_err(|e| {
            rmcp::ErrorData::new(
                ErrorCode::INVALID_REQUEST,
                format!("Could not serialize definitions: {e}."),
                None,
            )
        })
    }

    fn get_imports(
        &self,
        project_absolute_path: &str,
        file_path: &str,
        limit: u64,
    ) -> Result<Value, rmcp::ErrorData> {
        let imp_query = QueryLibrary::get_file_imports_query();
        let mut imp_params = Map::new();
        imp_params.insert(
            "file_path".to_string(),
            Value::String(file_path.to_string()),
        );
        imp_params.insert("limit".to_string(), Value::Number(limit.into()));

        let mut imp_result = self
            .query_service
            .execute_query(
                PathBuf::from(project_absolute_path),
                imp_query.query,
                imp_params,
            )
            .map_err(|e| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    format!("Could not execute imports query: {e}."),
                    None,
                )
            })?;

        imp_result.to_json(&imp_query.result).map_err(|e| {
            rmcp::ErrorData::new(
                ErrorCode::INVALID_REQUEST,
                format!("Could not serialize imports: {e}."),
                None,
            )
        })
    }

    fn create_repomap_string(
        &self,
        file_path: &str,
        definitions: &Value,
        imports: &Value,
    ) -> String {
        let mut repomap_string = format!("FILE: {}\n", file_path);

        if let Some(defs) = definitions.as_array()
            && !defs.is_empty()
        {
            repomap_string.push_str("\nDEFINITIONS:\n");
            for def in defs {
                let name = def.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let fqn = def.get("fqn").and_then(|v| v.as_str()).unwrap_or("");
                let def_type = def
                    .get("definition_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("UNKNOWN");

                repomap_string.push_str(&format!("- {} {}: {}\n", def_type, name, fqn));
            }
        }

        if let Some(imps) = imports.as_array()
            && !imps.is_empty()
        {
            repomap_string.push_str("\nIMPORTS:\n");
            for imp in imps {
                let name = imp.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let path = imp
                    .get("import_path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let alias = imp.get("alias").and_then(|v| v.as_str()).unwrap_or("");

                if alias.is_empty() {
                    repomap_string.push_str(&format!("- {} from {}\n", name, path));
                } else {
                    repomap_string.push_str(&format!("- {} as {} from {}\n", name, alias, path));
                }
            }
        }

        repomap_string
    }
}

impl KnowledgeGraphTool for AnalyzeCodeFileTool {
    fn name(&self) -> &str {
        ANALYZE_CODE_FILE_TOOL_NAME
    }

    fn to_mcp_tool(&self) -> Tool {
        let mut properties = JsonObject::new();

        let mut project_property = JsonObject::new();
        project_property.insert("type".to_string(), Value::String("string".to_string()));
        project_property.insert(
            "description".to_string(),
            Value::String("The absolute path to the current project directory.".to_string()),
        );
        properties.insert(
            "project_absolute_path".to_string(),
            Value::Object(project_property),
        );

        let mut files_property = JsonObject::new();
        files_property.insert("type".to_string(), Value::String("array".to_string()));
        files_property.insert(
            "description".to_string(),
            Value::String("The absolute paths to the files to analyze.".to_string()),
        );
        let mut file_items = JsonObject::new();
        file_items.insert("type".to_string(), Value::String("string".to_string()));
        files_property.insert("items".to_string(), Value::Object(file_items));
        properties.insert("files".to_string(), Value::Object(files_property));

        let mut input_schema = JsonObject::new();
        input_schema.insert("type".to_string(), Value::String("object".to_string()));
        input_schema.insert("properties".to_string(), Value::Object(properties));
        input_schema.insert(
            "required".to_string(),
            Value::Array(vec![
                Value::String("project_absolute_path".to_string()),
                Value::String("files".to_string()),
            ]),
        );

        Tool {
            name: Cow::Borrowed(ANALYZE_CODE_FILE_TOOL_NAME),
            description: Some(Cow::Borrowed(ANALYZE_CODE_FILE_TOOL_DESCRIPTION)),
            input_schema: Arc::new(input_schema),
            output_schema: None,
            annotations: None,
        }
    }

    fn call(&self, params: JsonObject) -> Result<CallToolResult, rmcp::ErrorData> {
        let project_absolute_path = params.get("project_absolute_path").and_then(|v| v.as_str());
        if project_absolute_path.is_none() {
            return Err(rmcp::ErrorData::new(
                ErrorCode::INVALID_REQUEST,
                "Missing project_absolute_path".to_string(),
                None,
            ));
        }
        let project_absolute_path = project_absolute_path.unwrap();

        let files = params.get("files").and_then(|v| v.as_array());
        if files.is_none() {
            return Err(rmcp::ErrorData::new(
                ErrorCode::INVALID_REQUEST,
                "Missing files".to_string(),
                None,
            ));
        }
        let files = files.unwrap();
        let limit = 100;

        let mut results = Vec::new();

        for file_path_val in files {
            if let Some(file_path) = file_path_val.as_str() {
                let definitions = self.get_definitions(project_absolute_path, file_path, limit)?;
                let imports = self.get_imports(project_absolute_path, file_path, limit)?;

                let repomap_string = self.create_repomap_string(file_path, &definitions, &imports);

                let mut file_result = JsonObject::new();
                file_result.insert("file".to_string(), Value::String(file_path.to_string()));
                file_result.insert("repomap".to_string(), Value::String(repomap_string));
                results.push(Value::Object(file_result));
            }
        }

        Ok(CallToolResult::success(vec![
            Content::json(Value::Array(results)).unwrap(),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use database::testing::MockQueryingService;
    use std::sync::Arc;

    #[test]
    fn test_analyze_code_file_creates_repomap() {
        let file_path = "app/models/user_model.rb";
        let definitions = vec![
            vec![
                "app.models.user_model.UserModel".to_string(),
                "UserModel".to_string(),
                "class".to_string(),
                "4".to_string(),
                file_path.to_string(),
            ],
            vec![
                "app.models.user_model.UserModel.full_name".to_string(),
                "full_name".to_string(),
                "method".to_string(),
                "5".to_string(),
                file_path.to_string(),
            ],
        ];

        let imports = vec![vec![
            "BaseModel".to_string(),
            "base_model".to_string(),
            "BM".to_string(),
            "1".to_string(),
        ]];

        let mock_query_service = MockQueryingService::new()
            .with_return_data(
                vec![
                    "name".to_string(),
                    "import_path".to_string(),
                    "alias".to_string(),
                    "line_number".to_string(),
                ],
                imports,
            )
            .with_return_data(
                vec![
                    "fqn".to_string(),
                    "name".to_string(),
                    "definition_type".to_string(),
                    "line_number".to_string(),
                    "file_path".to_string(),
                ],
                definitions,
            );

        let tool = AnalyzeCodeFileTool::new(Arc::new(mock_query_service));

        let mut params = JsonObject::new();
        params.insert(
            "project_absolute_path".to_string(),
            Value::String("/test/project".to_string()),
        );
        params.insert(
            "files".to_string(),
            Value::Array(vec![Value::String(file_path.to_string())]),
        );

        let result = tool.call(params).unwrap();
        let text = result.content.unwrap()[0]
            .raw
            .as_text()
            .unwrap()
            .text
            .clone();

        assert!(text.contains("FILE: app/models/user_model.rb"));
        assert!(text.contains("DEFINITIONS:"));
        assert!(text.contains("class UserModel: app.models.user_model.UserModel"));
        assert!(text.contains("method full_name: app.models.user_model.UserModel.full_name"));
        assert!(text.contains("IMPORTS:"));
        assert!(text.contains("BaseModel as BM from base_model"));
    }
}
