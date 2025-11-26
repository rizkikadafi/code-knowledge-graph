use anyhow::Result;
use database::kuzu::database::KuzuDatabase;
use std::process;
use std::sync::Arc;
use tracing::{error, info};

use crate::utils::is_server_running;
use workspace_manager::WorkspaceManager;

pub struct RemoveArgs {
    pub workspace: Option<String>,
    pub project: Option<String>,
    pub workspace_folder: Option<String>,
}

pub fn run(
    workspace_manager: Arc<WorkspaceManager>,
    database: Arc<KuzuDatabase>,
    args: RemoveArgs,
) -> Result<()> {
    if let Some(port) = is_server_running()? {
        error!(
            "Error: gkg server is running on port {port}. Stop it before removing workspaces or projects."
        );
        process::exit(1);
    }

    match (&args.workspace, &args.project, &args.workspace_folder) {
        // Remove entire workspace
        (Some(workspace_path), None, None) => {
            remove_workspace(&workspace_manager, &database, workspace_path)
        }
        // Remove specific project
        (None, Some(project_path), Some(workspace_folder_path)) => remove_project(
            &workspace_manager,
            &database,
            workspace_folder_path,
            project_path,
        ),
        // Invalid combinations of arguments
        (None, None, _) => {
            error!(
                "Error: You must specify either --workspace to remove an entire workspace, or --project with --workspace-folder to remove a specific project."
            );
            process::exit(1);
        }
        (Some(_), _, Some(_)) => {
            error!(
                "Error: Cannot specify both --workspace and --workspace-folder. Use --workspace alone to remove an entire workspace."
            );
            process::exit(1);
        }
        (None, Some(_), None) => {
            // This case is handled by clap's `requires` attribute, but just in case
            error!("Error: --project requires --workspace-folder to be specified.");
            process::exit(1);
        }
        (Some(_), Some(_), _) => {
            // This case is handled by clap's `conflicts_with` attribute, but just in case
            error!(
                "Error: Cannot specify both --workspace and --project. Use --workspace alone to remove an entire workspace."
            );
            process::exit(1);
        }
    }
}

fn remove_workspace(
    workspace_manager: &WorkspaceManager,
    database: &KuzuDatabase,
    workspace_path: &str,
) -> Result<()> {
    let workspace_info = workspace_manager.get_workspace_folder_info(workspace_path);
    if workspace_info.is_none() {
        error!("Error: Workspace not found: {}", workspace_path);
        process::exit(1);
    }

    let projects = workspace_manager.list_projects_in_workspace(workspace_path);
    for project in &projects {
        if let Some(db_path) = project.database_path.to_str() {
            database.drop_database(db_path);
        }
    }

    match workspace_manager.remove_workspace_folder(workspace_path) {
        Ok(true) => {
            info!(
                "Successfully removed workspace: {} ({} project(s))",
                workspace_path,
                projects.len()
            );
            Ok(())
        }
        Ok(false) => {
            error!("Error: Workspace was not removed (may have already been deleted)");
            process::exit(1);
        }
        Err(e) => {
            error!("Error: Failed to remove workspace: {}", e);
            process::exit(1);
        }
    }
}

fn remove_project(
    workspace_manager: &WorkspaceManager,
    database: &KuzuDatabase,
    workspace_folder_path: &str,
    project_path: &str,
) -> Result<()> {
    let workspace_info = workspace_manager.get_workspace_folder_info(workspace_folder_path);
    if workspace_info.is_none() {
        error!("Error: Workspace not found: {}", workspace_folder_path);
        process::exit(1);
    }

    let project_info = workspace_manager.get_project_info(workspace_folder_path, project_path);
    if project_info.is_none() {
        error!(
            "Error: Project not found: {} in workspace {}",
            project_path, workspace_folder_path
        );
        process::exit(1);
    }

    let project_info = project_info.unwrap();

    if let Some(db_path) = project_info.database_path.to_str() {
        database.drop_database(db_path);
    }

    match workspace_manager.remove_project(workspace_folder_path, project_path) {
        Ok(true) => {
            info!("Successfully removed project: {}", project_path);

            let remaining_projects =
                workspace_manager.list_projects_in_workspace(workspace_folder_path);

            if remaining_projects.is_empty() {
                // If a workspace is empty, remove it too
                match workspace_manager.remove_workspace_folder(workspace_folder_path) {
                    Ok(true) => {
                        info!(
                            "Also removed empty workspace folder: {}",
                            workspace_folder_path
                        );
                    }
                    Ok(false) => {
                        // Already removed or doesn't exist, that's fine
                    }
                    Err(e) => {
                        error!("Warning: Failed to remove empty workspace folder: {}", e);
                    }
                }
            }

            Ok(())
        }
        Ok(false) => {
            error!("Error: Project was not removed (may have already been deleted)");
            process::exit(1);
        }
        Err(e) => {
            error!("Error: Failed to remove project: {}", e);
            process::exit(1);
        }
    }
}
