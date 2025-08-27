use anyhow::Result;
use database::kuzu::database::KuzuDatabase;
use workspace_manager::WorkspaceManager;
use std::sync::Arc;

pub fn run(
    workspace_manager: Arc<WorkspaceManager>,
    database: Arc<KuzuDatabase>,
    query: String,
) -> Result<()> {
    // println!("Query result: {:?}", query_result);
    Ok(())
}