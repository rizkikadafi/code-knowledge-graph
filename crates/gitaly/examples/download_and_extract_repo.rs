use gitaly::{GitalyClient, GitalyConfig};
use std::path::PathBuf;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Expect env vars to be set for local testing
    let address = std::env::var("GITALY_ADDRESS")?; // e.g., unix:/path/to/praefect.socket
    let storage = std::env::var("GITALY_STORAGE").unwrap_or_else(|_| "default".to_string());
    let relative_path = std::env::var("GITALY_RELATIVE_PATH")?; // e.g., @hashed/..../repo.git

    let cfg = GitalyConfig {
        address,
        storage_name: storage.clone(),
        relative_path: relative_path.clone(),
        token: std::env::var("GITALY_TOKEN").ok(),
    };
    let client = GitalyClient::connect(&cfg).await?;
    let exists = client.repository_exists(&cfg).await?;
    println!(
        "repository_exists={} storage={} path={}",
        exists, storage, relative_path
    );

    if exists {
        // Extract to a temp dir and optionally at a commit
        let tmp = std::env::temp_dir().join("gitaly-repo-archive-test");
        if tmp.exists() {
            std::fs::remove_dir_all(&tmp)?;
        }
        client
            .pull_and_extract_repository(&cfg, &PathBuf::from(&tmp), None)
            .await?;
        println!("extracted_to={}", tmp.display());
    }
    Ok(())
}
