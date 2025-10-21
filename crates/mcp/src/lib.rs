pub mod configuration;
pub mod duo_configuration;
pub mod http;
pub mod service;
pub mod sse;
pub mod tools;

pub use duo_configuration::*;

pub const MCP_NAME: &str = "knowledge-graph";
pub const MCP_LOCAL_FILE: &str = "mcp.json";

use async_trait::async_trait;
use rmcp::model::{CallToolResult, JsonObject, Tool};

/// Trait for project-level MCP tools service
/// This trait allows http-server-deployed to use MCP tools without circular dependency
#[async_trait]
pub trait ProjectToolsService: Send + Sync {
    /// Get available tool definitions
    fn get_available_tools(&self) -> Vec<Tool>;

    /// Call a tool by name with parameters
    async fn call_tool(
        &self,
        tool_name: &str,
        params: JsonObject,
    ) -> Result<CallToolResult, rmcp::ErrorData>;
}
