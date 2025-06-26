use crate::errors::{Result, WorkspaceManagerError};
use crate::manifest::Manifest;
use log::{debug, info, warn};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// Service for managing the local state manifest JSON file
/// Provides thread-safe access to the manifest with optimized I/O operations
#[derive(Debug)]
pub struct LocalStateService {
    manifest_path: PathBuf,
    manifest: Arc<RwLock<Manifest>>,
}

impl LocalStateService {
    /// Create a new LocalStateService with the given manifest file path
    pub fn new(manifest_path: impl Into<PathBuf>) -> Result<Self> {
        let manifest_path = manifest_path.into();
        let service = Self {
            manifest_path,
            manifest: Arc::new(RwLock::new(Manifest::new())),
        };

        // Load existing manifest if it exists
        if service.manifest_path.exists() {
            service.load_manifest()?;
        } else {
            // Create parent directory if it doesn't exist
            if let Some(parent) = service.manifest_path.parent() {
                fs::create_dir_all(parent).map_err(WorkspaceManagerError::Io)?;
            }
            // Save initial empty manifest
            service.save_manifest()?;
        }

        Ok(service)
    }

    /// Load the manifest from disk
    fn load_manifest(&self) -> Result<()> {
        debug!("Loading manifest from: {}", self.manifest_path.display());

        let content = fs::read_to_string(&self.manifest_path)?;
        let loaded_manifest: Manifest = serde_json::from_str(&content)?;

        {
            let mut manifest = self.manifest.write().unwrap();
            *manifest = loaded_manifest;
        }

        info!(
            "Loaded manifest with {} workspace folders",
            self.get_workspace_folder_count()
        );
        Ok(())
    }

    /// Save the manifest to disk with atomic write operation
    fn save_manifest(&self) -> Result<()> {
        debug!("Saving manifest to: {}", self.manifest_path.display());

        let content = {
            let manifest = self.manifest.read().unwrap();
            serde_json::to_string_pretty(&*manifest)?
        };

        // Atomic write: write to temp file first, then rename
        let temp_path = self.manifest_path.with_extension("tmp");
        fs::write(&temp_path, content)?;
        fs::rename(&temp_path, &self.manifest_path)?;

        debug!("Manifest saved successfully");
        Ok(())
    }

