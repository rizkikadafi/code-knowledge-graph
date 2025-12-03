use crate::AppState;
use crate::contract::{EmptyRequest, EndpointConfigTypes};
use crate::define_endpoint;
use crate::endpoints::shared::StatusResponse;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, Serialize, TS, Default, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct ProjectDeleteBodyRequest {
    pub workspace_folder_path: String,
    pub project_path: String,
}

#[derive(Serialize, Deserialize, TS, Default)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct ProjectDeleteSuccessResponse {
    pub workspace_folder_path: String,
    pub project_path: String,
    pub removed: bool,
}

#[derive(Serialize, Deserialize, TS, Default)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct ProjectDeleteResponses {
    #[serde(rename = "200")]
    pub ok: ProjectDeleteSuccessResponse,
    #[serde(rename = "400")]
    pub bad_request: StatusResponse,
    #[serde(rename = "404")]
    pub not_found: StatusResponse,
    #[serde(rename = "500")]
    pub internal_server_error: StatusResponse,
}

pub struct ProjectDeleteEndpointConfig;

impl EndpointConfigTypes for ProjectDeleteEndpointConfig {
    type PathRequest = EmptyRequest;
    type BodyRequest = ProjectDeleteBodyRequest;
    type QueryRequest = EmptyRequest;
    type Response = ProjectDeleteResponses;
}

define_endpoint! {
    ProjectDeleteEndpoint,
    ProjectDeleteEndpointDef,
    Delete,
    "/project/delete",
    ts_path_type = "\"/api/project/delete\"",
    config = ProjectDeleteEndpointConfig,
    export_to = "../../../packages/gkg/src/api.ts"
}

impl ProjectDeleteEndpoint {
    pub fn create_success_response(
        workspace_folder_path: String,
        project_path: String,
        removed: bool,
    ) -> ProjectDeleteSuccessResponse {
        ProjectDeleteSuccessResponse {
            workspace_folder_path,
            project_path,
            removed,
        }
    }

    pub fn create_error_response(status: String) -> StatusResponse {
        StatusResponse { status }
    }
}

