use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
    time::Duration,
};

use anyhow::{anyhow, Result};
use async_nats::jetstream;
use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use axum_embed::ServeEmbed;
use clap::{Parser, ValueEnum};
use database::kuzu::database::KuzuDatabase;
use database::querying::service::DatabaseQueryingService;
use gitlab_siphon::siphon::{spawn as spawn_siphon_listener, SiphonListenerConfig};
use http_server_deployed::{
    config::AppConfig,
    endpoints::{
        graph::{
            graph_initial::graph_initial_handler, graph_neighbors::graph_neighbors_handler,
            graph_search::graph_search_handler, graph_stats::graph_stats_handler,
        },
        namespace_dashboards::namespace_dashboards_handler,
        namespace_graph::{namespace_graph_initial_handler, namespace_graph_schema_handler},
        namespace_graph_neighbors::namespace_graph_neighbors_handler,
        namespace_graph_search::namespace_graph_search_handler,
        workspace_list::{workspace_list_handler, WorkspaceListCache},
    },
    gitlab_siphon,
    namespace_graph::{
        self as ns_graph, NamespaceGraphMcpAdapter, NamespaceGraphMcpService,
        NamespaceIndexerConfig, QueryingService as NamespaceQueryingService, ReloadService,
    },
    nats_kv::CodeIndexKv,
    project_code_index::DataRoot,
    querying::{
        dependencies::get_dependency_analysis, references::get_references, symbols::get_symbols,
    },
    AppState, GitalyConnectionInfo,
};
use logging::{init, LogMode};
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpService,
};
use rust_embed::Embed;
use serde::Deserialize;
use std::error::Error;
use tracing::{error, info};
use uuid::Uuid;

/// http-server-deployed: GitLab Knowledge Graph server
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Operation mode: indexer (builds graphs), webserver (serves queries), or both
    #[arg(short, long, value_enum, default_value_t = Mode::Both)]
    mode: Mode,
}

#[derive(Debug, Clone, ValueEnum)]
enum Mode {
    /// Only run namespace graph indexing from Delta Lake
    Indexer,
    /// Only run the web server for queries
    Webserver,
    /// Run both indexer and webserver (default)
    Both,
}

#[cfg(feature = "no-frontend")]
#[derive(Embed, Clone)]
#[folder = "../../packages/frontend/dist"]
#[allow_missing = true]
struct Assets;

#[cfg(not(feature = "no-frontend"))]
#[derive(Embed, Clone)]
#[folder = "../../packages/frontend/dist"]
#[allow_missing = false]
struct Assets;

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

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    init(LogMode::ServerDeployed, false)?;

    let args = Args::parse();
    info!("Starting http-server-deployed in {:?} mode", args.mode);

    let bind_addr: SocketAddr = std::env::var("DEPLOYED_HTTP_BIND")
        .unwrap_or_else(|_| "0.0.0.0:27495".to_string())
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

    let app_config = AppConfig::from_env();
    let namespace_graph_path = Arc::new(RwLock::new(app_config.kuzu_database_path().clone()));

    let nats_url =
        std::env::var("SIPHON_NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4222".to_string());

    let code_index_kv: Option<Arc<CodeIndexKv>> =
        if matches!(args.mode, Mode::Webserver | Mode::Both) {
            match async_nats::connect(&nats_url).await {
                Ok(client) => {
                    let js = jetstream::new(client);
                    match CodeIndexKv::new(js).await {
                        Ok(kv) => Some(Arc::new(kv)),
                        Err(err) => {
                            error!(?err, "Failed to initialize code index KV");
                            None
                        }
                    }
                }
                Err(err) => {
                    error!(?err, "Failed to connect to NATS for code indexing KV");
                    None
                }
            }
        } else {
            None
        };

    // Start siphon listener if mode includes indexing
    if matches!(args.mode, Mode::Indexer | Mode::Both) {
        start_siphon_listener(&app_config);
        start_namespace_indexer_scheduler(&app_config, Some(namespace_graph_path.clone()));
    } else {
        info!("Indexer mode disabled - skipping siphon and namespace indexer");
    }

    // Start web server if mode includes webserver
    if matches!(args.mode, Mode::Webserver | Mode::Both) {
        // Initialize reload service for webserver mode
        let reload_service = if matches!(args.mode, Mode::Webserver) {
            let reload_svc = Arc::new(ReloadService::new(
                Arc::clone(&database),
                namespace_graph_path.clone(),
            ));

            info!("Starting reload service subscriber");
            if let Err(e) = reload_svc.clone().start_subscriber(&nats_url).await {
                error!(?e, "Failed to start reload subscriber");
            } else {
                info!("Reload service subscriber started");
            }

            Some(reload_svc)
        } else {
            None
        };

        let state = AppState {
            data_root,
            database: Arc::clone(&database),
            reload_service,
            namespace_graph_path: namespace_graph_path.clone(),
            code_index_kv: code_index_kv.clone(),
            workspace_cache: Some(WorkspaceListCache::new()),
        };

        // Build router based on mode
        let app = build_router(state, &args.mode, &database);

        info!(%bind_addr, "listening");
        axum::serve(tokio::net::TcpListener::bind(bind_addr).await?, app).await?;
    } else {
        info!("Webserver mode disabled - running in indexer-only mode");
        // Keep process alive for indexer
        tokio::signal::ctrl_c().await?;
        info!("Received shutdown signal");
    }

    Ok(())
}

