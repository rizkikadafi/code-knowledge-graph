use crate::{configuration::McpConfiguration, service::DefaultMcpService};
use database::kuzu::database::KuzuDatabase;
use database::querying::types::QueryingService;
use server_common::project_resolution_trait::ProjectResolver;
use rmcp::transport::streamable_http_server::{
    StreamableHttpService, session::local::LocalSessionManager,
};
use std::sync::Arc;

pub fn mcp_http_service(
    query_service: Arc<dyn QueryingService>,
    project_resolver: Arc<dyn ProjectResolver>,
    database: Arc<KuzuDatabase>,
    configuration: Arc<McpConfiguration>,
) -> StreamableHttpService<DefaultMcpService> {
    StreamableHttpService::new(
        move || {
            Ok(DefaultMcpService::new(
                Arc::clone(&query_service),
                Arc::clone(&project_resolver),
                Arc::clone(&database),
                Arc::clone(&configuration),
            ))
        },
        Arc::new(LocalSessionManager::default()),
        Default::default(),
    )
}
