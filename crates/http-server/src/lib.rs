use crate::api::{
    IndexRequest, IndexProjectRequest, IndexingProgressResponse, ServerInfoResponse, StatusResponse,
    DeleteWorkspaceRequest, WorkspaceListResponse, WorkspaceFolderResponse, 
    ProjectResponse, DeleteWorkspaceResponse, WorkspaceStateChangeResponse,
};
use anyhow::Result;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::{
    http::StatusCode,
    response::{sse::Event, IntoResponse, Json, Sse},
    routing::{get, post},
    Router,
};
use indexer;
use mcp::types::{McpBatchResponse, McpRequest, McpResponse};
use mcp::{
    handlers::{handle_mcp_batch, handle_mcp_request},
    health_status,
};
use std::convert::Infallible;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;
use tokio_stream::wrappers::{errors::BroadcastStreamRecvError, BroadcastStream};
use tokio_stream::StreamExt;
use tower_http::cors::CorsLayer;
use workspace_manager::manifest::Status;
use workspace_manager::WorkspaceManager;
use axum_embed::ServeEmbed;
use rust_embed::Embed;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use tower::ServiceBuilder;
use tower_http::set_header::SetResponseHeaderLayer;

mod api;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum WorkspaceStateChange {
    WorkspaceAdded { workspace_path: String },
    WorkspaceRemoved { workspace_path: String },
    WorkspaceStatusChanged { workspace_path: String, status: Status },
    ProjectStatusChanged { workspace_path: String, project_path: String, status: Status },
}

#[derive(Clone)]
struct AppState {
    workspace_manager: Arc<WorkspaceManager>,
    state_broadcast: broadcast::Sender<WorkspaceStateChange>,
}

async fn info_handler(port: u16) -> Json<ServerInfoResponse> {
    Json(ServerInfoResponse { port })
}

