use crate::{configuration::McpConfiguration, service::DefaultMcpService};
use axum::Router;
use database::kuzu::database::KuzuDatabase;
use database::querying::types::QueryingService;
use server_common::project_resolution_trait::ProjectResolver;
use rmcp::transport::sse_server::{SseServer, SseServerConfig};
use std::{net::SocketAddr, sync::Arc};
use tokio_util::sync::CancellationToken;

pub fn mcp_sse_router(
    bind: SocketAddr,
    query_service: Arc<dyn QueryingService>,
    project_resolver: Arc<dyn ProjectResolver>,
    database: Arc<KuzuDatabase>,
    configuration: Arc<McpConfiguration>,
) -> (Router, CancellationToken) {
    let (sse_server, router) = SseServer::new(SseServerConfig {
        bind,
        sse_path: "/".to_string(),
        post_path: "/message".to_string(),
        ct: CancellationToken::new(),
        sse_keep_alive: None,
    });

    let cancellation_token = sse_server.config.ct.child_token();

    sse_server.with_service(move || {
        DefaultMcpService::new(
            Arc::clone(&query_service),
            Arc::clone(&project_resolver),
            Arc::clone(&database),
            Arc::clone(&configuration),
        )
    });

    (router, cancellation_token)
}
