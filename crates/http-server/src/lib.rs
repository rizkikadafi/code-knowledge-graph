use crate::api::{
    IndexRequest, IndexingProgressResponse, ServerInfoResponse, StatusResponse,
    DeleteWorkspaceRequest, WorkspaceListResponse, WorkspaceFolderResponse, 
    ProjectResponse, DeleteWorkspaceResponse,
};
use anyhow::Result;
use axum::http::HeaderValue;
use axum::{
    http::StatusCode,
    response::{sse::Event, IntoResponse, Json, Sse},
    routing::{get, post},
    Router,
};
use indexer::runner::run_client_indexer;
use mcp::types::{McpBatchResponse, McpRequest, McpResponse};
use mcp::{
    handlers::{handle_mcp_batch, handle_mcp_request},
    health_status,
};
use once_cell::sync::Lazy;
use std::convert::Infallible;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use tokio::sync::broadcast;
use tokio_stream::wrappers::{errors::BroadcastStreamRecvError, BroadcastStream};
use tokio_stream::StreamExt;
use tower_http::cors::CorsLayer;
use workspace_manager::manifest::Status;
use workspace_manager::WorkspaceManager;
use axum_embed::ServeEmbed;
use rust_embed::Embed;

mod api;

pub static WORKSPACE_MANAGER: Lazy<WorkspaceManager> =
    Lazy::new(|| WorkspaceManager::new_system_default().unwrap());

async fn info_handler(port: u16) -> Json<ServerInfoResponse> {
    Json(ServerInfoResponse { port })
}

async fn index_handler(Json(payload): Json<IndexRequest>) -> impl IntoResponse {
    let path = std::path::Path::new(&payload.workspace_folder);
    if !path.is_dir() {
        return (
            StatusCode::BAD_REQUEST,
            Json(StatusResponse {
                status: "path_is_not_a_directory".to_string(),
            }),
        )
            .into_response();
    }

    match WORKSPACE_MANAGER.get_workspace_folder_info(&payload.workspace_folder) {
        Some(info) => {
            if matches!(info.status, Status::Indexing) {
                return (
                    StatusCode::CONFLICT,
                    Json(StatusResponse {
                        status: format!(
                            "Workspace is already being processed. Current status: {}",
                            info.status
                        ),
                    }),
                )
                    .into_response();
            }
        }
        None => {
            match WORKSPACE_MANAGER.register_workspace_folder(path) {
                Ok(_discovery_result) => {
                    // Registration successful, continue with indexing
                }
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(StatusResponse {
                            status: format!("failed_to_register_workspace: {e}"),
                        }),
                    )
                        .into_response();
                }
            }
        }
    }
    
    println!("Indexing workspace folder: {:?}", payload.workspace_folder);

    let (tx, rx) = broadcast::channel(100);
    spawn_indexing_task(payload.workspace_folder, Some(tx));

    let stream = BroadcastStream::new(rx)
        .map(|result: Result<String, BroadcastStreamRecvError>| {
            let progress = match result {
                Ok(p) => p,
                Err(e) => format!("Error receiving progress: {e}"),
            };
            Event::default()
                .json_data(IndexingProgressResponse { message: progress })
                .unwrap()
        })
        .map(|e| Ok(e) as Result<Event, Infallible>);

    Sse::new(stream).into_response()
}

fn spawn_indexing_task(workspace_path: String, progress_tx: Option<broadcast::Sender<String>>) {
    tokio::spawn(async move {
        let workspace_path_buf = PathBuf::from(workspace_path);
        let progress_tx_clone = progress_tx.clone();

        let task_result = tokio::task::spawn_blocking(move || {
            run_client_indexer(workspace_path_buf, 0, move |msg| {
                if let Some(tx) = &progress_tx_clone {
                    if tx.send(msg.to_string()).is_err() {
                        tracing::warn!("SSE client disconnected.");
                    }
                }
            })
        })
        .await;

        match task_result {
            Ok(Ok(())) => tracing::info!("Indexing completed successfully."),
            Ok(Err(e)) => {
                let error_msg = format!("Indexing failed: {e}");
                tracing::error!("{}", error_msg);
                if let Some(tx) = progress_tx {
                    let _ = tx.send(error_msg);
                }
            }
            Err(e) => {
                let error_msg = format!("Indexing task panicked: {e}");
                tracing::error!("{}", error_msg);
                if let Some(tx) = progress_tx {
                    let _ = tx.send(error_msg);
                }
            }
        }
    });
}