/// Handler for the project delete endpoint
/// Removes a project and its associated data from a workspace
pub async fn delete_handler(
    State(state): State<AppState>,
    Json(payload): Json<ProjectDeleteBodyRequest>,
) -> impl IntoResponse {
    // Validate workspace folder path
    if payload.workspace_folder_path.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(ProjectDeleteEndpoint::create_error_response(
                "empty_workspace_path".to_string(),
            )),
        )
            .into_response();
    }

    // Validate project path
    if payload.project_path.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(ProjectDeleteEndpoint::create_error_response(
                "empty_project_path".to_string(),
            )),
        )
            .into_response();
    }

    // Check if workspace exists
    let workspace_info = state
        .workspace_manager
        .get_workspace_folder_info(&payload.workspace_folder_path);

    if workspace_info.is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(ProjectDeleteEndpoint::create_error_response(
                "workspace_not_found".to_string(),
            )),
        )
            .into_response();
    }

    // Check if project exists in the workspace
    let project_info = state
        .workspace_manager
        .get_project_info(&payload.workspace_folder_path, &payload.project_path);

    if project_info.is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(ProjectDeleteEndpoint::create_error_response(
                "project_not_found".to_string(),
            )),
        )
            .into_response();
    }

    let project_info = project_info.unwrap();

    // Drop the database connection for this project
    state
        .database
        .drop_database(project_info.database_path.to_str().unwrap());

    // Attempt to remove the project
    match state
        .workspace_manager
        .remove_project(&payload.workspace_folder_path, &payload.project_path)
    {
        Ok(removed) => {
            // Check if workspace is now empty and should also be removed
            let remaining_projects = state
                .workspace_manager
                .list_projects_in_workspace(&payload.workspace_folder_path);

            if remaining_projects.is_empty() {
                // Workspace is now empty, remove it too
                if let Err(e) = state
                    .workspace_manager
                    .remove_workspace_folder(&payload.workspace_folder_path)
                {
                    tracing::warn!(
                        "Failed to remove empty workspace folder {}: {}",
                        payload.workspace_folder_path,
                        e
                    );
                } else {
                    tracing::info!(
                        "Removed empty workspace folder: {}",
                        payload.workspace_folder_path
                    );
                }
            }

            (
                StatusCode::OK,
                Json(ProjectDeleteEndpoint::create_success_response(
                    payload.workspace_folder_path,
                    payload.project_path,
                    removed,
                )),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("Failed to remove project: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ProjectDeleteEndpoint::create_error_response(format!(
                    "Failed to remove project: {e}"
                ))),
            )
                .into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, routing::delete};
    use axum_test::TestServer;
    use database::kuzu::database::KuzuDatabase;
    use event_bus::EventBus;
    use std::fs;
    use std::sync::Arc;
    use tempfile::TempDir;
    use workspace_manager::WorkspaceManager;

    fn create_test_workspace() -> TempDir {
        let temp_dir = TempDir::new().unwrap();

        // Create repo with proper git structure
        let repo_path = temp_dir.path().join("repo1");
        fs::create_dir_all(repo_path.join(".git/refs/heads")).unwrap();
        fs::create_dir_all(repo_path.join(".git/objects/info")).unwrap();
        fs::create_dir_all(repo_path.join(".git/objects/pack")).unwrap();
        fs::write(repo_path.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(
            repo_path.join(".git/config"),
            "[core]\n\trepositoryformatversion = 0\n\tfilemode = true\n\tbare = false\n\tlogallrefupdates = true\n"
        ).unwrap();
        fs::write(
            repo_path.join(".git/description"),
            "Unnamed repository; edit this file 'description' to name the repository.\n",
        )
        .unwrap();
        fs::write(repo_path.join("test.rb"), "puts 'hello'").unwrap();

        temp_dir
    }

    async fn create_test_app() -> (TestServer, TempDir) {
        let temp_data_dir = TempDir::new().unwrap();
        let workspace_manager = Arc::new(
            WorkspaceManager::new_with_directory(temp_data_dir.path().to_path_buf()).unwrap(),
        );
        let event_bus = Arc::new(EventBus::new());
        let database = Arc::new(KuzuDatabase::new());
        let job_dispatcher = Arc::new(crate::queue::dispatch::JobDispatcher::new(
            workspace_manager.clone(),
            event_bus.clone(),
            database.clone(),
        ));
        let state = crate::AppState {
            workspace_manager,
            event_bus,
            job_dispatcher,
            database,
        };
        let app = Router::new()
            .route("/project/delete", delete(delete_handler))
            .with_state(state);
        (TestServer::new(app).unwrap(), temp_data_dir)
    }

    async fn create_test_app_with_workspace() -> (
        TestServer,
        TempDir,
        String,
        String,
        Arc<WorkspaceManager>,
        Arc<KuzuDatabase>,
    ) {
        let temp_workspace = create_test_workspace();
        let temp_data_dir = TempDir::new().unwrap();

        // Create workspace manager that will be shared between server and test
        let workspace_manager = Arc::new(
            WorkspaceManager::new_with_directory(temp_data_dir.path().to_path_buf()).unwrap(),
        );

        // Register workspace before creating the server
        let workspace_info = workspace_manager
            .register_workspace_folder(temp_workspace.path())
            .unwrap();

        // Get the first project path
        let projects =
            workspace_manager.list_projects_in_workspace(&workspace_info.workspace_folder_path);
        let project_path = projects.first().unwrap().project_path.clone();

        let event_bus = Arc::new(EventBus::new());
        let database = Arc::new(KuzuDatabase::new());
        let job_dispatcher = Arc::new(crate::queue::dispatch::JobDispatcher::new(
            workspace_manager.clone(),
            event_bus.clone(),
            database.clone(),
        ));
        let state = crate::AppState {
            workspace_manager: workspace_manager.clone(),
            event_bus,
            job_dispatcher,
            database: database.clone(),
        };
        let app = Router::new()
            .route("/project/delete", delete(delete_handler))
            .with_state(state);
        let server = TestServer::new(app).unwrap();

        (
            server,
            temp_data_dir,
            workspace_info.workspace_folder_path,
            project_path,
            workspace_manager.clone(),
            database.clone(),
        )
    }

    #[tokio::test]
    async fn test_project_delete_success() {
        let (server, _temp_data_dir, workspace_path, project_path, _workspace_manager, _database) =
            create_test_app_with_workspace().await;

        let request_body = ProjectDeleteBodyRequest {
            workspace_folder_path: workspace_path.clone(),
            project_path: project_path.clone(),
        };

        let response = server.delete("/project/delete").json(&request_body).await;

        response.assert_status_ok();
        let body: ProjectDeleteSuccessResponse = response.json();
        assert_eq!(body.workspace_folder_path, workspace_path);
        assert_eq!(body.project_path, project_path);
        assert!(body.removed);
    }

    #[tokio::test]
    async fn test_project_delete_workspace_not_found() {
        let (server, _temp_dir) = create_test_app().await;

        let request_body = ProjectDeleteBodyRequest {
            workspace_folder_path: "/nonexistent/workspace".to_string(),
            project_path: "/nonexistent/project".to_string(),
        };

        let response = server.delete("/project/delete").json(&request_body).await;

        response.assert_status(StatusCode::NOT_FOUND);
        let body: StatusResponse = response.json();
        assert_eq!(body.status, "workspace_not_found");
    }

    #[tokio::test]
    async fn test_project_delete_project_not_found() {
        let (server, _temp_data_dir, workspace_path, _project_path, _workspace_manager, _database) =
            create_test_app_with_workspace().await;

        let request_body = ProjectDeleteBodyRequest {
            workspace_folder_path: workspace_path,
            project_path: "/nonexistent/project".to_string(),
        };

        let response = server.delete("/project/delete").json(&request_body).await;

        response.assert_status(StatusCode::NOT_FOUND);
        let body: StatusResponse = response.json();
        assert_eq!(body.status, "project_not_found");
    }

    #[tokio::test]
    async fn test_project_delete_empty_workspace_path() {
        let (server, _temp_dir) = create_test_app().await;

        let request_body = ProjectDeleteBodyRequest {
            workspace_folder_path: "".to_string(),
            project_path: "/some/project".to_string(),
        };

        let response = server.delete("/project/delete").json(&request_body).await;

        response.assert_status(StatusCode::BAD_REQUEST);
        let body: StatusResponse = response.json();
        assert_eq!(body.status, "empty_workspace_path");
    }

    #[tokio::test]
    async fn test_project_delete_empty_project_path() {
        let (server, _temp_dir) = create_test_app().await;

        let request_body = ProjectDeleteBodyRequest {
            workspace_folder_path: "/some/workspace".to_string(),
            project_path: "".to_string(),
        };

        let response = server.delete("/project/delete").json(&request_body).await;

        response.assert_status(StatusCode::BAD_REQUEST);
        let body: StatusResponse = response.json();
        assert_eq!(body.status, "empty_project_path");
    }

    #[tokio::test]
    async fn test_project_delete_twice() {
        let (server, _temp_data_dir, workspace_path, project_path, _workspace_manager, _database) =
            create_test_app_with_workspace().await;

        let request_body = ProjectDeleteBodyRequest {
            workspace_folder_path: workspace_path.clone(),
            project_path: project_path.clone(),
        };

        // First deletion should succeed
        let response = server.delete("/project/delete").json(&request_body).await;
        response.assert_status_ok();

        // Second deletion should return workspace_not_found because:
        // - The workspace only had one project
        // - When the last project is deleted, the workspace is also automatically removed
        let response = server.delete("/project/delete").json(&request_body).await;
        response.assert_status(StatusCode::NOT_FOUND);
        let body: StatusResponse = response.json();
        assert_eq!(body.status, "workspace_not_found");
    }

    #[tokio::test]
    async fn test_project_delete_database_deletion() {
        let (server, _temp_data_dir, workspace_path, project_path, workspace_manager, database) =
            create_test_app_with_workspace().await;

        // Get the project's database path and create a database
        let project_info = workspace_manager
            .get_project_info(&workspace_path, &project_path)
            .unwrap();
        let test_db_path = project_info.database_path.to_string_lossy().to_string();
        let _db = database.get_or_create_database(&test_db_path, None);

        // Verify database is in the active connections
        let active_dbs_before = database.get_database_keys();
        assert!(
            active_dbs_before.contains(&test_db_path),
            "Database should be active before deletion"
        );

        let request_body = ProjectDeleteBodyRequest {
            workspace_folder_path: workspace_path.clone(),
            project_path: project_path.clone(),
        };

        // Delete the project
        let response = server.delete("/project/delete").json(&request_body).await;
        response.assert_status_ok();

        // Verify database connection has been dropped
        let active_dbs_after = database.get_database_keys();
        assert!(
            !active_dbs_after.contains(&test_db_path),
            "Database connection should be dropped after project deletion"
        );
    }

    #[tokio::test]
    async fn test_project_delete_removes_empty_workspace() {
        let (server, _temp_data_dir, workspace_path, project_path, workspace_manager, _database) =
            create_test_app_with_workspace().await;

        // Verify workspace exists before deletion
        assert!(
            workspace_manager
                .get_workspace_folder_info(&workspace_path)
                .is_some(),
            "Workspace should exist before project deletion"
        );

        let request_body = ProjectDeleteBodyRequest {
            workspace_folder_path: workspace_path.clone(),
            project_path: project_path.clone(),
        };

        // Delete the only project in the workspace
        let response = server.delete("/project/delete").json(&request_body).await;
        response.assert_status_ok();

        // Verify workspace was also removed since it's now empty
        assert!(
            workspace_manager
                .get_workspace_folder_info(&workspace_path)
                .is_none(),
            "Workspace should be removed when its last project is deleted"
        );
    }
}
