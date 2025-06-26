use crate::{
    api::{
        IndexRequest, IndexingProgressResponse, ServerInfoResponse, StatusResponse,
        WorkspacePathRequest, WorkspaceResponse,
    },
    workspace::WORKSPACE_MANAGER,
};
use anyhow::Result;
use axum::{
    http::StatusCode,
    response::{sse::Event, IntoResponse, Json, Sse},
    routing::{get, post},
    Router,
};
use indexer::runner::run_indexing_core;
use std::convert::Infallible;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::StreamExt;
use tower_http::cors::CorsLayer;

mod api;
mod workspace;

async fn root_handler(port: u16) -> Json<ServerInfoResponse> {
    Json(ServerInfoResponse { port })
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

    let workspace = WORKSPACE_MANAGER.get_or_create(&payload.workspace);
    let response = WorkspaceResponse {
        path: workspace.path.clone(),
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

async fn run_indexing_task(workspace_path: String, tx: mpsc::Sender<String>) {
    let output_path = PathBuf::from(&workspace_path).join(".gkg/output");
    let db_path = PathBuf::from(&workspace_path).join(".gkg/db");

    let workspace_path_clone = workspace_path.clone();

    let result = tokio::task::spawn_blocking(move || {
        let progress_reporter = |msg: &str| {
            if tx.blocking_send(msg.to_string()).is_err() {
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

    let mut workspaces = WORKSPACE_MANAGER.workspaces.lock().unwrap();
    if let Some(workspace) = workspaces.get_mut(&workspace_path) {
        workspace.indexing = false;
        tracing::info!("Indexing finished for {}", workspace.path);
    }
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

    let workspace_path = payload.workspace;
    let mut workspaces = WORKSPACE_MANAGER.workspaces.lock().unwrap();

    let workspace = match workspaces.get_mut(&workspace_path) {
        Some(workspace) => workspace,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(StatusResponse {
                    status: "workspace_not_loaded".to_string(),
                }),
            )
                .into_response();
        }
    };

    if workspace.indexing {
        return (
            StatusCode::CONFLICT,
            Json(StatusResponse {
                status: "indexing_in_progress".to_string(),
            }),
        )
            .into_response();
    } else {
        workspace.indexing = true;
    }

    let (tx, rx) = mpsc::channel(100);

    tokio::spawn(run_indexing_task(workspace_path.clone(), tx));

    let stream = ReceiverStream::new(rx).map(|progress| {
        Ok(Event::default()
            .json_data(IndexingProgressResponse { message: progress })
            .unwrap()) as Result<_, Infallible>
    });

    Sse::new(stream).into_response()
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