async fn list_workspaces_handler() -> impl IntoResponse {
    let workspace_folders = WORKSPACE_MANAGER.list_workspace_folders();
    
    let mut workspace_responses = Vec::with_capacity(workspace_folders.len());

    let mut workspace_tasks = Vec::with_capacity(workspace_folders.len());
    
    for workspace_folder in workspace_folders {
        let workspace_folder_path = workspace_folder.workspace_folder_path.clone();
        let workspace_folder_clone = workspace_folder.clone();
        
        let task = tokio::spawn(async move {
            let projects = load_workspace_projects_efficiently(&workspace_folder_path).await;
            
            let mut project_responses = Vec::with_capacity(projects.len());

            for project in projects {
                project_responses.push(ProjectResponse {
                    project_path: project.project_path,
                    project_hash: project.project_hash,
                    status: project.status.to_string(),
                    last_indexed_at: project.last_indexed_at,
                    error_message: project.error_message,
                    database_path: project.database_path.to_string_lossy().into_owned(),
                    parquet_directory: project.parquet_directory.to_string_lossy().into_owned(),
                });
            }

            WorkspaceFolderResponse {
                workspace_folder_path: workspace_folder_clone.workspace_folder_path,
                data_directory_name: workspace_folder_clone.data_directory_name,
                status: workspace_folder_clone.status.to_string(),
                last_indexed_at: workspace_folder_clone.last_indexed_at,
                project_count: workspace_folder_clone.project_count,
                projects: project_responses,
            }
        });
        
        workspace_tasks.push(task);
    }

    for task in workspace_tasks {
        if let Ok(workspace_response) = task.await {
            workspace_responses.push(workspace_response);
        }
    }

    Json(WorkspaceListResponse {
        workspaces: workspace_responses,
    }).into_response()
}

async fn load_workspace_projects_efficiently(workspace_folder_path: &str) -> Vec<workspace_manager::ProjectInfo> {
    let workspace_path = workspace_folder_path.to_string();
    
    match tokio::task::spawn_blocking(move || {
        WORKSPACE_MANAGER.list_projects_in_workspace(&workspace_path)
    }).await {
        Ok(projects) => projects,
        Err(_) => Vec::new(),
    }
}

async fn delete_workspace_handler(Json(payload): Json<DeleteWorkspaceRequest>) -> impl IntoResponse {
    let workspace_path = &payload.workspace_folder;
    
    if WORKSPACE_MANAGER.get_workspace_folder_info(workspace_path).is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(DeleteWorkspaceResponse {
                success: false,
                message: format!("Workspace not found: {}", workspace_path),
            }),
        ).into_response();
    }

    match WORKSPACE_MANAGER.remove_workspace_folder(workspace_path) {
        Ok(true) => {
            (
                StatusCode::OK,
                Json(DeleteWorkspaceResponse {
                    success: true,
                    message: format!("Successfully removed workspace: {}", workspace_path),
                }),
            ).into_response()
        }
        Ok(false) => {
            (
                StatusCode::NOT_FOUND,
                Json(DeleteWorkspaceResponse {
                    success: false,
                    message: format!("Workspace not found: {}", workspace_path),
                }),
            ).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to remove workspace {}: {}", workspace_path, e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(DeleteWorkspaceResponse {
                    success: false,
                    message: format!("Failed to remove workspace: {}", e),
                }),
            ).into_response()
        }
    }
}

async fn mcp_handler(Json(payload): Json<McpRequest>) -> Json<McpResponse<serde_json::Value>> {
    Json(handle_mcp_request(payload))
}

async fn mcp_batch_handler(Json(requests): Json<Vec<McpRequest>>) -> Json<McpBatchResponse> {
    Json(handle_mcp_batch(requests))
}

async fn mcp_health_handler() -> Json<serde_json::Value> {
    Json(health_status())
}

#[derive(Embed, Clone)]
#[folder = "../../frontend/dist/"]
struct Assets;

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

    let serve_assets = ServeEmbed::<Assets>::new();
    
    let api_router = Router::new()
        .route(
            "/info",
            get({
                let shared_port = port;
                move || info_handler(shared_port)
            }),
        )
        .route("/workspace/index", post(index_handler))
        .route("/workspace/list", get(list_workspaces_handler))
        .route("/workspace/delete", post(delete_workspace_handler))
        .route("/mcp", post(mcp_handler))
        .route("/mcp/batch", post(mcp_batch_handler))
        .route("/mcp/health", get(mcp_health_handler));

    let app = Router::new()
        .nest("/api", api_router)
        .fallback_service(serve_assets)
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
