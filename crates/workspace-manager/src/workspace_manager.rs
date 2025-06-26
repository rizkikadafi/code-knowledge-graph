use crate::data_directory::DataDirectory;
use crate::errors::{Result, WorkspaceManagerError};
use crate::manifest::{ProjectMetadata, Status, WorkspaceFolderMetadata, generate_path_hash};
use crate::state_service::LocalStateService;
use gitalisk_core::repository::gitalisk_repository::CoreGitaliskRepository;
use gitalisk_core::workspace_folder::gitalisk_workspace::CoreGitaliskWorkspaceFolder;
use log::{debug, info};
use std::path::{Path, PathBuf};

/// Current framework version for tracking compatibility
const FRAMEWORK_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Main workspace management service that orchestrates all workspace and project operations
#[derive(Debug, Clone)]
pub struct WorkspaceManager {
    data_directory: DataDirectory,
    state_service: LocalStateService,
}

/// Information about a registered workspace folder
#[derive(Debug, Clone)]
pub struct WorkspaceInfo {
    pub workspace_path: String,
    pub data_directory_name: String,
    pub status: Status,
    pub framework_version: Option<String>,
    pub last_indexed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub project_count: usize,
}

/// Information about a registered project
#[derive(Debug, Clone)]
pub struct ProjectInfo {
    pub project_path: String,
    pub workspace_path: String,
    pub project_hash: String,
    pub status: Status,
    pub git_remote: Option<String>,
    pub framework_version: Option<String>,
    pub last_indexed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub error_message: Option<String>,
    pub database_path: PathBuf,
    pub parquet_directory: PathBuf,
}

/// Result from workspace discovery operation
#[derive(Debug)]
pub struct DiscoveryResult {
    pub workspace_path: String,
    pub projects_found: Vec<ProjectDiscovery>,
    pub total_files: u32,
    pub total_repositories: u32,
}

/// Information about a discovered project during workspace scanning
#[derive(Debug)]
pub struct ProjectDiscovery {
    pub project_path: String,
    pub git_remote: Option<String>,
    pub repository: CoreGitaliskRepository,
}

impl WorkspaceManager {
    /// Create a new WorkspaceManager with the provided dependencies
    ///
    /// This is the primary constructor that accepts pre-configured dependencies,
    /// making it ideal for testing and advanced use cases.
    pub fn new(data_directory: DataDirectory, state_service: LocalStateService) -> Self {
        Self {
            data_directory,
            state_service,
        }
    }

    /// Create a new WorkspaceManager with system default data directory
    ///
    /// This is a convenience factory method that automatically configures
    /// the dependencies using system defaults.
    pub fn new_system_default() -> Result<Self> {
        let data_directory = DataDirectory::new_system_default()?;
        let state_service = LocalStateService::new(data_directory.manifest_path())?;

        Ok(Self::new(data_directory, state_service))
    }

    /// Create a new WorkspaceManager with custom data directory
    ///
    /// This is a convenience factory method that automatically configures
    /// the dependencies using the provided data directory path.
    pub fn new_with_directory(data_directory_path: PathBuf) -> Result<Self> {
        let data_directory = DataDirectory::new(data_directory_path)?;
        let state_service = LocalStateService::new(data_directory.manifest_path())?;

        Ok(Self::new(data_directory, state_service))
    }