    /// Get a read-only reference to the manifest
    pub fn with_manifest<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&Manifest) -> R,
    {
        let manifest = self.manifest.read().unwrap();
        f(&manifest)
    }

    /// Get a mutable reference to the manifest and save changes
    pub fn with_manifest_mut<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut Manifest) -> R,
    {
        let result = {
            let mut manifest = self.manifest.write().unwrap();
            f(&mut manifest)
        };

        // Save after modifications
        self.save_manifest()?;
        Ok(result)
    }

    /// Get the number of workspace folders in the manifest
    pub fn get_workspace_folder_count(&self) -> usize {
        self.with_manifest(|manifest| manifest.workspace_folder_count())
    }

    /// Get all workspace folder paths
    pub fn get_workspace_folder_paths(&self) -> Vec<String> {
        self.with_manifest(|manifest| {
            manifest
                .workspace_folder_paths()
                .into_iter()
                .cloned()
                .collect()
        })
    }

    /// Check if a workspace folder exists in the manifest
    pub fn has_workspace_folder(&self, workspace_path: &str) -> bool {
        self.with_manifest(|manifest| manifest.get_workspace_folder(workspace_path).is_some())
    }

    /// Get workspace folder metadata
    pub fn get_workspace_folder(
        &self,
        workspace_path: &str,
    ) -> Option<crate::manifest::WorkspaceFolderMetadata> {
        self.with_manifest(|manifest| manifest.get_workspace_folder(workspace_path).cloned())
    }

    /// Add or update a workspace folder in the manifest
    pub fn add_workspace_folder(
        &self,
        workspace_path: String,
        metadata: crate::manifest::WorkspaceFolderMetadata,
    ) -> Result<()> {
        self.with_manifest_mut(|manifest| {
            manifest.add_workspace_folder(workspace_path, metadata);
        })
    }

    /// Remove a workspace folder from the manifest
    pub fn remove_workspace_folder(
        &self,
        workspace_path: &str,
    ) -> Result<Option<crate::manifest::WorkspaceFolderMetadata>> {
        self.with_manifest_mut(|manifest| manifest.remove_workspace_folder(workspace_path))
    }

    /// Add or update a project in a workspace folder
    pub fn add_project(
        &self,
        workspace_path: &str,
        project_path: String,
        metadata: crate::manifest::ProjectMetadata,
    ) -> Result<()> {
        self.with_manifest_mut(|manifest| {
            if let Some(workspace_metadata) = manifest.get_workspace_folder_mut(workspace_path) {
                workspace_metadata.add_project(project_path, metadata);
                workspace_metadata.update_status_from_projects();
            }
        })
    }

    /// Remove a project from a workspace folder
    pub fn remove_project(
        &self,
        workspace_path: &str,
        project_path: &str,
    ) -> Result<Option<crate::manifest::ProjectMetadata>> {
        self.with_manifest_mut(|manifest| {
            if let Some(workspace_metadata) = manifest.get_workspace_folder_mut(workspace_path) {
                let result = workspace_metadata.remove_project(project_path);
                workspace_metadata.update_status_from_projects();
                result
            } else {
                None
            }
        })
    }

    /// Get a project from any workspace folder
    pub fn get_project(
        &self,
        workspace_path: &str,
        project_path: &str,
    ) -> Option<crate::manifest::ProjectMetadata> {
        self.with_manifest(|manifest| {
            manifest
                .get_workspace_folder(workspace_path)
                .and_then(|workspace| workspace.get_project(project_path))
                .cloned()
        })
    }

    /// Update project metadata
    pub fn update_project<F>(&self, workspace_path: &str, project_path: &str, f: F) -> Result<bool>
    where
        F: FnOnce(&mut crate::manifest::ProjectMetadata),
    {
        self.with_manifest_mut(|manifest| {
            if let Some(workspace_metadata) = manifest.get_workspace_folder_mut(workspace_path) {
                if let Some(project_metadata) = workspace_metadata.get_project_mut(project_path) {
                    f(project_metadata);
                    workspace_metadata.update_status_from_projects();
                    return true;
                }
            }
            false
        })
    }

    /// Get all projects across all workspace folders
    pub fn get_all_projects(&self) -> Vec<(String, String, crate::manifest::ProjectMetadata)> {
        self.with_manifest(|manifest| {
            let workspace_folders = manifest.workspace_folders();
            let total_projects: usize = workspace_folders.values().map(|w| w.project_count()).sum();
            let mut projects = Vec::with_capacity(total_projects);

            for (workspace_path, workspace_metadata) in workspace_folders {
                for (project_path, project_metadata) in &workspace_metadata.projects {
                    projects.push((
                        workspace_path.clone(),
                        project_path.clone(),
                        project_metadata.clone(),
                    ));
                }
            }

            projects
        })
    }

    /// Find a project by its path across all workspaces
    pub fn find_project(
        &self,
        project_path: &str,
    ) -> Option<(String, crate::manifest::ProjectMetadata)> {
        self.with_manifest(|manifest| {
            manifest
                .find_project(project_path)
                .map(|(workspace_path, project_metadata)| {
                    (workspace_path.to_string(), project_metadata.clone())
                })
        })
    }

    /// Force reload the manifest from disk (useful for external changes)
    pub fn reload(&self) -> Result<()> {
        if self.manifest_path.exists() {
            self.load_manifest()
        } else {
            warn!(
                "Manifest file not found during reload: {}",
                self.manifest_path.display()
            );
            Ok(())
        }
    }

    /// Get the manifest file path
    pub fn manifest_path(&self) -> &Path {
        &self.manifest_path
    }

    /// Check if the manifest file exists
    pub fn manifest_exists(&self) -> bool {
        self.manifest_path.exists()
    }

    /// Create a backup of the current manifest
    pub fn create_backup(&self) -> Result<PathBuf> {
        let backup_path = self.manifest_path.with_extension("backup");
        fs::copy(&self.manifest_path, &backup_path)?;
        info!("Created manifest backup at: {}", backup_path.display());
        Ok(backup_path)
    }

    /// Restore from a backup file
    pub fn restore_from_backup(&self, backup_path: &Path) -> Result<()> {
        if !backup_path.exists() {
            return Err(WorkspaceManagerError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Backup file not found: {}", backup_path.display()),
            )));
        }

        fs::copy(backup_path, &self.manifest_path)?;
        self.load_manifest()?;
        info!("Restored manifest from backup: {}", backup_path.display());
        Ok(())
    }
}

