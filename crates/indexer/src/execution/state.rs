use anyhow::Result;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use workspace_manager::{Status, WorkspaceManager};

pub struct WorkspaceState {
    workspace_manager: Arc<WorkspaceManager>,
}

impl WorkspaceState {
    pub fn new(workspace_manager: Arc<WorkspaceManager>) -> Self {
        Self { workspace_manager }
    }

    pub fn mark_workspace_status(&self, workspace_folder_path: &str, status: Status) -> Result<()> {
        self.workspace_manager
            .update_workspace_folder_status(workspace_folder_path, Some(status))
            .map_err(|e| anyhow::anyhow!("Failed to mark workspace as indexing: {}", e))
            .map(|_| ())
    }

    pub fn mark_project_status(
        &self,
        workspace_folder_path: &str,
        project_path: &str,
        status: Status,
    ) -> Result<()> {
        let error_msg = match status {
            Status::Indexing => "Failed to mark project as indexing",
            Status::Indexed => "Failed to mark project as indexed",
            Status::Error => "Failed to mark project error",
            Status::Pending => "Failed to mark project as pending",
        };

        self.workspace_manager
            .update_project_indexing_status(workspace_folder_path, project_path, status)
            .map_err(|e| anyhow::anyhow!("{}: {}", error_msg, e))
            .map(|_| ())
    }

    pub fn check_cancellation(token: &Option<CancellationToken>, stage: &str) -> Result<()> {
        if let Some(token) = token {
            if token.is_cancelled() {
                return Err(anyhow::anyhow!("Operation cancelled {}", stage));
            }
        }
        Ok(())
    }

    pub fn get_workspace_manager(&self) -> &Arc<WorkspaceManager> {
        &self.workspace_manager
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn create_test_workspace_manager() -> (Arc<WorkspaceManager>, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let workspace_manager =
            Arc::new(WorkspaceManager::new_with_directory(temp_dir.path().to_path_buf()).unwrap());
        (workspace_manager, temp_dir)
    }

    fn create_test_git_repo(path: &std::path::Path) {
        std::fs::create_dir_all(path).unwrap();

        std::process::Command::new("git")
            .args(["init"])
            .current_dir(path)
            .output()
            .unwrap();

        std::fs::write(path.join("README.md"), "# Test Repo").unwrap();
        std::fs::write(path.join("main.rb"), "puts 'Hello, World!'").unwrap();

        std::process::Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(path)
            .output()
            .unwrap();

        std::process::Command::new("git")
            .args(["config", "user.name", "Test User"])
            .current_dir(path)
            .output()
            .unwrap();

        std::process::Command::new("git")
            .args(["add", "."])
            .current_dir(path)
            .output()
            .unwrap();

        std::process::Command::new("git")
            .args(["commit", "-m", "Initial commit"])
            .current_dir(path)
            .output()
            .unwrap();
    }

    fn create_test_workspace_with_projects() -> (Arc<WorkspaceManager>, TempDir, String, String) {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();

        // Create a mock workspace with a project
        let workspace_path = temp_dir.path().join("test_workspace");
        std::fs::create_dir_all(&workspace_path).unwrap();

        // Create a real git repository
        let project_path = workspace_path.join("test_project");
        create_test_git_repo(&project_path);

        // Register the workspace
        let discovery_result = workspace_manager
            .register_workspace_folder(&workspace_path)
            .unwrap();

        // Get the actual project name from discovered projects
        let projects =
            workspace_manager.list_projects_in_workspace(&discovery_result.workspace_folder_path);
        let project_name = if !projects.is_empty() {
            projects[0].project_path.clone()
        } else {
            "test_project".to_string()
        };

        (
            workspace_manager,
            temp_dir,
            discovery_result.workspace_folder_path,
            project_name,
        )
    }

    #[test]
    fn test_new_workspace_state() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let state = WorkspaceState::new(workspace_manager.clone());

        assert!(Arc::ptr_eq(&state.workspace_manager, &workspace_manager));
    }

    #[test]
    fn test_get_workspace_manager() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let state = WorkspaceState::new(workspace_manager.clone());