    /// Discover and register a workspace folder with its projects
    pub fn discover_and_register_workspace(
        &self,
        workspace_path: &Path,
    ) -> Result<DiscoveryResult> {
        let canonical_workspace_path = workspace_path
            .canonicalize()
            .map_err(WorkspaceManagerError::Io)?;
        let workspace_path_str = canonical_workspace_path.to_string_lossy().to_string();

        info!("Discovering workspace: {}", workspace_path_str);

        // Use gitalisk to discover repositories in the workspace
        let gitalisk_workspace = CoreGitaliskWorkspaceFolder::new(workspace_path_str.clone());
        let stats = gitalisk_workspace.index_repositories().map_err(|e| {
            WorkspaceManagerError::Io(std::io::Error::other(e))
        })?;

        info!(
            "Found {} repositories with {} files in workspace",
            stats.repo_count, stats.file_count
        );

        let repositories = gitalisk_workspace.get_repositories();
        let mut projects_found = Vec::with_capacity(repositories.len());

        // Create workspace folder metadata
        let workspace_hash = generate_path_hash(&workspace_path_str);
        let mut workspace_metadata = WorkspaceFolderMetadata::new(workspace_hash.clone());

        // Process each discovered repository as a project
        for repository in repositories {
            let project_path = repository.path.clone();
            let project_hash = generate_path_hash(&project_path);

            // Detect Git remote
            let git_remote = self.detect_git_remote(&repository);

            if let Some(ref remote) = git_remote {
                debug!("Detected Git remote for {}: {}", project_path, remote);
            }

            // Create project metadata
            let project_metadata =
                ProjectMetadata::new(project_hash.clone()).with_git_remote(git_remote.clone());

            // Add to workspace metadata
            workspace_metadata.add_project(project_path.clone(), project_metadata);

            // Add to discovery result
            projects_found.push(ProjectDiscovery {
                project_path,
                git_remote,
                repository,
            });
        }

        // Register workspace in state service
        self.state_service
            .add_workspace_folder(workspace_path_str.clone(), workspace_metadata)?;

        // Ensure workspace folder directory structure exists
        self.data_directory
            .ensure_workspace_folder_directory(&workspace_hash)?;

        Ok(DiscoveryResult {
            workspace_path: workspace_path_str,
            projects_found,
            total_files: stats.file_count,
            total_repositories: stats.repo_count,
        })
    }

