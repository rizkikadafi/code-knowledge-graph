use std::{borrow::Cow, collections::HashMap, sync::Arc};

use rmcp::model::Tool;
use querying::{Query, QueryLibrary, QueryingService};
use serde_json::Map;


pub struct AvailableToolsService {
    tools: Vec<Tool>,
    queries: HashMap<String, Query>,
    query_service: Arc<QueryingService>,
}

impl AvailableToolsService {
    pub fn new(query_service: Arc<QueryingService>) -> Self {
        let tools = QueryLibrary::all_queries().into_iter().map(|query| Tool {
            name: Cow::Owned(query.slug.clone()),
            description: Cow::Owned(query.description.clone()),
            input_schema: Arc::new(json_schema_to_input_schema(query.parameters.clone())),
        }).collect();

        let queries = QueryLibrary::all_queries().into_iter().map(|query| (query.slug.clone(), query)).collect();
        
        Self { tools, queries, query_service }
    }

    pub fn get_available_tools(&self) -> Vec<Tool> {
        self.tools.clone()
    }

    pub fn call_tool(&self, tool_name: &str, params: serde_json::Value) -> Result<serde_json::Value, rmcp::Error> {
        let query = self.queries.get(tool_name);
        
        if query.is_none() {
            return Err(rmcp::Error::new(rmcp::model::ErrorCode::RESOURCE_NOT_FOUND, format!("Tool {} not found", tool_name), None));
        }

        let result = self.query_service.execute_query_json(query.unwrap().query, params);
        if result.is_err() {
            return Err(rmcp::Error::new(rmcp::model::ErrorCode::INTERNAL_ERROR, format!("Error calling tool {}: {}", tool_name, result.err().unwrap()), None));
        }

        Ok(result.unwrap())
    }
}

fn json_schema_to_input_schema(json_schema: serde_json::Value) -> Map<String, serde_json::Value> {
    let mut input_schema = Map::new();
    for (key, value) in json_schema.as_object().unwrap() {
        input_schema.insert(key.clone(), value.clone());
    }
    input_schema
}