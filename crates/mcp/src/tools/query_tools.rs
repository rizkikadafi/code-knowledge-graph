use crate::tools::types::{KnowledgeGraphTool, ToolParameter, ToolParameterKind};
use querying::{Query, QueryParameter, service::QueryingService};
use rmcp::model::{CallToolResult, Content, JsonObject, Tool};
use serde_json;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

pub struct QueryKnowledgeGraphTool {
    query_service: Arc<QueryingService>,
    name: &'static str,
    description: &'static str,
    query: &'static str,
    parameters: HashMap<&'static str, ToolParameter>,
}

impl QueryKnowledgeGraphTool {
    pub fn new(query_service: Arc<QueryingService>, query: Query) -> Self {
        Self {
            query_service,
            name: query.slug,
            description: query.description,
            query: query.query,
            parameters: extract_parameters(query.parameters),
        }
    }
}

const PROJECT_PARAMETER: ToolParameter = ToolParameter {
    name: "project",
    description: "The project to execute the query on. This is the path to current project directory.",
    required: true,
    kind: ToolParameterKind::String,
    default: None,
};

impl KnowledgeGraphTool for QueryKnowledgeGraphTool {
    fn name(&self) -> &str {
        self.name
    }

    fn to_mcp_tool(&self) -> Tool {
        let (properties, required) = self.parameters.iter().fold(
            (JsonObject::new(), Vec::new()),
            |(mut properties, mut required), (name, parameter)| {
                properties.insert(name.to_string(), parameter.to_mcp_tool_parameter());

                if parameter.required {
                    required.push(name.to_string());
                }

                (properties, required)
            },
        );

        let mut input_schema = JsonObject::new();
        input_schema.insert(
            "type".to_string(),
            serde_json::Value::String("object".to_string()),
        );
        input_schema.insert(
            "properties".to_string(),
            serde_json::Value::Object(properties),
        );
        input_schema.insert(
            "required".to_string(),
            serde_json::Value::Array(
                required
                    .into_iter()
                    .map(serde_json::Value::String)
                    .collect(),
            ),
        );

        Tool {
            name: Cow::Borrowed(self.name),
            description: Cow::Borrowed(self.description),
            input_schema: Arc::new(input_schema),
        }
    }

    fn call(&self, params: JsonObject) -> Result<CallToolResult, rmcp::Error> {
        let mut query_params = JsonObject::with_capacity(self.parameters.len());

        for (name, parameter) in &self.parameters {
            let value = parameter.get_value(params.clone()).map_err(|e| {
                rmcp::Error::new(
                    rmcp::model::ErrorCode::INVALID_PARAMS,
                    format!("Could not get value for parameter {name}: {e}"),
                    None,
                )
            })?;

            query_params.insert(name.to_string(), value);
        }

        let project_path = query_params.remove(PROJECT_PARAMETER.name);
        if project_path.is_none() {
            return Err(rmcp::Error::new(
                rmcp::model::ErrorCode::INVALID_PARAMS,
                "Parameter 'project' is required to create a query but not provided.",
                None,
            ));
        }

        let mut result = self
            .query_service
            .execute_query(
                project_path.unwrap().as_str().unwrap(),
                self.query,
                query_params,
            )
            .map_err(|e| {
                rmcp::Error::new(
                    rmcp::model::ErrorCode::INVALID_REQUEST,
                    format!("Could not execute query: {e}."),
                    None,
                )
            })?;

        let json_result = result.to_json().map_err(|e| {
            rmcp::Error::new(
                rmcp::model::ErrorCode::INVALID_REQUEST,
                format!("Could not convert query result to JSON: {e}."),
                None,
            )
        })?;

        Ok(CallToolResult::success(vec![
            Content::json(json_result).unwrap(),
        ]))
    }
}

fn extract_parameters(
    parameters: HashMap<&'static str, QueryParameter>,
) -> HashMap<&'static str, ToolParameter> {
    let mut result = HashMap::with_capacity(parameters.len());

    for (name, parameter) in parameters {
        result.insert(
            name,
            ToolParameter {
                name,
                description: parameter.description,
                required: parameter.required,
                kind: ToolParameterKind::from_query_kind(parameter.kind),
                default: parameter.default,
            },
        );
    }

    result.insert(PROJECT_PARAMETER.name, PROJECT_PARAMETER);

    result
}