impl Clone for LocalStateService {
    fn clone(&self) -> Self {
        Self {
            manifest_path: self.manifest_path.clone(),
            manifest: Arc::clone(&self.manifest),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ProjectMetadata, Status, WorkspaceFolderMetadata};
    use tempfile::TempDir;

    #[test]
    fn test_local_state_service_creation() {
        let temp_dir = TempDir::new().unwrap();
        let manifest_path = temp_dir.path().join("test_manifest.json");

        let service = LocalStateService::new(manifest_path.clone()).unwrap();

        assert!(manifest_path.exists());
        assert_eq!(service.get_workspace_folder_count(), 0);
    }

    #[test]
    fn test_workspace_folder_operations() {
        let temp_dir = TempDir::new().unwrap();
        let manifest_path = temp_dir.path().join("test_manifest.json");
        let service = LocalStateService::new(manifest_path).unwrap();

        let workspace_metadata = WorkspaceFolderMetadata::new("test_hash".to_string());
        let workspace_path = "/path/to/workspace".to_string();

        // Add workspace folder
        service
            .add_workspace_folder(workspace_path.clone(), workspace_metadata)
            .unwrap();
        assert_eq!(service.get_workspace_folder_count(), 1);
        assert!(service.has_workspace_folder(&workspace_path));

        // Get workspace folder
        let retrieved = service.get_workspace_folder(&workspace_path);
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().data_directory_name, "test_hash");

        // Remove workspace folder
        let removed = service.remove_workspace_folder(&workspace_path).unwrap();
        assert!(removed.is_some());
        assert_eq!(service.get_workspace_folder_count(), 0);
    }

    #[test]
    fn test_project_operations() {
        let temp_dir = TempDir::new().unwrap();
        let manifest_path = temp_dir.path().join("test_manifest.json");
        let service = LocalStateService::new(manifest_path).unwrap();

        let workspace_metadata = WorkspaceFolderMetadata::new("workspace_hash".to_string());
        let workspace_path = "/path/to/workspace".to_string();
        let project_path = "/path/to/project".to_string();

        // Add workspace folder first
        service
            .add_workspace_folder(workspace_path.clone(), workspace_metadata)
            .unwrap();

        // Add project
        let project_metadata = ProjectMetadata::new("project_hash".to_string());
        service
            .add_project(&workspace_path, project_path.clone(), project_metadata)
            .unwrap();

        // Get project
        let retrieved = service.get_project(&workspace_path, &project_path);
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().project_hash, "project_hash");

        // Update project
        let updated = service
            .update_project(&workspace_path, &project_path, |project| {
                project.status = Status::Indexed;
            })
            .unwrap();
        assert!(updated);

        // Verify update
        let updated_project = service.get_project(&workspace_path, &project_path).unwrap();
        assert_eq!(updated_project.status, Status::Indexed);

        // Remove project
        let removed = service
            .remove_project(&workspace_path, &project_path)
            .unwrap();
        assert!(removed.is_some());
        assert!(
            service
                .get_project(&workspace_path, &project_path)
                .is_none()
        );
    }

    #[test]
    fn test_persistence() {
        let temp_dir = TempDir::new().unwrap();
        let manifest_path = temp_dir.path().join("test_manifest.json");

        // Create service and add data
        {
            let service = LocalStateService::new(manifest_path.clone()).unwrap();
            let workspace_metadata = WorkspaceFolderMetadata::new("test_hash".to_string());
            service
                .add_workspace_folder("/test/workspace".to_string(), workspace_metadata)
                .unwrap();
        }

        // Create new service with same path and verify data persisted
        {
            let service = LocalStateService::new(manifest_path).unwrap();
            assert_eq!(service.get_workspace_folder_count(), 1);
            assert!(service.has_workspace_folder("/test/workspace"));
        }
    }

    #[test]
    fn test_find_project() {
        let temp_dir = TempDir::new().unwrap();
        let manifest_path = temp_dir.path().join("test_manifest.json");
        let service = LocalStateService::new(manifest_path).unwrap();

        // Add workspace and project
        let workspace_metadata = WorkspaceFolderMetadata::new("workspace_hash".to_string());
        let workspace_path = "/path/to/workspace".to_string();
        let project_path = "/path/to/project".to_string();

        service
            .add_workspace_folder(workspace_path.clone(), workspace_metadata)
            .unwrap();

        let project_metadata = ProjectMetadata::new("project_hash".to_string());
        service
            .add_project(&workspace_path, project_path.clone(), project_metadata)
            .unwrap();

        // Find project
        let found = service.find_project(&project_path);
        assert!(found.is_some());
        assert_eq!(found.unwrap().0, workspace_path);
    }

    #[test]
    fn test_backup_and_restore() {
        let temp_dir = TempDir::new().unwrap();
        let manifest_path = temp_dir.path().join("test_manifest.json");
        let service = LocalStateService::new(manifest_path).unwrap();

        // Add some data
        let workspace_metadata = WorkspaceFolderMetadata::new("test_hash".to_string());
        service
            .add_workspace_folder("/test/workspace".to_string(), workspace_metadata)
            .unwrap();

        // Create backup
        let backup_path = service.create_backup().unwrap();
        assert!(backup_path.exists());

        // Modify data
        service.remove_workspace_folder("/test/workspace").unwrap();
        assert_eq!(service.get_workspace_folder_count(), 0);

        // Restore from backup
        service.restore_from_backup(&backup_path).unwrap();
        assert_eq!(service.get_workspace_folder_count(), 1);
        assert!(service.has_workspace_folder("/test/workspace"));
    }
}
