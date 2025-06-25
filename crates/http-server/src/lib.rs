use anyhow::Result;
use axum::{response::Json, routing::get, Router};
use http::HeaderValue;
use serde::Serialize;
use std::net::{SocketAddr, TcpListener};
use tower_http::cors::CorsLayer;

#[derive(Serialize)]
struct ServerInfo {
    port: u16,
}

async fn root_handler(port: u16) -> Json<ServerInfo> {
    Json(ServerInfo { port })
}

pub async fn run(port: u16) -> Result<()> {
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

    let app = Router::new()
        .route(
            "/",
            get({
                let shared_port = port;
                move || root_handler(shared_port)
            }),
        )
        .layer(cors_layer);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    tracing::info!("HTTP server listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

pub fn find_unused_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    Ok(port)
}
