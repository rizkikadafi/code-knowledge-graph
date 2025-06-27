use crate::{
    api::{
        IndexRequest, IndexingProgressResponse, ServerInfoResponse, StatusResponse,
        WorkspacePathRequest, WorkspaceResponse,
    },
    workspace::{Workspace, WORKSPACE_MANAGER},
};
use anyhow::Result;
use axum::{
    http::StatusCode,
    response::{sse::Event, IntoResponse, Json, Sse},
    routing::{get, post},
    Router,
};
use indexer::runner::run_indexing_core;
use mcp::handlers::{handle_mcp_batch, handle_mcp_request};
use mcp::types::{McpBatchResponse, McpRequest, McpResponse};
use std::convert::Infallible;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tokio_stream::wrappers::{errors::BroadcastStreamRecvError, BroadcastStream};
use tokio_stream::StreamExt;
use tower_http::cors::CorsLayer;

mod api;
mod workspace;

async fn root_handler(port: u16) -> Json<ServerInfoResponse> {
    Json(ServerInfoResponse { port })
}

async fn health_handler() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "healthy",
        "service": "knowledge-graph-mcp-server",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

async fn load_workspace_handler(Json(payload): Json<WorkspacePathRequest>) -> impl IntoResponse {
    let path = std::path::Path::new(&payload.workspace);
    if !path.is_dir() {
        return (
            StatusCode::BAD_REQUEST,
            Json(StatusResponse {
                status: "path_is_not_a_directory".to_string(),
            }),
        )
            .into_response();
    }

    let gkg_output_path = path.join(".gkg/output");
    let gkg_db_path = path.join(".gkg/db");

    if let Err(e) = std::fs::create_dir_all(&gkg_output_path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(StatusResponse {
                status: format!("failed_to_create_output_dir: {}", e),
            }),
        )
            .into_response();
    }

    if let Err(e) = std::fs::create_dir_all(&gkg_db_path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(StatusResponse {
                status: format!("failed_to_create_db_dir: {}", e),
            }),
        )
            .into_response();
    }

    let workspace_arc = WORKSPACE_MANAGER.get_or_create(&payload.workspace);
    let workspace_path = payload.workspace.clone();

    {
        let mut workspace = workspace_arc.lock().unwrap();
        let should_start_job = if let Some(job) = &workspace.indexing_job {
            job.handle.is_finished()
        } else {
            true
        };

        if should_start_job {
            tracing::info!("Starting indexing job for {}", &workspace_path);
            let (tx, _rx) = broadcast::channel(100);

            let handle = tokio::spawn(run_indexing_task(
                workspace_path,
                tx.clone(),
                workspace_arc.clone(),
            ));

            workspace.indexing_job = Some(crate::workspace::IndexingJob {
                progress_tx: tx,
                handle,
            });
        } else {
            tracing::info!("Indexing job already in progress for {}", &workspace_path);
        }
    }

    let response = {
        let workspace = workspace_arc.lock().unwrap();
        WorkspaceResponse {
            path: workspace.path.clone(),
        }
    };

    (StatusCode::CREATED, Json(response)).into_response()
}

async fn unload_workspace_handler(Json(payload): Json<WorkspacePathRequest>) -> impl IntoResponse {
    let path = std::path::Path::new(&payload.workspace);
    if !path.is_dir() {
        return (
            StatusCode::BAD_REQUEST,
            Json(StatusResponse {
                status: "path_is_not_a_directory".to_string(),
            }),
        )
            .into_response();
    }

    if WORKSPACE_MANAGER.remove(&payload.workspace).is_some() {
        (
            StatusCode::OK,
            Json(StatusResponse {
                status: "unloaded".to_string(),
            }),
        )
            .into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(StatusResponse {
                status: "not_found".to_string(),
            }),
        )
            .into_response()
    }
}