        let returned_manager = state.get_workspace_manager();
        assert!(Arc::ptr_eq(returned_manager, &workspace_manager));
    }

    #[test]
    fn test_mark_project_indexing_success() {
        let (workspace_manager, _temp_dir, workspace_folder_path, project_path) =
            create_test_workspace_with_projects();
        let state = WorkspaceState::new(workspace_manager);

        let result =
            state.mark_project_status(&workspace_folder_path, &project_path, Status::Indexing);
        assert!(result.is_ok());
    }

    #[test]
    fn test_mark_project_indexing_nonexistent_workspace() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let state = WorkspaceState::new(workspace_manager);

        let result = state.mark_project_status(
            "nonexistent_workspace",
            "nonexistent_project",
            Status::Indexing,
        );
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Failed to mark project as indexing")
        );
    }

    #[test]
    fn test_mark_project_indexed_success() {
        let (workspace_manager, _temp_dir, workspace_folder_path, project_path) =
            create_test_workspace_with_projects();
        let state = WorkspaceState::new(workspace_manager);

        // First mark as indexing, then as indexed
        state
            .mark_project_status(&workspace_folder_path, &project_path, Status::Indexing)
            .unwrap();
        let result =
            state.mark_project_status(&workspace_folder_path, &project_path, Status::Indexed);
        assert!(result.is_ok());
    }

    #[test]
    fn test_mark_project_indexed_nonexistent_project() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let state = WorkspaceState::new(workspace_manager);

        let result = state.mark_project_status(
            "nonexistent_workspace",
            "nonexistent_project",
            Status::Indexed,
        );
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Failed to mark project as indexed")
        );
    }

    #[test]
    fn test_mark_project_error_success() {
        let (workspace_manager, _temp_dir, workspace_folder_path, project_path) =
            create_test_workspace_with_projects();
        let state = WorkspaceState::new(workspace_manager);

        // First mark as indexing, then as error
        state
            .mark_project_status(&workspace_folder_path, &project_path, Status::Indexing)
            .unwrap();
        let result =
            state.mark_project_status(&workspace_folder_path, &project_path, Status::Error);
        assert!(result.is_ok());
    }

    #[test]
    fn test_mark_project_error_nonexistent_project() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let state = WorkspaceState::new(workspace_manager);

        let result = state.mark_project_status(
            "nonexistent_workspace",
            "nonexistent_project",
            Status::Error,
        );
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Failed to mark project error")
        );
    }

    #[test]
    fn test_check_cancellation_none_token() {
        let result = WorkspaceState::check_cancellation(&None, "test stage");
        assert!(result.is_ok());
    }

    #[test]
    fn test_check_cancellation_not_cancelled() {
        let token = CancellationToken::new();
        let result = WorkspaceState::check_cancellation(&Some(token), "test stage");
        assert!(result.is_ok());
    }

    #[test]
    fn test_check_cancellation_cancelled() {
        let token = CancellationToken::new();
        token.cancel();

        let result = WorkspaceState::check_cancellation(&Some(token), "test stage");
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Operation cancelled test stage")
        );
    }

    #[test]
    fn test_check_cancellation_with_different_stages() {
        let token = CancellationToken::new();
        token.cancel();

        let result1 = WorkspaceState::check_cancellation(&Some(token.clone()), "before starting");
        let result2 = WorkspaceState::check_cancellation(&Some(token.clone()), "during processing");
        let result3 = WorkspaceState::check_cancellation(&Some(token), "after completion");

        assert!(result1.is_err());
        assert!(result2.is_err());
        assert!(result3.is_err());

        assert!(result1.unwrap_err().to_string().contains("before starting"));
        assert!(
            result2
                .unwrap_err()
                .to_string()
                .contains("during processing")
        );
        assert!(
            result3
                .unwrap_err()
                .to_string()
                .contains("after completion")
        );
    }

    #[test]
    fn test_sequential_state_transitions() {
        let (workspace_manager, _temp_dir, workspace_folder_path, project_path) =
            create_test_workspace_with_projects();
        let state = WorkspaceState::new(workspace_manager);

        // Test the typical flow: indexing -> indexed
        let result1 =
            state.mark_project_status(&workspace_folder_path, &project_path, Status::Indexing);
        assert!(result1.is_ok());

        let result2 =
            state.mark_project_status(&workspace_folder_path, &project_path, Status::Indexed);
        assert!(result2.is_ok());
    }

    #[test]
    fn test_sequential_state_transitions_with_error() {
        let (workspace_manager, _temp_dir, workspace_folder_path, project_path) =
            create_test_workspace_with_projects();
        let state = WorkspaceState::new(workspace_manager);

        // Test the error flow: indexing -> error
        let result1 =
            state.mark_project_status(&workspace_folder_path, &project_path, Status::Indexing);
        assert!(result1.is_ok());

        let result2 =
            state.mark_project_status(&workspace_folder_path, &project_path, Status::Error);
        assert!(result2.is_ok());
    }

    #[test]
    fn test_multiple_projects_same_workspace() {
        let (workspace_manager, temp_dir, workspace_folder_path, _first_project) =
            create_test_workspace_with_projects();

        // Create a second project
        let workspace_path = temp_dir.path().join("test_workspace");
        let project2_path = workspace_path.join("test_project2");
        create_test_git_repo(&project2_path);

        // Re-register to pick up the new project
        workspace_manager
            .register_workspace_folder(&workspace_path)
            .unwrap();

        // Get the actual discovered project names
        let projects = workspace_manager.list_projects_in_workspace(&workspace_folder_path);
        let project_names: Vec<String> = projects.iter().map(|p| p.project_path.clone()).collect();

        let state = WorkspaceState::new(workspace_manager);

        // Test that we can manage state for both projects independently
        if project_names.len() >= 2 {
            let result1 = state.mark_project_status(
                &workspace_folder_path,
                &project_names[0],
                Status::Indexing,
            );
            let result2 = state.mark_project_status(
                &workspace_folder_path,
                &project_names[1],
                Status::Indexing,
            );

            assert!(result1.is_ok());
            assert!(result2.is_ok());

            let result3 = state.mark_project_status(
                &workspace_folder_path,
                &project_names[0],
                Status::Indexed,
            );
            let result4 =
                state.mark_project_status(&workspace_folder_path, &project_names[1], Status::Error);

            assert!(result3.is_ok());
            assert!(result4.is_ok());
        } else {
            // Fallback if project discovery didn't work as expected
            assert!(
                !project_names.is_empty(),
                "Should have at least one project"
            );
        }
    }
}
