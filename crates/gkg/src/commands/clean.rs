use anyhow::Result;
use std::sync::Arc;
use tracing::info;

use workspace_manager::WorkspaceManager;

pub fn run(workspace_manager: Arc<WorkspaceManager>) -> Result<()> {
    workspace_manager.clean()?;
    info!("Clean completed");
    Ok(())
}
