use std::collections::HashMap;
use std::sync::Arc;

use crate::tools::query_tools::QueryKnowledgeGraphTool;
use crate::tools::types::KnowledgeGraphTool;
use querying::{QueryLibrary, QueryingService};
use rmcp::model::CallToolResult;
use rmcp::model::JsonObject;
use rmcp::model::Tool;

pub struct AvailableToolsService {
    tools: HashMap<String, Box<dyn KnowledgeGraphTool>>,
}

impl AvailableToolsService {
    pub fn new(query_service: Arc<dyn QueryingService>) -> Self {
        let mut tools: HashMap<String, Box<dyn KnowledgeGraphTool>> = HashMap::new();

        for query in QueryLibrary::all_queries() {
            tools.insert(
                query.slug.to_string(),
                Box::new(QueryKnowledgeGraphTool::new(query_service.clone(), query)),
            );
        }

        Self { tools }
    }

    pub fn get_available_tools(&self) -> Vec<Tool> {
        self.tools.values().map(|tool| tool.to_mcp_tool()).collect()
    }

    pub fn call_tool(
        &self,
        tool_name: &str,
        params: JsonObject,
    ) -> Result<CallToolResult, rmcp::Error> {
        self.tools
            .get(tool_name)
            .ok_or(rmcp::Error::new(
                rmcp::model::ErrorCode::INVALID_REQUEST,
                format!("Tool {tool_name} not found."),
                None,
            ))?
            .call(params)
    }
}
