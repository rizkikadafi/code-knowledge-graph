use tokio::net::UnixListener;
use std::error::Error;
use tokio::signal;
use axum::{Json, routing::get, Router};
use serde::Serialize;
use tracing::info;
use clap::Parser;


#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// Socket file path to use
    #[arg(short, long, default_value = "/tmp/gkg-indexer-http.sock")]
    socket: String,
}

#[derive(Serialize)]
struct HealthResponse {
    status: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    init_tracing();

    let args = Args::parse();
    let listener = UnixListener::bind(&args.socket)?;
    let app = Router::new().route("/health", get(handle_health));

    info!("HTTP server listening on {}", args.socket);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(args.socket))
        .await
        .unwrap();

    info!("HTTP server shut down gracefully");
    Ok(())
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
}

async fn shutdown_signal(path: String) {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => { shutdown(path).await },
        _ = terminate => { shutdown(path).await },
    }
}

async fn shutdown(path: String) {
    tokio::fs::remove_file(path).await.unwrap();
}

async fn handle_health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "OK".to_string(),
    })
}