    /// Register a single project in an existing workspace
    pub fn register_project(
        &self,
        workspace_path: &str,
        project_path: &str,
    ) -> Result<ProjectInfo> {
        let canonical_project_path = PathBuf::from(project_path)
            .canonicalize()
            .map_err(WorkspaceManagerError::Io)?;
        let project_path_str = canonical_project_path.to_string_lossy().to_string();

        // Check if workspace exists
        if !self.state_service.has_workspace_folder(workspace_path) {
            return Err(WorkspaceManagerError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Workspace not found: {}", workspace_path),
            )));
        }

        let project_hash = generate_path_hash(&project_path_str);

        // Create gitalisk repository to detect Git remote
        let repository =
            CoreGitaliskRepository::new(project_path_str.clone(), workspace_path.to_string());
        let git_remote = self.detect_git_remote(&repository);

        // Create project metadata
        let project_metadata =
            ProjectMetadata::new(project_hash.clone()).with_git_remote(git_remote.clone());

        // Add project to workspace
        self.state_service.add_project(
            workspace_path,
            project_path_str.clone(),
            project_metadata.clone(),
        )?;

        // Get workspace metadata to determine paths
        let workspace_metadata = self
            .state_service
            .get_workspace_folder(workspace_path)
            .ok_or_else(|| {
                WorkspaceManagerError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "Workspace not found",
                ))
            })?;

        // Ensure project directory structure exists
        self.data_directory
            .ensure_project_directory(&workspace_metadata.data_directory_name, &project_hash)?;

        // Build project info
        let database_path = self
            .data_directory
            .project_database_path(&workspace_metadata.data_directory_name, &project_hash);
        let parquet_directory = self
            .data_directory
            .project_parquet_directory(&workspace_metadata.data_directory_name, &project_hash);

        Ok(ProjectInfo {
            project_path: project_path_str,
            workspace_path: workspace_path.to_string(),
            project_hash,
            status: project_metadata.status,
            git_remote,
            framework_version: project_metadata.framework_version,
            last_indexed_at: project_metadata.last_indexed_at,
            error_message: project_metadata.error_message,
            database_path,
            parquet_directory,
        })
    }

    /// Get information about a workspace folder
    pub fn get_workspace_info(&self, workspace_path: &str) -> Option<WorkspaceInfo> {
        self.state_service
            .get_workspace_folder(workspace_path)
            .map(|metadata| WorkspaceInfo {
                workspace_path: workspace_path.to_string(),
                data_directory_name: metadata.data_directory_name.clone(),
                status: metadata.status.clone(),
                framework_version: metadata.framework_version.clone(),
                last_indexed_at: metadata.last_indexed_at,
                project_count: metadata.project_count(),
            })
    }

    /// Get information about a project
    pub fn get_project_info(
        &self,
        workspace_path: &str,
        project_path: &str,
    ) -> Option<ProjectInfo> {
        let workspace_metadata = self.state_service.get_workspace_folder(workspace_path)?;
        let project_metadata = workspace_metadata.get_project(project_path)?;

        let database_path = self.data_directory.project_database_path(
            &workspace_metadata.data_directory_name,
            &project_metadata.project_hash,
        );
        let parquet_directory = self.data_directory.project_parquet_directory(
            &workspace_metadata.data_directory_name,
            &project_metadata.project_hash,
        );

        Some(ProjectInfo {
            project_path: project_path.to_string(),
            workspace_path: workspace_path.to_string(),
            project_hash: project_metadata.project_hash.clone(),
            status: project_metadata.status.clone(),
            git_remote: project_metadata.git_remote.clone(),
            framework_version: project_metadata.framework_version.clone(),
            last_indexed_at: project_metadata.last_indexed_at,
            error_message: project_metadata.error_message.clone(),
            database_path,
            parquet_directory,
        })
    }

    /// Get project info by project path (searches across all workspaces)
    pub fn get_project_for_path(&self, project_path: &str) -> Option<ProjectInfo> {
        if let Some((workspace_path, _project_metadata)) =
            self.state_service.find_project(project_path)
        {
            self.get_project_info(&workspace_path, project_path)
        } else {
            None
        }
    }

    /// List all registered workspace folders
    pub fn list_workspace_folders(&self) -> Vec<WorkspaceInfo> {
        self.state_service.with_manifest(|manifest| {
            manifest
                .workspace_folders()
                .iter()
                .map(|(workspace_path, metadata)| WorkspaceInfo {
                    workspace_path: workspace_path.clone(),
                    data_directory_name: metadata.data_directory_name.clone(),
                    status: metadata.status.clone(),
                    framework_version: metadata.framework_version.clone(),
                    last_indexed_at: metadata.last_indexed_at,
                    project_count: metadata.project_count(),
                })
                .collect()
        })
    }

    /// List all registered projects across all workspaces
    pub fn list_all_projects(&self) -> Vec<ProjectInfo> {
        let projects = self.state_service.get_all_projects();
        let mut project_infos = Vec::with_capacity(projects.len());

        for (workspace_path, project_path, project_metadata) in projects {
            if let Some(workspace_metadata) =
                self.state_service.get_workspace_folder(&workspace_path)
            {
                let database_path = self.data_directory.project_database_path(
                    &workspace_metadata.data_directory_name,
                    &project_metadata.project_hash,
                );
                let parquet_directory = self.data_directory.project_parquet_directory(
                    &workspace_metadata.data_directory_name,
                    &project_metadata.project_hash,
                );

                project_infos.push(ProjectInfo {
                    project_path,
                    workspace_path,
                    project_hash: project_metadata.project_hash,
                    status: project_metadata.status,
                    git_remote: project_metadata.git_remote,
                    framework_version: project_metadata.framework_version,
                    last_indexed_at: project_metadata.last_indexed_at,
                    error_message: project_metadata.error_message,
                    database_path,
                    parquet_directory,
                });
            }
        }

        project_infos
    }

    /// List projects in a specific workspace folder
    pub fn list_projects_in_workspace(&self, workspace_path: &str) -> Vec<ProjectInfo> {
        let workspace_metadata = match self.state_service.get_workspace_folder(workspace_path) {
            Some(metadata) => metadata,
            None => return Vec::new(),
        };

        let mut project_infos = Vec::with_capacity(workspace_metadata.project_count());

        for (project_path, project_metadata) in &workspace_metadata.projects {
            let database_path = self.data_directory.project_database_path(
                &workspace_metadata.data_directory_name,
                &project_metadata.project_hash,
            );
            let parquet_directory = self.data_directory.project_parquet_directory(
                &workspace_metadata.data_directory_name,
                &project_metadata.project_hash,
            );

            project_infos.push(ProjectInfo {
                project_path: project_path.clone(),
                workspace_path: workspace_path.to_string(),
                project_hash: project_metadata.project_hash.clone(),
                status: project_metadata.status.clone(),
                git_remote: project_metadata.git_remote.clone(),
                framework_version: project_metadata.framework_version.clone(),
                last_indexed_at: project_metadata.last_indexed_at,
                error_message: project_metadata.error_message.clone(),
                database_path,
                parquet_directory,
            });
        }

        project_infos
    }

    /// Mark a project as being indexed
    pub fn mark_project_indexing(&self, workspace_path: &str, project_path: &str) -> Result<bool> {
        self.state_service
            .update_project(workspace_path, project_path, |project| {
                *project = project.clone().mark_indexing();
            })
    }

    /// Mark a project as successfully indexed
    pub fn mark_project_indexed(&self, workspace_path: &str, project_path: &str) -> Result<bool> {
        self.state_service
            .update_project(workspace_path, project_path, |project| {
                *project = project.clone().mark_indexed(FRAMEWORK_VERSION.to_string());
            })
    }

    /// Mark a project as having an error
    pub fn mark_project_error(
        &self,
        workspace_path: &str,
        project_path: &str,
        error_message: String,
    ) -> Result<bool> {
        self.state_service
            .update_project(workspace_path, project_path, |project| {
                *project = project.clone().with_error(error_message);
            })
    }

    /// Remove a workspace folder and all its projects
    pub fn remove_workspace_folder(&self, workspace_path: &str) -> Result<bool> {
        let workspace_metadata = match self.state_service.get_workspace_folder(workspace_path) {
            Some(metadata) => metadata,
            None => return Ok(false),
        };

        // Remove physical directories
        self.data_directory
            .remove_workspace_folder_directory(&workspace_metadata.data_directory_name)?;

        // Remove from manifest
        let removed = self.state_service.remove_workspace_folder(workspace_path)?;

        if removed.is_some() {
            info!("Removed workspace folder: {}", workspace_path);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Remove a specific project
    pub fn remove_project(&self, workspace_path: &str, project_path: &str) -> Result<bool> {
        let workspace_metadata = match self.state_service.get_workspace_folder(workspace_path) {
            Some(metadata) => metadata,
            None => return Ok(false),
        };

        let project_metadata = match workspace_metadata.get_project(project_path) {
            Some(metadata) => metadata,
            None => return Ok(false),
        };

        // Remove physical project directory
        self.data_directory.remove_project_directory(
            &workspace_metadata.data_directory_name,
            &project_metadata.project_hash,
        )?;

        // Remove from manifest
        let removed = self
            .state_service
            .remove_project(workspace_path, project_path)?;

        if removed.is_some() {
            info!(
                "Removed project: {} from workspace: {}",
                project_path, workspace_path
            );
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Get the size of a workspace folder's data
    pub fn get_workspace_folder_size(&self, workspace_path: &str) -> Result<u64> {
        let workspace_metadata = self
            .state_service
            .get_workspace_folder(workspace_path)
            .ok_or_else(|| {
                WorkspaceManagerError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "Workspace not found",
                ))
            })?;

        self.data_directory
            .get_workspace_folder_directory_size(&workspace_metadata.data_directory_name)
    }

    /// Get the size of a project's data
    pub fn get_project_size(&self, workspace_path: &str, project_path: &str) -> Result<u64> {
        let workspace_metadata = self
            .state_service
            .get_workspace_folder(workspace_path)
            .ok_or_else(|| {
                WorkspaceManagerError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "Workspace not found",
                ))
            })?;

        let project_metadata = workspace_metadata
            .get_project(project_path)
            .ok_or_else(|| {
                WorkspaceManagerError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "Project not found",
                ))
            })?;

        self.data_directory.get_project_directory_size(
            &workspace_metadata.data_directory_name,
            &project_metadata.project_hash,
        )
    }

    /// Get data directory information
    pub fn get_data_directory_info(
        &self,
    ) -> Result<crate::data_directory::WorkspaceFolderDataDirectoryInfo> {
        self.data_directory.get_info()
    }

    /// Detect Git remote for a repository using gitalisk
    fn detect_git_remote(&self, repository: &CoreGitaliskRepository) -> Option<String> {
        // Use git command to get remote URL
        // This is a simple implementation - could be enhanced with more sophisticated remote detection
        match std::process::Command::new("git")
            .args(["remote", "get-url", "origin"])
            .current_dir(&repository.path)
            .output()
        {
            Ok(output) if output.status.success() => {
                let remote_url = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !remote_url.is_empty() {
                    Some(remote_url)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub fn data_directory(&self) -> &DataDirectory {
        &self.data_directory
    }

    pub fn state_service(&self) -> &LocalStateService {
        &self.state_service
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn create_test_git_repo(path: &Path) {
        fs::create_dir_all(path).unwrap();

        // Initialize git repo
        std::process::Command::new("git")
            .args(["init"])
            .current_dir(path)
            .output()
            .unwrap();

        // Create test files
        fs::write(path.join("README.md"), "# Test Repo").unwrap();
        fs::write(path.join("main.rb"), "puts 'Hello, World!'").unwrap();

        // Configure git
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

        // Add and commit files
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

    #[test]
    fn test_workspace_manager_creation() {
        let temp_dir = TempDir::new().unwrap();
        let manager = WorkspaceManager::new_with_directory(temp_dir.path().to_path_buf()).unwrap();

        let info = manager.get_data_directory_info().unwrap();
        assert_eq!(info.workspace_folder_count, 0);
    }

    #[test]
    fn test_workspace_manager_with_dependencies() {
        let temp_dir = TempDir::new().unwrap();

        // Create dependencies manually for more control
        let data_directory = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        let state_service = LocalStateService::new(data_directory.manifest_path()).unwrap();

        // Use dependency injection constructor
        let manager = WorkspaceManager::new(data_directory, state_service);

        let info = manager.get_data_directory_info().unwrap();
        assert_eq!(info.workspace_folder_count, 0);
    }

    #[test]
    fn test_discover_and_register_workspace() {
        let temp_dir = TempDir::new().unwrap();
        let workspace_path = temp_dir.path().join("test_workspace");
        fs::create_dir_all(&workspace_path).unwrap();

        // Create test repositories
        let repo1_path = workspace_path.join("repo1");
        let repo2_path = workspace_path.join("repo2");
        create_test_git_repo(&repo1_path);
        create_test_git_repo(&repo2_path);

        let data_dir = TempDir::new().unwrap();
        let manager = WorkspaceManager::new_with_directory(data_dir.path().to_path_buf()).unwrap();

        let result = manager
            .discover_and_register_workspace(&workspace_path)
            .unwrap();

        assert_eq!(result.total_repositories, 2);
        assert_eq!(result.projects_found.len(), 2);

        // Verify workspace is registered
        let workspace_info = manager.get_workspace_info(&result.workspace_path);
        assert!(workspace_info.is_some());
        assert_eq!(workspace_info.unwrap().project_count, 2);
    }

    #[test]
    fn test_project_lifecycle() {
        let temp_dir = TempDir::new().unwrap();
        let workspace_path = temp_dir.path().join("test_workspace");
        let project_path = workspace_path.join("test_project");

        fs::create_dir_all(&workspace_path).unwrap();
        create_test_git_repo(&project_path);

        let data_dir = TempDir::new().unwrap();
        let manager = WorkspaceManager::new_with_directory(data_dir.path().to_path_buf()).unwrap();

        // Register workspace first
        let result = manager
            .discover_and_register_workspace(&workspace_path)
            .unwrap();
        let workspace_path_str = result.workspace_path;

        // Use the actual project path from the discovery result
        assert!(!result.projects_found.is_empty());
        let project_path_str = result.projects_found[0].project_path.clone();

        // Get project info
        let project_info = manager.get_project_info(&workspace_path_str, &project_path_str);
        assert!(project_info.is_some());
        assert_eq!(project_info.as_ref().unwrap().status, Status::Pending);

        // Mark as indexing
        let updated = manager
            .mark_project_indexing(&workspace_path_str, &project_path_str)
            .unwrap();
        assert!(updated);

        let project_info = manager
            .get_project_info(&workspace_path_str, &project_path_str)
            .unwrap();
        assert_eq!(project_info.status, Status::Indexing);

        // Mark as indexed
        let updated = manager
            .mark_project_indexed(&workspace_path_str, &project_path_str)
            .unwrap();
        assert!(updated);

        let project_info = manager
            .get_project_info(&workspace_path_str, &project_path_str)
            .unwrap();
        assert_eq!(project_info.status, Status::Indexed);
        assert!(project_info.last_indexed_at.is_some());

        // Mark as error
        let updated = manager
            .mark_project_error(
                &workspace_path_str,
                &project_path_str,
                "Test error".to_string(),
            )
            .unwrap();
        assert!(updated);

        let project_info = manager
            .get_project_info(&workspace_path_str, &project_path_str)
            .unwrap();
        assert_eq!(project_info.status, Status::Error);
        assert_eq!(project_info.error_message, Some("Test error".to_string()));
    }

    #[test]
    fn test_list_operations() {
        let temp_dir = TempDir::new().unwrap();
        let workspace_path = temp_dir.path().join("test_workspace");
        fs::create_dir_all(&workspace_path).unwrap();

        let repo_path = workspace_path.join("test_repo");
        create_test_git_repo(&repo_path);

        let data_dir = TempDir::new().unwrap();
        let manager = WorkspaceManager::new_with_directory(data_dir.path().to_path_buf()).unwrap();

        // Register workspace
        let result = manager
            .discover_and_register_workspace(&workspace_path)
            .unwrap();

        // Test list operations
        let workspaces = manager.list_workspace_folders();
        assert_eq!(workspaces.len(), 1);
        assert_eq!(workspaces[0].project_count, 1);

        let all_projects = manager.list_all_projects();
        assert_eq!(all_projects.len(), 1);

        let workspace_projects = manager.list_projects_in_workspace(&result.workspace_path);
        assert_eq!(workspace_projects.len(), 1);
    }

    #[test]
    fn test_removal_operations() {
        let temp_dir = TempDir::new().unwrap();
        let workspace_path = temp_dir.path().join("test_workspace");
        fs::create_dir_all(&workspace_path).unwrap();

        let repo_path = workspace_path.join("test_repo");
        create_test_git_repo(&repo_path);

        let data_dir = TempDir::new().unwrap();
        let manager = WorkspaceManager::new_with_directory(data_dir.path().to_path_buf()).unwrap();

        // Register workspace
        let result = manager
            .discover_and_register_workspace(&workspace_path)
            .unwrap();
        let workspace_path_str = result.workspace_path;

        // Use the actual project path from the discovery result
        assert!(!result.projects_found.is_empty());
        let project_path_str = result.projects_found[0].project_path.clone();

        // Remove project
        let removed = manager
            .remove_project(&workspace_path_str, &project_path_str)
            .unwrap();
        assert!(removed);

        let workspace_projects = manager.list_projects_in_workspace(&workspace_path_str);
        assert_eq!(workspace_projects.len(), 0);

        // Remove workspace
        let removed = manager
            .remove_workspace_folder(&workspace_path_str)
            .unwrap();
        assert!(removed);

        let workspaces = manager.list_workspace_folders();
        assert_eq!(workspaces.len(), 0);
    }
}