async fn run_indexing_task(
    workspace_path: String,
    tx: broadcast::Sender<String>,
    workspace_arc: Arc<Mutex<Workspace>>,
) {
    let output_path = PathBuf::from(&workspace_path).join(".gkg/output");
    let db_path = PathBuf::from(&workspace_path).join(".gkg/db");

    let workspace_path_clone = workspace_path.clone();

    let result = tokio::task::spawn_blocking(move || {
        let progress_reporter = |msg: &str| {
            if tx.send(msg.to_string()).is_err() {
                tracing::warn!("Failed to send progress update");
            }
        };

        run_indexing_core(
            PathBuf::from(&workspace_path_clone),
            0,
            output_path,
            Some(db_path),
            &progress_reporter,
        )
    })
    .await;

    match result {
        Ok(Err(e)) => {
            tracing::error!("Indexing failed: {}", e);
        }
        Err(e) => {
            tracing::error!("Task failed: {}", e);
        }
        _ => {}
    }

    let mut workspace = workspace_arc.lock().unwrap();
    workspace.indexing_job = None;
    tracing::info!("Indexing finished for {}", workspace.path);
}

async fn index_handler(Json(payload): Json<IndexRequest>) -> impl IntoResponse {
    let path = std::path::Path::new(&payload.workspace);
    if !path.is_dir() {
        return (
            StatusCode::BAD_REQUEST,
            Json(StatusResponse {
                status: "path_is_not_a_directory".to_string(),
            }),
        )
            .into_response();
    }

    let workspace_arc = WORKSPACE_MANAGER.get_or_create(&payload.workspace);
    let mut workspace = workspace_arc.lock().unwrap();

    if let Some(job) = &workspace.indexing_job {
        if !job.handle.is_finished() {
            let rx = job.progress_tx.subscribe();
            let stream = BroadcastStream::new(rx)
                .map(|result: Result<String, BroadcastStreamRecvError>| {
                    let progress = match result {
                        Ok(p) => p,
                        Err(e) => format!("Error receiving progress: {}", e),
                    };
                    Event::default()
                        .json_data(IndexingProgressResponse { message: progress })
                        .unwrap()
                })
                .map(|e| Ok(e) as Result<Event, Infallible>);

            return Sse::new(stream).into_response();
        }
    }

    let (tx, rx) = broadcast::channel(100);

    let workspace_path = payload.workspace;
    let handle = tokio::spawn(run_indexing_task(
        workspace_path.clone(),
        tx.clone(),
        workspace_arc.clone(),
    ));

    workspace.indexing_job = Some(crate::workspace::IndexingJob {
        progress_tx: tx,
        handle,
    });

    let stream = BroadcastStream::new(rx)
        .map(|result: Result<String, BroadcastStreamRecvError>| {
            let progress = match result {
                Ok(p) => p,
                Err(e) => format!("Error receiving progress: {}", e),
            };
            Event::default()
                .json_data(IndexingProgressResponse { message: progress })
                .unwrap()
        })
        .map(|e| Ok(e) as Result<Event, Infallible>);

    Sse::new(stream).into_response()
}

// MCP route handlers
async fn mcp_handler(Json(payload): Json<McpRequest>) -> Json<McpResponse<serde_json::Value>> {
    Json(handle_mcp_request(payload))
}

async fn mcp_batch_handler(Json(requests): Json<Vec<McpRequest>>) -> Json<McpBatchResponse> {
    Json(handle_mcp_batch(requests))
}

pub async fn run(port: u16) -> Result<()> {
    // TODO: Use proper CORS policy to allow only localhost
    /* let cors_layer = CorsLayer::new().allow_origin(tower_http::cors::AllowOrigin::predicate(
        |origin: &HeaderValue, _| {
            if let Ok(origin_str) = origin.to_str() {
                if let Ok(uri) = origin_str.parse::<http::Uri>() {
                    return uri.host() == Some("localhost");
                }
            }
            false
        },
    )); */
    let cors_layer = CorsLayer::new().allow_origin(tower_http::cors::AllowOrigin::any());

    let app = Router::new()
        .route(
            "/",
            get({
                let shared_port = port;
                move || root_handler(shared_port)
            }),
        )
        .route("/workspace/index", post(index_handler))
        .route("/workspace/load", post(load_workspace_handler))
        .route("/workspace/unload", post(unload_workspace_handler))
        .route("/mcp", post(mcp_handler))
        .route("/mcp/batch", post(mcp_batch_handler))
        .route("/mcp/health", get(health_handler))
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
