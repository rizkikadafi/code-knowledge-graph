use std::{net::SocketAddr, path::{Path, PathBuf}};

use anyhow::Result;
use axum::{extract::State, http::StatusCode, response::IntoResponse, routing::post, Json, Router};
use serde::Deserialize;
use tokio::fs;
use tracing::{error, info};

use gitaly::{GitalyClient, GitalyConfig};

#[derive(Clone)]
struct AppState {
    data_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
struct TaskEnvelope {
    tasks: Vec<Task>,
    #[serde(default)]
    pull_frequency: Option<String>,
    #[serde(default)]
    truncate: bool,
    #[serde(default)]
    stop_indexing: bool,
}

#[derive(Debug, Deserialize)]
struct Task {
    name: String,
    payload: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct FetchRepoPayload {
    RepoID: u64,
    CommitSHA: Option<String>,
    GitalyConnectionInfo: GitalyConnectionInfo,
}

#[derive(Debug, Deserialize)]
struct GitalyConnectionInfo {
    Address: String,
    Token: Option<String>,
    Storage: String,
    Path: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();

    let bind_addr: SocketAddr = std::env::var("DEPLOYED_HTTP_BIND")
        .unwrap_or_else(|_| "0.0.0.0:8088".to_string())
        .parse()
        .expect("invalid DEPLOYED_HTTP_BIND");

    let data_dir = std::env::var("DEPLOYED_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| default_data_dir());
    fs::create_dir_all(&data_dir).await?;

    let state = AppState { data_dir };

    let app = Router::new()
        .route("/tasks", post(handle_tasks))
        .with_state(state);

    info!(%bind_addr, "listening");
    axum::serve(tokio::net::TcpListener::bind(bind_addr).await?, app).await?;
    Ok(())
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
}

fn default_data_dir() -> PathBuf {
    let base = dirs::data_dir().unwrap_or(std::env::temp_dir());
    base.join("knowledge-graph").join("repos")
}

async fn handle_tasks(
    State(state): State<AppState>,
    Json(envelope): Json<TaskEnvelope>,
) -> impl IntoResponse {
    for task in envelope.tasks.into_iter() {
        match task.name.as_str() {
            "fetch_repo" => {
                if let Err(err) = handle_fetch_repo(&state, task.payload).await {
                    error!(?err, "fetch_repo failed");
                    return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": err.to_string()})));
                }
            }
            "index_graph" => {
                if let Err(err) = handle_index_graph(&state, task.payload).await {
                    error!(?err, "index_graph failed");
                    return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": err.to_string()})));
                }
            }
            _ => {}
        }
    }
    (StatusCode::OK, Json(serde_json::json!({"ok": true})))
}

async fn handle_fetch_repo(state: &AppState, payload: serde_json::Value) -> Result<()> {
    let p: FetchRepoPayload = serde_json::from_value(payload)?;

    let cfg = GitalyConfig {
        address: p.GitalyConnectionInfo.Address,
        storage_name: p.GitalyConnectionInfo.Storage,
        relative_path: p.GitalyConnectionInfo.Path,
        token: p.GitalyConnectionInfo.Token,
    };
    let client = GitalyClient::connect(&cfg).await?;

    let repo_dir = repo_target_dir(&state.data_dir, p.RepoID, p.CommitSHA.as_deref());
    fs::create_dir_all(&repo_dir).await?;

    client
        .pull_and_extract_repository(&cfg, Path::new(&repo_dir), p.CommitSHA.as_deref())
        .await?;

    Ok(())
}

fn repo_target_dir(base: &Path, repo_id: u64, commit: Option<&str>) -> PathBuf {
    match commit {
        Some(c) => base.join(repo_id.to_string()).join(c),
        None => base.join(repo_id.to_string()).join("HEAD"),
    }
}

#[derive(Debug, Deserialize)]
struct GraphIndexPayload {
    Timeout: Option<String>,
    RepoId: u64,
    NamespaceId: u64,
    GitalyConnectionInfo: GitalyConnectionInfo,
    Parallelism: Option<u16>,
    Callback: Option<serde_json::Value>,
}

async fn handle_index_graph(state: &AppState, payload: serde_json::Value) -> Result<()> {
    let p: GraphIndexPayload = serde_json::from_value(payload)?;

    let cfg = GitalyConfig {
        address: p.GitalyConnectionInfo.Address,
        storage_name: p.GitalyConnectionInfo.Storage,
        relative_path: p.GitalyConnectionInfo.Path,
        token: p.GitalyConnectionInfo.Token,
    };
    info!(?cfg, "connecting to gitaly");
    let client = GitalyClient::connect(&cfg).await?;

    let repo_dir = repo_target_dir(&state.data_dir, p.RepoId, None);
    info!(?repo_dir, "creating repo directory");
    fs::create_dir_all(&repo_dir).await?;

    client
        .pull_and_extract_repository(&cfg, Path::new(&repo_dir), None)
        .await?;
    info!("successfully pulled and extracted repository");

    Ok(())
}


