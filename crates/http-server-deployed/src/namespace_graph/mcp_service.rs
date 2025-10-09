use crate::namespace_graph::mcp_adapter::NamespaceGraphMcpAdapter;
use rmcp::model::{
    Implementation, InitializeRequestParam, InitializeResult, ServerCapabilities, ToolsCapability,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use std::sync::Arc;

/// MCP service handler for namespace graph tools
pub struct NamespaceGraphMcpService {
    adapter: Arc<NamespaceGraphMcpAdapter>,
}

impl NamespaceGraphMcpService {
    pub fn new(adapter: Arc<NamespaceGraphMcpAdapter>) -> Self {
        Self { adapter }
    }
}

impl ServerHandler for NamespaceGraphMcpService {
    async fn initialize(
        &self,
        request: InitializeRequestParam,
        _context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        Ok(InitializeResult {
            protocol_version: request.protocol_version,
            capabilities: ServerCapabilities {
                tools: Some(ToolsCapability {
                    list_changed: Some(false),
                }),
                ..Default::default()
            },
            server_info: Implementation::default(),
            instructions: None,
        })
    }

    async fn list_tools(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParam>,
        _context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::ListToolsResult, ErrorData> {
        Ok(rmcp::model::ListToolsResult {
            tools: self.adapter.get_mcp_tools(),
            next_cursor: None,
        })
    }

    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParam,
        _context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::CallToolResult, ErrorData> {
        let arguments = request
            .arguments
            .map(|map| serde_json::Value::Object(map))
            .unwrap_or(serde_json::Value::Object(serde_json::Map::new()));

        self.adapter
            .call_tool(request.name.as_ref(), arguments)
            .await
            .map_err(|e| ErrorData::new(rmcp::model::ErrorCode::INTERNAL_ERROR, e, None))
    }
}
