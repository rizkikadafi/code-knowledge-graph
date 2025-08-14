use anyhow::Result;
use std::process;
use std::sync::Arc;
use tracing::{error, info};

use crate::utils::is_server_running;
use workspace_manager::{DataDirectory, WorkspaceManager};

pub fn run(_workspace_manager: Arc<WorkspaceManager>) -> Result<()> {
    if let Some(port) = is_server_running()? {
        error!("Error: gkg server is running on port {port}. Stop it before running clean.");
        process::exit(1);
    }

    let data_directory = DataDirectory::new_system_default()?;

    let workspace_folders_dir = data_directory.workspace_folders_dir;
    if workspace_folders_dir.exists() {
        std::fs::remove_dir_all(&workspace_folders_dir)?;
        info!(
            "Removed workspace folders directory: {}",
            workspace_folders_dir.display()
        );
    } else {
        info!(
            "Workspace folders directory does not exist: {}",
            workspace_folders_dir.display()
        );
    }

    let manifest_path = data_directory.manifest_path;
    if manifest_path.exists() {
        std::fs::remove_file(&manifest_path)?;
        info!("Removed manifest file: {}", manifest_path.display());
    } else {
        info!("Manifest file does not exist: {}", manifest_path.display());
    }

    println!("Clean completed");
    Ok(())
}
