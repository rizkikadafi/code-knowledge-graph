use anyhow::Error;
use querying::QueryParameterKind;
use rmcp::model::CallToolResult;
use rmcp::model::{JsonObject, Tool};
use serde_json::Value;

pub trait KnowledgeGraphTool: Send + Sync {
    fn name(&self) -> &str;
    fn to_mcp_tool(&self) -> Tool;
    fn call(&self, params: JsonObject) -> Result<CallToolResult, rmcp::Error>;
}

pub enum ToolParameterKind {
    String,
    Int,
    Float,
    Boolean,
    StringList,
    IntList,
    FloatList,
}

impl ToolParameterKind {
    pub fn from_query_kind(kind: QueryParameterKind) -> ToolParameterKind {
        match kind {
            QueryParameterKind::String => ToolParameterKind::String,
            QueryParameterKind::Int => ToolParameterKind::Int,
            QueryParameterKind::Float => ToolParameterKind::Float,
            QueryParameterKind::Boolean => ToolParameterKind::Boolean,
            QueryParameterKind::StringList => ToolParameterKind::StringList,
            QueryParameterKind::IntList => ToolParameterKind::IntList,
            QueryParameterKind::FloatList => ToolParameterKind::FloatList,
        }
    }

    pub fn to_mcp_tool_type(&self) -> String {
        match self {
            ToolParameterKind::String => "string".to_string(),
            ToolParameterKind::Int => "int".to_string(),
            ToolParameterKind::Float => "float".to_string(),
            ToolParameterKind::Boolean => "boolean".to_string(),
            ToolParameterKind::StringList => "string[]".to_string(),
            ToolParameterKind::IntList => "int[]".to_string(),
            ToolParameterKind::FloatList => "float[]".to_string(),
        }
    }
}

pub struct ToolParameter {
    pub name: &'static str,
    pub description: &'static str,
    pub required: bool,
    pub kind: ToolParameterKind,
    pub default: Option<Value>,
}

impl ToolParameter {
    pub fn to_mcp_tool_parameter(&self) -> serde_json::Value {
        let mut fields = serde_json::Map::new();
        fields.insert(
            "description".to_string(),
            serde_json::Value::String(self.description.to_string()),
        );
        fields.insert(
            "type".to_string(),
            serde_json::Value::String(self.kind.to_mcp_tool_type()),
        );

        if self.default.is_some() {
            fields.insert("default".to_string(), self.default.clone().unwrap());
        }

        serde_json::Value::Object(fields)
    }

    pub fn get_value(&self, params: JsonObject) -> Result<Value, Error> {
        let value = params.get(self.name);

        if value.is_none() {
            if self.required {
                return Err(anyhow::anyhow!(
                    "Parameter {} is required but not provided.",
                    self.name
                ));
            }

            return Ok(self.default.clone().unwrap_or(serde_json::Value::Null));
        }

        Ok(value.unwrap().clone())
    }
}
