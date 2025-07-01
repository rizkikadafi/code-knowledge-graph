use crate::tools::{available_tools_service::AvailableToolsService, call::handle_tool_call_internal};
use rmcp::model::{
    Implementation, InitializeRequest, InitializeResult, ServerCapabilities, ToolsCapability,
};
use std::sync::Arc;
use querying::QueryingService;
use tracing::info;
    
pub struct McpService {
    available_tools_service: AvailableToolsService,
}

impl McpService {
    pub fn new(query_service: Arc<QueryingService>) -> Self {
        Self {
            available_tools_service: AvailableToolsService::new(query_service),
        }
    }

    pub fn initialize(&self, request: InitializeRequest) -> InitializeResult {
        InitializeResult {
            protocol_version: request.params.protocol_version,
            capabilities: ServerCapabilities {
                tools: Some(ToolsCapability {
                    list_changed: Some(false),
                }),
                ..Default::default()
            },
            server_info: Implementation::default(),
            instructions: None,
        }
    }

    pub fn on_initialized(&self) {
        info!("MCP server initialized.");
    }

    pub fn list_tools(
        &self,
        _request: rmcp::model::PaginatedRequestParam,
    ) -> Result<rmcp::model::ListToolsResult, rmcp::Error> {
        Ok(rmcp::model::ListToolsResult {
            tools: self.available_tools_service.get_available_tools(),
            next_cursor: None,
        })
    }

    pub fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParam,
    ) -> Result<rmcp::model::CallToolResult, rmcp::Error> {
        Ok(handle_tool_call_internal(request))
    }
}
