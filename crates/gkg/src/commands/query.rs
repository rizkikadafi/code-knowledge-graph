use anyhow::Result;
use database::kuzu::{connection::KuzuConnection, database::KuzuDatabase, config::DatabaseConfig};
use std::sync::Arc;
use workspace_manager::WorkspaceManager;
use tracing::info;

pub struct QueryArgs {
    pub project_path: Option<String>,
    pub query: String,
}

pub fn run(
    workspace_manager: Arc<WorkspaceManager>,
    database: Arc<KuzuDatabase>,
    args: QueryArgs,
) -> Result<()> {
    // Get the database path from the project path
    let all_projects = workspace_manager.list_all_projects();
    let project_path = args
        .project_path
        .unwrap_or_else(|| "No project path provided".to_string());
    let project_info = all_projects
        .iter()
        .find(|p| p.project_path == project_path)
        .ok_or_else(|| anyhow::anyhow!("Project not found"))?;
    let db_path = project_info
        .database_path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("Failed to convert database path to string"))?;

    // Get the database struct, so we can create a connection to it
    let config = DatabaseConfig::default().read_only();
    let database = database
        .get_or_create_database(db_path, Some(config))
        .ok_or_else(|| anyhow::anyhow!("Failed to create database"))?;

    // Create a connection to the database and execute the query
    match KuzuConnection::new(&database) {
        Ok(connection) => {
            info!("Connection created successfully");
            match connection.query(&args.query) {
                Ok(query_result) => {
                    for row in query_result.into_iter() {
                        info!("Row: {:?}", row);
                    }
                }
                Err(e) => anyhow::bail!("Failed to execute query: {:?}", e),
            }
        }
        Err(e) => anyhow::bail!("Failed to create connection to database: {:?}", e),
    }

    Ok(())
}