fn build_router(state: AppState, mode: &Mode, database: &Arc<KuzuDatabase>) -> Router {
    match mode {
        Mode::Indexer => {
            // Indexer mode: only tasks endpoint
            info!("Building indexer router");
            Router::new()
                .route("/api/v1/tasks", post(handle_tasks))
                .with_state(state)
        }
        Mode::Webserver | Mode::Both => {
            // Webserver mode: all endpoints including MCP
            info!("Building webserver router with MCP support");

            // Create MCP service if enabled
            let mcp_router = if std::env::var("NAMESPACE_GRAPH_MCP_ENABLED")
                .map(|value| value != "0" && value.to_lowercase() != "false")
                .unwrap_or(true)
            {
                info!("Initializing namespace graph MCP service");
                let db_querying_service =
                    Box::new(DatabaseQueryingService::new(Arc::clone(database)));
                let querying_service = NamespaceQueryingService::new(db_querying_service);

                // Initialize GitLabClient if credentials are available
                let gitlab_client =
                    match http_server_deployed::gitlab_client::GitLabClient::from_env() {
                        Ok(client) => {
                            info!("GitLab client initialized successfully");
                            Some(client)
                        }
                        Err(e) => {
                            info!("GitLab client not available: {}. The view_merge_request_diffs tool will not be available.", e);
                            None
                        }
                    };

                // Initialize project-level MCP tools if GitLab client is available
                let project_tools: Option<Arc<dyn mcp::ProjectToolsService>> =
                    if let Some(ref gitlab_client) = gitlab_client {
                        use http_server_deployed::server_project_resolver::ServerProjectResolver;

                        info!("Initializing project-level MCP tools");
                        let db_query_service: Arc<dyn database::querying::QueryingService> =
                            Arc::new(DatabaseQueryingService::new(Arc::clone(database)));

                        let project_resolver = Arc::new(ServerProjectResolver::new(
                            Arc::new(state.clone()),
                            Some(Arc::new(gitlab_client.clone())),
                        ));

                        let configuration =
                            Arc::new(mcp::configuration::McpConfiguration::default());

                        let tools_service = Arc::new(
                            mcp::tools::available_tools_service::AvailableToolsService::new(
                                db_query_service,
                                Arc::clone(database),
                                project_resolver,
                                configuration,
                            ),
                        );

                        info!("Project-level MCP tools initialized successfully");
                        Some(tools_service as Arc<dyn mcp::ProjectToolsService>)
                    } else {
                        info!("GitLab client not available - project-level MCP tools disabled");
                        None
                    };

                let adapter = Arc::new(NamespaceGraphMcpAdapter::new(
                    Arc::new(Mutex::new(querying_service)),
                    state.namespace_graph_path.clone(),
                    gitlab_client,
                    project_tools,
                ));

                let mcp_service = mcp_http_service(adapter);
                Some(mcp_service)
            } else {
                info!("Namespace graph MCP service disabled");
                None
            };

            let serve_assets = ServeEmbed::<Assets>::new();

            let mut router = Router::new()
                .route("/api/v1/tasks", post(handle_tasks))
                .route("/api/v1/dependency", post(get_dependency_analysis))
                .route("/api/v1/symbols", post(get_symbols))
                .route("/api/v1/references", post(get_references))
                .route("/api/workspace/list", get(workspace_list_handler))
                .route("/api/graph/initial/{workspace_folder_path}/{project_path}", get(graph_initial_handler))
                .route("/api/graph/neighbors/{workspace_folder_path}/{project_path}/{node_type}/{node_id}", get(graph_neighbors_handler))
                .route("/api/graph/search/{workspace_folder_path}/{project_path}", get(graph_search_handler))
                .route("/api/graph/stats/{workspace_folder_path}/{project_path}", get(graph_stats_handler))
                .route("/health", get(health_check))
                .route("/health/ready", get(readiness_check))
                .route("/api/info", get(server_info_handler))
                .route("/api/events", get(events_handler))
                .route("/api/namespace_graph/initial", get(namespace_graph_initial_handler))
                .route("/api/namespace_graph/schema", get(namespace_graph_schema_handler))
                .route("/api/namespace_graph/neighbors", get(namespace_graph_neighbors_handler))
                .route("/api/namespace_graph/search", get(namespace_graph_search_handler))
                .route("/api/namespace_graph/dashboards", get(namespace_dashboards_handler))
                .with_state(state.clone());

            // Add MCP endpoint if enabled
            if let Some(mcp) = mcp_router {
                router = router.nest_service("/mcp", mcp);
            }

            // Serve frontend assets as fallback
            router = router.fallback_service(serve_assets);

            router
        }
    }
}

