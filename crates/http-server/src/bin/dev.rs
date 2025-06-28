use anyhow::Result;
use http_server::{find_unused_port, run};
use std::env;
use tracing_subscriber;

#[tokio::main]
async fn main() -> Result<()> {
    env::set_var("DEV_MODE", "1");
    
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let port = env::var("DEV_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| find_unused_port().unwrap_or(3000));

    println!("🚀 Development server starting on port {}", port);
    println!("   Frontend will be served from embedded assets");
    println!("   Use 'npm run dev:frontend' for live frontend development");
    
    run(port).await
} 