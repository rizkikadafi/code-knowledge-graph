use http_server_deployed::{authentication, endpoints};

use axum::{middleware, Router};
use clap::Parser;
use std::error::Error;
use std::path::PathBuf;
use tokio::net::{TcpListener, UnixListener};
use tokio::signal;
use tracing::{error, info};

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    // Socket file path to use
    #[arg(short, long, default_value = "/tmp/gkg-indexer-http.sock")]
    socket: String,
    // Bind address to use
    #[arg(short, long, default_value = "", conflicts_with = "socket")]
    bind: String,
    // Server mode - server can run either in indexer or webserver mode
    #[arg(short, long, default_value = "indexer")]
    mode: String,
    // Path to JWT secret file for authentication (required)
    #[arg(long)]
    secret_path: String,
    // Data directory for persistent storage (required)
    #[arg(long)]
    data_dir: PathBuf,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    init_tracing();

    let args = Args::parse();

    // Validate and create data directory
    if let Err(e) = validate_and_create_data_directory(&args.data_dir) {
        error!("Failed to validate or create data directory: {}", e);
        return Err(e);
    }

    info!("Using data directory: {}", args.data_dir.display());

    // Initialize JWT authentication
    let auth = match authentication::Auth::new(&args.secret_path) {
        Ok(auth) => auth,
        Err(e) => {
            error!("Failed to initialize authentication: {}", e);
            return Err(e);
        }
    };

    // Create routes and apply JWT middleware to all endpoints
    let app = endpoints::get_routes(args.mode.clone()).layer(middleware::from_fn_with_state(
        auth,
        authentication::jwt_middleware_for_all,
    ));

    if args.bind.is_empty() {
        serve_unix_socket(args.socket, app).await;
    } else {
        serve_tcp_socket(args.bind, app).await;
    }

    info!("HTTP server shut down gracefully");
    Ok(())
}

fn validate_and_create_data_directory(path: &PathBuf) -> Result<(), Box<dyn Error>> {
    // Check if path exists
    if path.exists() {
        // Verify it's a directory
        if !path.is_dir() {
            return Err(format!("Path exists but is not a directory: {}", path.display()).into());
        }

        // Check write permissions by attempting to create a test file
        let test_file = path.join(".gkg_write_test");
        match std::fs::write(&test_file, "") {
            Ok(_) => {
                let _ = std::fs::remove_file(&test_file);
                Ok(())
            }
            Err(e) => Err(format!(
                "Data directory exists but is not writable: {} (error: {})",
                path.display(),
                e
            )
            .into()),
        }
    } else {
        // Try to create the directory
        match std::fs::create_dir_all(path) {
            Ok(_) => {
                info!("Created data directory: {}", path.display());
                Ok(())
            }
            Err(e) => Err(format!(
                "Failed to create data directory: {} (error: {})",
                path.display(),
                e
            )
            .into()),
        }
    }
}

async fn serve_unix_socket(socket: String, app: Router) {
    let listener = UnixListener::bind(socket.clone()).unwrap();
    info!("HTTP server listening on {}", socket);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(socket))
        .await
        .unwrap();
}

async fn serve_tcp_socket(bind: String, app: Router) {
    let listener = TcpListener::bind(bind.clone()).await.unwrap();
    info!("HTTP server listening on {}", bind);
    axum::serve(listener, app).await.unwrap();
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
