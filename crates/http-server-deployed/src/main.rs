use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use anyhow::Result;
use axum::{extract::State, http::StatusCode, response::IntoResponse, routing::post, Json, Router};
use logging::{init, LogMode};
use serde::Deserialize;
use std::error::Error;
use tracing::{error, info};

use gitaly::GitalyConfig;
mod index;
use database::kuzu::database::KuzuDatabase;
use index::{fetch_and_index_full, DataRoot};
mod querying;
use querying::dependencies::get_dependency_analysis;
use querying::references::get_references;
use querying::symbols::get_symbols;
mod types;
use types::GitalyConnectionInfo;
mod gitlab_siphon;
mod siphon_proto;
use gitlab_siphon::siphon::{spawn as spawn_siphon_listener, SiphonListenerConfig};
mod config;
mod gitlab_client;
mod gitlab_lake;
mod namespace_graph;

use config::AppConfig;

#[derive(Clone)]
struct AppState {
    data_root: DataRoot,
    database: Arc<KuzuDatabase>,
}

#[allow(non_snake_case, dead_code)]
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

#[allow(non_snake_case, dead_code)]
#[derive(Debug, Deserialize)]
struct FetchRepoPayload {
    RepoID: u64,
    CommitSHA: Option<String>,
    GitalyConnectionInfo: GitalyConnectionInfo,
}

// moved to types::GitalyConnectionInfo

const DATABASE_PATH: &str = "database.kz";

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    init(LogMode::ServerDeployed, false)?;

    let bind_addr: SocketAddr = std::env::var("DEPLOYED_HTTP_BIND")
        .unwrap_or_else(|_| "0.0.0.0:8088".to_string())
        .parse()
        .expect("invalid DEPLOYED_HTTP_BIND");

    let data_root = if let Ok(dir) = std::env::var("DEPLOYED_DATA_DIR") {
        let root = DataRoot {
            root: PathBuf::from(dir),
        };
        root.ensure_exists().await?;
        root
    } else {
        let root = DataRoot::system_default();
        root.ensure_exists().await?;
        root
    };

    let database = Arc::new(KuzuDatabase::new());
    let state = AppState {
        data_root,
        database,
    };

    let app_config = AppConfig::from_env();
    start_siphon_listener(&app_config);
    start_namespace_indexer_scheduler(&app_config);

    let app = Router::new()
        .route("/api/v1/tasks", post(handle_tasks))
        .route("/api/v1/dependency", post(get_dependency_analysis))
        .route("/api/v1/symbols", post(get_symbols))
        .route("/api/v1/references", post(get_references))
        .with_state(state);

    info!(%bind_addr, "listening");
    axum::serve(tokio::net::TcpListener::bind(bind_addr).await?, app).await?;
    Ok(())
}

fn start_siphon_listener(app_config: &AppConfig) {
    let enabled = std::env::var("SIPHON_LISTENER_ENABLED")
        .map(|value| value != "0" && value.to_lowercase() != "false")
        .unwrap_or(true);

    if !enabled {
        info!("Siphon listener disabled");
        return;
    }

    let nats_url =
        std::env::var("SIPHON_NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4222".to_string());
    let stream_name =
        std::env::var("SIPHON_STREAM_NAME").unwrap_or_else(|_| "gkg_siphon_stream".to_string());
    let ci_stream_name = std::env::var("SIPHON_CI_STREAM_NAME")
        .unwrap_or_else(|_| "gkg_siphon_stream_ci".to_string());
    let subjects_env = std::env::var("SIPHON_SUBJECTS")
        .unwrap_or_else(|_| "projects,namespaces,project_repositories,routes,shards,events,push_event_payloads,users,issues,merge_requests,merge_requests_closing_issues,merge_request_reviewers,issue_links,notes,members,p_ci_pipelines,p_ci_stages,p_ci_builds,p_ci_runner_machine_builds,p_ci_pipeline_variables,ci_runners,ci_runner_machines,ci_runner_projects,ci_runner_namespaces,ci_pipeline_metadata".to_string());
    let subjects = subjects_env
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect::<Vec<_>>();

    let verbose_logging = std::env::var("SIPHON_VERBOSE_LOGGING")
        .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
        .unwrap_or(false);

    let config = SiphonListenerConfig {
        nats_url,
        stream_name,
        ci_stream_name,
        subjects,
        reconnect_delay: Duration::from_secs(5),
        delta_lake_root: app_config.delta_lake_root().clone(),
        verbose_logging,
    };

    spawn_siphon_listener(config);
}

fn start_namespace_indexer_scheduler(app_config: &AppConfig) {
    let enabled = std::env::var("NAMESPACE_INDEXER_ENABLED")
        .map(|value| value != "0" && value.to_lowercase() != "false")
        .unwrap_or(true);

    if !enabled {
        info!("Namespace indexer scheduler disabled");
        return;
    }

    let interval_secs = std::env::var("NAMESPACE_INDEXER_INTERVAL_SECS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(60);

    let parquet_output_dir = std::env::var("GKG_PARQUET_OUTPUT_DIR")
        .ok()
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".gkg").join("parquet")));

    if let Some(ref dir) = parquet_output_dir {
        info!(parquet_output_dir = %dir.display(), "Namespace indexer using parquet output directory");
    }

    let config = namespace_graph::NamespaceIndexerConfig {
        delta_lake_root: app_config.delta_lake_root().clone(),
        kuzu_database_path: Some(app_config.kuzu_database_path().clone()),
        parquet_output_dir,
        interval: Duration::from_secs(interval_secs),
        reconnect_delay: Duration::from_secs(5),
    };

    namespace_graph::spawn_namespace_indexer_scheduler(config);
}

async fn handle_tasks(
    State(state): State<AppState>,
    Json(envelope): Json<TaskEnvelope>,
) -> impl IntoResponse {
    for task in envelope.tasks.into_iter() {
        if task.name.as_str() == "index_graph" {
            if let Err(err) = handle_index_graph(&state, task.payload).await {
                error!(?err, "index_graph failed");
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"error": err.to_string()})),
                );
            }
        }
    }
    (StatusCode::OK, Json(serde_json::json!({"ok": true})))
}

#[allow(non_snake_case, dead_code)]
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
        address: p.GitalyConnectionInfo.address,
        storage_name: p.GitalyConnectionInfo.storage,
        relative_path: p.GitalyConnectionInfo.path,
        token: p.GitalyConnectionInfo.token,
    };
    info!(?cfg, "connecting to gitaly");
    fetch_and_index_full(&cfg, p.RepoId, None, &state.data_root).await?;
    info!("indexing completed and temporary checkout cleaned");

    Ok(())
}
