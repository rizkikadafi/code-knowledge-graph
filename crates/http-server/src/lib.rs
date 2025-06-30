pub mod api;
pub mod contract;
pub mod endpoints;

use crate::{
    contract::EndpointContract,
    endpoints::{
        info::InfoEndpoint,
        mcp::{mcp_batch_handler, mcp_handler},
        workspace_index::{WorkspaceIndexEndpoint, index_handler},
    },
    response::Json,
};
use axum::http::HeaderValue;
use axum::{Router, routing::{get, post}};
use mcp::McpService;
use axum_embed::ServeEmbed;
use mcp::types::{McpBatchResponse, McpRequest, McpResponse};
use mcp::{
    handlers::{handle_mcp_batch, handle_mcp_request},
    health_status,
};
use rust_embed::Embed;
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use tower::ServiceBuilder;
use tower_http::cors::CorsLayer;
use workspace_manager::WorkspaceManager;

#[derive(Clone)]
pub struct AppState {
    pub workspace_manager: Arc<WorkspaceManager>,
}

#[derive(Embed, Clone)]
#[folder = "../../frontend/dist/"]
struct Assets;

async fn mcp_handler(Json(payload): Json<McpRequest>) -> Json<McpResponse<serde_json::Value>> {
    Json(handle_mcp_request(payload))
}

async fn mcp_batch_handler(Json(requests): Json<Vec<McpRequest>>) -> Json<McpBatchResponse> {
    Json(handle_mcp_batch(requests))
}

async fn mcp_health_handler() -> Json<serde_json::Value> {
    Json(health_status())
}

pub async fn run(port: u16, workspace_manager: Arc<WorkspaceManager>) -> Result<()> {
    let cors_layer = CorsLayer::new().allow_origin(tower_http::cors::AllowOrigin::predicate(
        |origin: &HeaderValue, _| {
            if let Ok(origin_str) = origin.to_str() {
                if let Ok(uri) = origin_str.parse::<http::Uri>() {
                    return uri.host() == Some("localhost");
                }
            }
            false
        },
    ));

    let mcp_router = Router::new()
        .route("/", post(mcp_handler))
        .route("/batch", post(mcp_batch_handler))
        .with_state(Arc::new(McpService));

    let state = AppState { workspace_manager };
    let serve_assets = ServeEmbed::<Assets>::new();

    let api_router = Router::new()
        .route(
            InfoEndpoint::PATH,
            get({
                let shared_port = port;
                move || info_handler(shared_port)
            }),
        )
        .route(WorkspaceIndexEndpoint::PATH, post(index_handler))
        .nest("/mcp", mcp_router)
        .with_state(state)
        .layer(cors_layer);

    let app = Router::new()
        .nest("/api", api_router)
        .fallback_service(serve_assets)
        .layer(
            ServiceBuilder::new()
                .layer(cors_layer)
        );

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    tracing::info!("HTTP server listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

// The preferred port is an easter egg from "knowledge graph":
// 'k' -> 0x6b, 'g' -> 0x67 => 0x6b67 => 27495
const PREFERRED_PORT: u16 = 27495;

pub fn find_unused_port() -> Result<u16> {
    match TcpListener::bind(("127.0.0.1", PREFERRED_PORT)) {
        Ok(listener) => Ok(listener.local_addr()?.port()),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            tracing::info!(
                "Preferred port {} is busy, finding a random unused port",
                PREFERRED_PORT
            );
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let port = listener.local_addr()?.port();
            Ok(port)
        }
        Err(e) => {
            tracing::error!("Error finding unused port: {e}");
            Err(e.into())
        }
    }
}