fn mcp_http_service(
    adapter: Arc<NamespaceGraphMcpAdapter>,
) -> StreamableHttpService<NamespaceGraphMcpService> {
    StreamableHttpService::new(
        move || Ok(NamespaceGraphMcpService::new(Arc::clone(&adapter))),
        Arc::new(LocalSessionManager::default()),
        Default::default(),
    )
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

fn start_namespace_indexer_scheduler(
    app_config: &AppConfig,
    namespace_graph_path: Option<Arc<RwLock<PathBuf>>>,
) {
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
    // Get NATS URL for publishing reload events
    let nats_url = std::env::var("SIPHON_NATS_URL").ok();

    let config = NamespaceIndexerConfig {
        delta_lake_root: app_config.delta_lake_root().clone(),
        kuzu_database_path: Some(app_config.kuzu_database_path().clone()),
        parquet_output_dir,
        interval: Duration::from_secs(interval_secs),
        reconnect_delay: Duration::from_secs(5),
        nats_url,
        worker_id: Uuid::new_v4().to_string(),
        namespace_graph_path,
    };

    ns_graph::spawn_namespace_indexer_scheduler(config);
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

async fn handle_index_graph(_state: &AppState, payload: serde_json::Value) -> Result<()> {
    let p: GraphIndexPayload = serde_json::from_value(payload)?;

    info!(
        repo_id = p.RepoId,
        namespace_id = p.NamespaceId,
        "Received legacy index_graph task; returning unsupported"
    );

    Err(anyhow!(
        "legacy index_graph task is no longer supported; use push-driven branch indexing"
    ))
}

/// Health check endpoint - always returns OK if server is running
async fn health_check() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "ok",
            "service": "http-server-deployed"
        })),
    )
}

/// Readiness check endpoint - returns OK only if not reloading
async fn readiness_check(State(state): State<AppState>) -> impl IntoResponse {
    // Check if reload service exists and is reloading
    if let Some(reload_service) = &state.reload_service {
        if reload_service.is_reloading() {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({
                    "status": "unavailable",
                    "reason": "database_reloading",
                    "ready": false
                })),
            );
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "ready",
            "ready": true
        })),
    )
}

/// Server info endpoint - returns port and version information
async fn server_info_handler() -> impl IntoResponse {
    let bind_addr: SocketAddr = std::env::var("DEPLOYED_HTTP_BIND")
        .unwrap_or_else(|_| "0.0.0.0:27495".to_string())
        .parse()
        .unwrap_or_else(|_| "0.0.0.0:27495".parse().unwrap());

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "port": bind_addr.port(),
            "version": env!("CARGO_PKG_VERSION")
        })),
    )
}

/// Events endpoint - placeholder for future SSE implementation
async fn events_handler() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "ok",
            "message": "Events endpoint available"
        })),
    )
}
