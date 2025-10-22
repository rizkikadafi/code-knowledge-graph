use std::collections::HashMap;
use std::sync::Arc;

use crate::ProjectToolsService;
use crate::configuration::McpConfiguration;
use crate::tools::SEARCH_CODEBASE_DEFINITIONS_TOOL_NAME;
use crate::tools::SearchCodebaseDefinitionsTool;
use crate::tools::get_definition::GetDefinitionTool;
use crate::tools::get_definition::constants::GET_DEFINITION_TOOL_NAME;
use crate::tools::get_references::GET_REFERENCES_TOOL_NAME;
use crate::tools::get_references::tool::GetReferencesTool;
use crate::tools::import_usage::{IMPORT_USAGE_TOOL_NAME, ImportUsageTool};
use crate::tools::read_definitions::READ_DEFINITIONS_TOOL_NAME;
use crate::tools::read_definitions::tool::ReadDefinitionsTool;
use crate::tools::repo_map::{REPO_MAP_TOOL_NAME, RepoMapTool};
use crate::tools::types::KnowledgeGraphTool;
use async_trait::async_trait;
use database::kuzu::database::KuzuDatabase;
use database::querying::QueryingService;
use rmcp::model::CallToolResult;
use rmcp::model::JsonObject;
use rmcp::model::Tool;
use server_common::project_resolution_trait::ProjectResolver;

pub struct AvailableToolsService {
    tools: HashMap<String, Box<dyn KnowledgeGraphTool>>,
}

impl AvailableToolsService {
    pub fn new(
        query_service: Arc<dyn QueryingService>,
        database: Arc<KuzuDatabase>,
        project_resolver: Arc<dyn ProjectResolver>,
        configuration: Arc<McpConfiguration>,
    ) -> Self {
        let mut tools: HashMap<String, Box<dyn KnowledgeGraphTool>> = HashMap::new();

        if configuration.is_tool_enabled(SEARCH_CODEBASE_DEFINITIONS_TOOL_NAME) {
            tools.insert(
                SEARCH_CODEBASE_DEFINITIONS_TOOL_NAME.to_string(),
                Box::new(SearchCodebaseDefinitionsTool::new(
                    query_service.clone(),
                    database.clone(),
                    project_resolver.clone(),
                )),
            );
        }

        if configuration.is_tool_enabled(GET_REFERENCES_TOOL_NAME) {
            tools.insert(
                GET_REFERENCES_TOOL_NAME.to_string(),
                Box::new(GetReferencesTool::new(
                    query_service.clone(),
                    project_resolver.clone(),
                )),
            );
        }

        if configuration.is_tool_enabled(IMPORT_USAGE_TOOL_NAME) {
            tools.insert(
                IMPORT_USAGE_TOOL_NAME.to_string(),
                Box::new(ImportUsageTool::new(
                    query_service.clone(),
                    project_resolver.clone(),
                )),
            );
        }

        if configuration.is_tool_enabled(GET_DEFINITION_TOOL_NAME) {
            tools.insert(
                GET_DEFINITION_TOOL_NAME.to_string(),
                Box::new(GetDefinitionTool::new(
                    database.clone(),
                    project_resolver.clone(),
                )),
            );
        }

        if configuration.is_tool_enabled(READ_DEFINITIONS_TOOL_NAME) {
            tools.insert(
                READ_DEFINITIONS_TOOL_NAME.to_string(),
                Box::new(ReadDefinitionsTool::new(
                    query_service.clone(),
                    project_resolver.clone(),
                )),
            );
        }

        if configuration.is_tool_enabled(REPO_MAP_TOOL_NAME) {
            tools.insert(
                REPO_MAP_TOOL_NAME.to_string(),
                Box::new(RepoMapTool::new(
                    query_service.clone(),
                    project_resolver.clone(),
                )),
            );
        }

        Self { tools }
    }

    pub fn get_available_tools(&self) -> Vec<Tool> {
        self.tools.values().map(|tool| tool.to_mcp_tool()).collect()
    }

    pub async fn call_tool(
        &self,
        tool_name: &str,
        params: JsonObject,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        self.tools
            .get(tool_name)
            .ok_or(rmcp::ErrorData::new(
                rmcp::model::ErrorCode::INVALID_REQUEST,
                format!("Tool {tool_name} not found."),
                None,
            ))?
            .call(params)
            .await
    }
}

// Implement the ProjectToolsService trait to break circular dependencies
#[async_trait]
impl ProjectToolsService for AvailableToolsService {
    fn get_available_tools(&self) -> Vec<Tool> {
        self.get_available_tools()
    }

    async fn call_tool(
        &self,
        tool_name: &str,
        params: JsonObject,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        self.call_tool(tool_name, params).await
    }
}