async fn index_handler(
    State(state): State<AppState>,
    Json(payload): Json<IndexRequest>,
) -> impl IntoResponse {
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

    match state.workspace_manager.get_workspace_folder_info(&payload.workspace_folder) {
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
            match state.workspace_manager.register_workspace_folder(path) {
                Ok(discovery_result) => {
                    let _ = state.state_broadcast.send(WorkspaceStateChange::WorkspaceAdded {
                        workspace_path: discovery_result.workspace_folder_path.clone(),
                    });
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

    // Mark workspace as indexing and broadcast the state change
    let _ = state.state_broadcast.send(WorkspaceStateChange::WorkspaceStatusChanged {
        workspace_path: payload.workspace_folder.clone(),
        status: Status::Indexing,
    });

    let (tx, rx) = broadcast::channel(100);
    let broadcast_tx = state.state_broadcast.clone();
    spawn_indexing_task(payload.workspace_folder.clone(), Some(tx), state.workspace_manager.clone(), Some(broadcast_tx));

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

fn spawn_indexing_task(
    workspace_path: String, 
    progress_tx: Option<broadcast::Sender<String>>,
    workspace_manager: Arc<WorkspaceManager>,
    state_broadcast: Option<broadcast::Sender<WorkspaceStateChange>>,
) {
    tokio::spawn(async move {
        let workspace_path_buf = PathBuf::from(&workspace_path);
        let progress_tx_clone = progress_tx.clone();

        let task_result = tokio::task::spawn_blocking(move || {
            let config = indexer::indexer::IndexingConfig {
                worker_threads: 0,
                max_file_size: 5_000_000,
                respect_gitignore: true,
            };

            indexer::runner::run_workspace_indexer(
                &*workspace_manager,
                workspace_path_buf,
                &config,
                move |msg| {
                    if let Some(tx) = &progress_tx_clone {
                        if tx.send(msg.to_string()).is_err() {
                            tracing::warn!("SSE client disconnected.");
                        }
                    }
                }
            )
        })
        .await;

        match task_result {
            Ok(Ok(_stats)) => {
                tracing::info!("Indexing completed successfully.");
                if let Some(tx) = state_broadcast {
                    let _ = tx.send(WorkspaceStateChange::WorkspaceStatusChanged {
                        workspace_path,
                        status: Status::Indexed,
                    });
                }
            }
            Ok(Err(e)) => {
                let error_msg = format!("Indexing failed: {e}");
                tracing::error!("{}", error_msg);
                if let Some(tx) = progress_tx {
                    let _ = tx.send(error_msg);
                }
                if let Some(tx) = state_broadcast {
                    let _ = tx.send(WorkspaceStateChange::WorkspaceStatusChanged {
                        workspace_path,
                        status: Status::Error,
                    });
                }
            }
            Err(e) => {
                let error_msg = format!("Indexing task panicked: {e}");
                tracing::error!("{}", error_msg);
                if let Some(tx) = progress_tx {
                    let _ = tx.send(error_msg);
                }
                if let Some(tx) = state_broadcast {
                    let _ = tx.send(WorkspaceStateChange::WorkspaceStatusChanged {
                        workspace_path,
                        status: Status::Error,
                    });
                }
            }
        }
    });
}

async fn list_workspaces_handler(State(state): State<AppState>) -> impl IntoResponse {
    let workspace_folders = state.workspace_manager.list_workspace_folders();
    
    let mut workspace_responses = Vec::with_capacity(workspace_folders.len());
    let mut workspace_tasks = Vec::with_capacity(workspace_folders.len());
    
    for workspace_folder in workspace_folders {
        let workspace_folder_path = workspace_folder.workspace_folder_path.clone();
        let workspace_folder_clone = workspace_folder.clone();
        let workspace_manager = state.workspace_manager.clone();
        
        let task = tokio::spawn(async move {
            let projects = load_workspace_projects_efficiently(&workspace_folder_path, workspace_manager).await;
            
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

async fn load_workspace_projects_efficiently(
    workspace_folder_path: &str, 
    workspace_manager: Arc<WorkspaceManager>
) -> Vec<workspace_manager::ProjectInfo> {
    let workspace_path = workspace_folder_path.to_string();
    
    match tokio::task::spawn_blocking(move || {
        workspace_manager.list_projects_in_workspace(&workspace_path)
    }).await {
        Ok(projects) => projects,
        Err(_) => Vec::new(),
    }
}

async fn delete_workspace_handler(
    State(state): State<AppState>,
    Json(payload): Json<DeleteWorkspaceRequest>,
) -> impl IntoResponse {
    let workspace_path = &payload.workspace_folder;
    
    if state.workspace_manager.get_workspace_folder_info(workspace_path).is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(DeleteWorkspaceResponse {
                success: false,
                message: format!("Workspace not found: {}", workspace_path),
            }),
        ).into_response();
    }

    match state.workspace_manager.remove_workspace_folder(workspace_path) {
        Ok(true) => {
            let _ = state.state_broadcast.send(WorkspaceStateChange::WorkspaceRemoved {
                workspace_path: workspace_path.to_string(),
            });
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

async fn index_project_handler(
    State(state): State<AppState>,
    Json(payload): Json<IndexProjectRequest>,
) -> impl IntoResponse {
    let workspace_path = &payload.workspace_folder;
    let project_path = &payload.project_path;
    
    let path = std::path::Path::new(workspace_path);
    if !path.is_dir() {
        return (
            StatusCode::BAD_REQUEST,
            Json(StatusResponse {
                status: "workspace_path_is_not_a_directory".to_string(),
            }),
        )
            .into_response();
    }

    let project_info = match state.workspace_manager.get_project_info(workspace_path, project_path) {
        Some(info) => info,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(StatusResponse {
                    status: format!("Project not found: {}", project_path),
                }),
            )
                .into_response();
        }
    };

    if matches!(project_info.status, Status::Indexing) {
        return (
            StatusCode::CONFLICT,
            Json(StatusResponse {
                status: format!(
                    "Project is already being processed. Current status: {}",
                    project_info.status
                ),
            }),
        )
            .into_response();
    }
    
    println!("Indexing project: {} in workspace: {}", project_path, workspace_path);

    if let Err(e) = state.workspace_manager.mark_project_indexing(workspace_path, project_path) {
        tracing::error!("Failed to mark project as indexing: {}", e);
    } else {
        let _ = state.state_broadcast.send(WorkspaceStateChange::ProjectStatusChanged {
            workspace_path: workspace_path.to_string(),
            project_path: project_path.to_string(),
            status: Status::Indexing,
        });
    }

    let (tx, rx) = broadcast::channel(100);
    let broadcast_tx = state.state_broadcast.clone();
    spawn_project_indexing_task(
        workspace_path.clone(), 
        project_path.clone(), 
        Some(tx),
        state.workspace_manager.clone(),
        Some(broadcast_tx),
    );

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

fn spawn_project_indexing_task(
    workspace_path: String, 
    project_path: String, 
    progress_tx: Option<broadcast::Sender<String>>,
    workspace_manager: Arc<WorkspaceManager>,
    state_broadcast: Option<broadcast::Sender<WorkspaceStateChange>>,
) {
    tokio::spawn(async move {
        let progress_tx_clone = progress_tx.clone();
        let workspace_path_clone = workspace_path.clone();
        let project_path_clone = project_path.clone();

        let task_result = tokio::task::spawn_blocking(move || {
            let config = indexer::indexer::IndexingConfig {
                worker_threads: 0,
                max_file_size: 5_000_000,
                respect_gitignore: true,
            };

            indexer::runner::run_project_indexer(
                &*workspace_manager,
                workspace_path,
                project_path,
                &config,
                move |msg| {
                    if let Some(tx) = &progress_tx_clone {
                        if tx.send(msg.to_string()).is_err() {
                            tracing::warn!("SSE client disconnected.");
                        }
                    }
                }
            )
        })
        .await;

        match task_result {
            Ok(Ok(_result)) => {
                tracing::info!("Project indexing completed successfully.");
                if let Some(tx) = state_broadcast {
                    let _ = tx.send(WorkspaceStateChange::ProjectStatusChanged {
                        workspace_path: workspace_path_clone,
                        project_path: project_path_clone,
                        status: Status::Indexed,
                    });
                }
            }
            Ok(Err(e)) => {
                let error_msg = format!("Project indexing failed: {e}");
                tracing::error!("{}", error_msg);
                if let Some(tx) = progress_tx {
                    let _ = tx.send(error_msg);
                }
                if let Some(tx) = state_broadcast {
                    let _ = tx.send(WorkspaceStateChange::ProjectStatusChanged {
                        workspace_path: workspace_path_clone,
                        project_path: project_path_clone,
                        status: Status::Error,
                    });
                }
            }
            Err(e) => {
                let error_msg = format!("Project indexing task panicked: {e}");
                tracing::error!("{}", error_msg);
                if let Some(tx) = progress_tx {
                    let _ = tx.send(error_msg);
                }
                if let Some(tx) = state_broadcast {
                    let _ = tx.send(WorkspaceStateChange::ProjectStatusChanged {
                        workspace_path: workspace_path_clone,
                        project_path: project_path_clone,
                        status: Status::Error,
                    });
                }
            }
        }
    });
}

async fn workspace_stream_handler(State(state): State<AppState>) -> impl IntoResponse {
    let rx = state.state_broadcast.subscribe();
    
    let stream = BroadcastStream::new(rx)
        .map(|result: Result<WorkspaceStateChange, BroadcastStreamRecvError>| {
            let response = match result {
                Ok(change) => {
                    let (change_type, workspace_path, project_path, status) = match change {
                        WorkspaceStateChange::WorkspaceAdded { workspace_path } => {
                            ("workspace_added".to_string(), workspace_path, None, None)
                        }
                        WorkspaceStateChange::WorkspaceRemoved { workspace_path } => {
                            ("workspace_removed".to_string(), workspace_path, None, None)
                        }
                        WorkspaceStateChange::WorkspaceStatusChanged { workspace_path, status } => {
                            ("workspace_status_changed".to_string(), workspace_path, None, Some(status.to_string()))
                        }
                        WorkspaceStateChange::ProjectStatusChanged { workspace_path, project_path, status } => {
                            ("project_status_changed".to_string(), workspace_path, Some(project_path), Some(status.to_string()))
                        }
                    };
                    
                    WorkspaceStateChangeResponse {
                        change_type,
                        workspace_path,
                        project_path,
                        status,
                        timestamp: Utc::now(),
                    }
                }
                Err(_) => WorkspaceStateChangeResponse {
                    change_type: "error".to_string(),
                    workspace_path: "".to_string(),
                    project_path: None,
                    status: None,
                    timestamp: Utc::now(),
                }
            };
            
            Event::default()
                .json_data(response)
                .unwrap()
        })
        .map(|e| Ok(e) as Result<Event, Infallible>);

    Sse::new(stream)
        .keep_alive(
            axum::response::sse::KeepAlive::new()
                .interval(std::time::Duration::from_secs(30))
                .text("keep-alive")
        )
        .into_response()
}

#[derive(Embed, Clone)]
#[folder = "../../frontend/dist/"]
struct Assets;

pub async fn run_with_workspace_manager(
    port: u16, 
    workspace_manager: WorkspaceManager
) -> Result<()> {
    let (state_broadcast, _) = broadcast::channel(256);
    
    let state = AppState {
        workspace_manager: Arc::new(workspace_manager),
        state_broadcast,
    };

    let cors_layer = CorsLayer::new()
        .allow_origin(tower_http::cors::AllowOrigin::predicate(
            |origin: &HeaderValue, _| {
                if let Ok(origin_str) = origin.to_str() {
                    // Allow localhost origins (for direct access)
                    if let Ok(uri) = origin_str.parse::<http::Uri>() {
                        if uri.host() == Some("localhost") {
                            return true;
                        }
                    }
                    
                    // Allow VSCode webview origins
                    if origin_str.starts_with("vscode-webview://") {
                        return true;
                    }
                }
                false
            },
        ))
        .allow_headers([
            axum::http::header::CONTENT_TYPE,
            axum::http::header::AUTHORIZATION,
            axum::http::header::ACCEPT,
        ])
        .allow_credentials(false)
        .max_age(std::time::Duration::from_secs(3600));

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
        .route("/workspace/stream", get(workspace_stream_handler))
        .route("/workspace/delete", post(delete_workspace_handler))
        .route("/mcp", post(mcp_handler))
        .route("/mcp/batch", post(mcp_batch_handler))
        .route("/mcp/health", get(mcp_health_handler))
        .route("/project/index", post(index_project_handler))
        .with_state(state);

    let app = Router::new()
        .nest("/api", api_router)
        .fallback_service(serve_assets)
        .layer(
            ServiceBuilder::new()
                .layer(cors_layer)
                .layer(SetResponseHeaderLayer::overriding(
                    axum::http::header::X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                ))
                .layer(SetResponseHeaderLayer::overriding(
                    axum::http::header::REFERRER_POLICY,
                    HeaderValue::from_static("strict-origin-when-cross-origin"),
                ))
        );

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    tracing::info!("HTTP server listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

pub async fn run(port: u16) -> Result<()> {
    let workspace_manager = WorkspaceManager::new_system_default()
        .map_err(|e| anyhow::anyhow!("Failed to create workspace manager: {}", e))?;
    
    run_with_workspace_manager(port, workspace_manager).await
}

pub fn find_unused_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    Ok(port)
}
