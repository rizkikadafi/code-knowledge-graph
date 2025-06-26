//! Data directory management for the workspace-manager crate
//!
//! This module handles the centralized data directory where all Knowledge Graph
//! workspace folder data is stored, including manifest files, Kuzu databases, and Parquet files.
//! The typical structure of the data directory would look like this:
//! 
//! ```text
//! gkg_data_directory/
//! ├── gkg_workspace_folders/
//! │   ├── workspace_folder_1_hash/
//! │   │   ├── kuzu_db/  
//! │   │   ├── parquet_files/
//! │   ├── workspace_folder_2_hash/
//! │   │   ├── kuzu_db/
//! │   │   ├── parquet_files/
//! ├── gkg_manifest.json
//! ```

use crate::errors::{Result, WorkspaceManagerError};
use std::path::{Path, PathBuf};

const GKG_DATA_DIR_NAME: &str = "gkg_data_directory";
const GKG_WORKSPACE_FOLDERS_NAME: &str = "gkg_workspace_folders";
const GKG_MANIFEST_FILE_NAME: &str = "gkg_manifest.json";

/// Manages the centralized data directory for the Knowledge Graph framework
#[derive(Debug, Clone)]
pub struct DataDirectory {
    /// Root directory for all Knowledge Graph data
    root_path: PathBuf,
}

impl DataDirectory {
    /// Create a new data directory manager using the system's standard data directory
    pub fn new_system_default() -> Result<Self> {
        let root_path = Self::get_system_data_directory()?;
        Self::new(root_path)
    }

    /// Create a new data directory manager with a custom root path
    pub fn new(root_path: PathBuf) -> Result<Self> {
        let data_dir = Self { root_path };
        data_dir.ensure_directory_structure()?;
        Ok(data_dir)
    }

    /// Get the system-specific data directory for the Knowledge Graph
    fn get_system_data_directory() -> Result<PathBuf> {
        dirs::data_dir()
            .map(|data_dir| data_dir.join(GKG_DATA_DIR_NAME))
            .ok_or(WorkspaceManagerError::SystemDataDirectoryNotFound)
    }

    /// Get the root path of the data directory
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// Get the path to the manifest file
    pub fn manifest_path(&self) -> PathBuf {
        self.root_path.join(GKG_MANIFEST_FILE_NAME)
    }

    /// Get the path to the workspace folders directory
    pub fn workspace_folders_directory(&self) -> PathBuf {
        self.root_path.join(GKG_WORKSPACE_FOLDERS_NAME)
    }

    /// Get the path to a specific workspace folder's data directory
    pub fn workspace_folder_data_directory(&self, data_directory_name: &str) -> PathBuf {
        self.workspace_folders_directory().join(data_directory_name)
    }

    /// Get the path to a specific workspace folder's Kuzu database
    pub fn workspace_folder_database_path(&self, data_directory_name: &str) -> PathBuf {
        self.workspace_folder_data_directory(data_directory_name).join("kuzu_db")
    }

    /// Get the path to a specific workspace folder's Parquet files directory
    pub fn workspace_folder_parquet_directory(&self, data_directory_name: &str) -> PathBuf {
        self.workspace_folder_data_directory(data_directory_name).join("parquet_files")
    }

    /// Ensure all required directory structures exist
    pub fn ensure_directory_structure(&self) -> Result<()> {
        // Create root directory
        if !self.root_path.exists() {
            std::fs::create_dir_all(&self.root_path).map_err(|_| {
                WorkspaceManagerError::DataDirectoryCreationFailed {
                    path: self.root_path.clone(),
                }
            })?;
            log::info!("Created data directory: {}", self.root_path.display());
        }

        // Create workspace folders directory
        let workspace_folders_dir = self.workspace_folders_directory();
        if !workspace_folders_dir.exists() {
            std::fs::create_dir_all(&workspace_folders_dir).map_err(|_| {
                WorkspaceManagerError::DataDirectoryCreationFailed {
                    path: workspace_folders_dir.clone(),
                }
            })?;
            log::debug!("Created workspace folders directory: {}", workspace_folders_dir.display());
        }

        Ok(())
    }

    /// Ensure a specific workspace folder's directory structure exists
    pub fn ensure_workspace_folder_directory(&self, data_directory_name: &str) -> Result<()> {
        let workspace_folder_dir = self.workspace_folder_data_directory(data_directory_name);
        
        if !workspace_folder_dir.exists() {
            std::fs::create_dir_all(&workspace_folder_dir).map_err(|_| {
                WorkspaceManagerError::DataDirectoryCreationFailed {
                    path: workspace_folder_dir.clone(),
                }
            })?;
            log::debug!("Created workspace folder directory: {}", workspace_folder_dir.display());
        }

        // Create subdirectories
        let kuzu_dir = self.workspace_folder_database_path(data_directory_name);
        if !kuzu_dir.exists() {
            std::fs::create_dir_all(&kuzu_dir).map_err(|_| {
                WorkspaceManagerError::DataDirectoryCreationFailed {
                    path: kuzu_dir.clone(),
                }
            })?;
        }

        let parquet_dir = self.workspace_folder_parquet_directory(data_directory_name);
        if !parquet_dir.exists() {
            std::fs::create_dir_all(&parquet_dir).map_err(|_| {
                WorkspaceManagerError::DataDirectoryCreationFailed {
                    path: parquet_dir.clone(),
                }
            })?;
        }

        Ok(())
    }

    /// Remove a workspace folder's data directory and all its contents
    pub fn remove_workspace_folder_directory(&self, data_directory_name: &str) -> Result<()> {
        let workspace_folder_dir = self.workspace_folder_data_directory(data_directory_name);
        
        if workspace_folder_dir.exists() {
            std::fs::remove_dir_all(&workspace_folder_dir)?;
            log::info!("Removed workspace folder directory: {}", workspace_folder_dir.display());
        }

        Ok(())
    }

    /// Get the size of a workspace folder's data directory in bytes
    pub fn get_workspace_folder_directory_size(&self, data_directory_name: &str) -> Result<u64> {
        let workspace_folder_dir = self.workspace_folder_data_directory(data_directory_name);
        Self::calculate_directory_size(&workspace_folder_dir)
    }

    /// Calculate the total size of a directory and all its contents
    fn calculate_directory_size(dir: &Path) -> Result<u64> {
        if !dir.exists() {
            return Ok(0);
        }

        let mut total_size = 0u64;
        
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let metadata = entry.metadata()?;
            
            if metadata.is_dir() {
                total_size += Self::calculate_directory_size(&entry.path())?;
            } else {
                total_size += metadata.len();
            }
        }

        Ok(total_size)
    }

    /// List all workspace folder data directories
    pub fn list_workspace_folder_directories(&self) -> Result<Vec<String>> {
        let workspace_folder_dir = self.workspace_folders_directory();
        
        if !workspace_folder_dir.exists() {
            return Ok(Vec::new());
        }

        let mut workspace_folder_dirs = Vec::new();
        
        for entry in std::fs::read_dir(workspace_folder_dir)? {
            let entry = entry?;
            if entry.metadata()?.is_dir() {
                if let Some(dir_name) = entry.file_name().to_str() {
                    workspace_folder_dirs.push(dir_name.to_string());
                }
            }
        }

        workspace_folder_dirs.sort();
        Ok(workspace_folder_dirs)
    }

    /// Get information about the data directory
    pub fn get_info(&self) -> Result<WorkspaceFolderDataDirectoryInfo> {
        let total_size = Self::calculate_directory_size(&self.root_path)?;
        let workspace_folder_directories = self.list_workspace_folder_directories()?;
        let manifest_exists = self.manifest_path().exists();

        Ok(WorkspaceFolderDataDirectoryInfo {
            root_path: self.root_path.clone(),
            total_size,
            workspace_folder_count: workspace_folder_directories.len(),
            workspace_folder_directories,
            manifest_exists,
        })
    }
}

/// Information about the current state of the data directory
#[derive(Debug, Clone)]
pub struct WorkspaceFolderDataDirectoryInfo {
    /// Root path of the data directory
    pub root_path: PathBuf,
    /// Total size of all data in bytes
    pub total_size: u64,
    /// Number of workspace folder directories
    pub workspace_folder_count: usize,
    /// List of workspace folder directory names
    pub workspace_folder_directories: Vec<String>,
    /// Whether the manifest file exists
    pub manifest_exists: bool,
}

impl WorkspaceFolderDataDirectoryInfo {
    /// Format the total size as a human-readable string
    pub fn format_total_size(&self) -> String {
        format_bytes(self.total_size)
    }
}

/// Format bytes as a human-readable string
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    const THRESHOLD: u64 = 1024;

    if bytes == 0 {
        return "0 B".to_string();
    }

    let mut size = bytes as f64;
    let mut unit_index = 0;

    while size >= THRESHOLD as f64 && unit_index < UNITS.len() - 1 {
        size /= THRESHOLD as f64;
        unit_index += 1;
    }

    if unit_index == 0 {
        format!("{} {}", bytes, UNITS[unit_index])
    } else {
        format!("{:.1} {}", size, UNITS[unit_index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use std::fs;

    #[test]
    fn test_data_directory_creation() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        assert!(data_dir.root_path().exists());
        assert!(data_dir.workspace_folders_directory().exists());
        assert!(data_dir.manifest_path().parent().unwrap().exists());
    }

    #[test]
    fn test_new_system_default() {
        // Test that new_system_default either succeeds or fails gracefully
        match DataDirectory::new_system_default() {
            Ok(data_dir) => {
                // If it succeeds, verify the basic structure
                assert!(data_dir.root_path().exists());
                assert!(data_dir.workspace_folders_directory().exists());
                
                // Cleanup by removing the created directory to avoid polluting the system
                if let Err(e) = std::fs::remove_dir_all(data_dir.root_path()) {
                    // Log but don't fail the test if cleanup fails
                    eprintln!("Warning: Failed to cleanup test data directory: {}", e);
                }
            }
            Err(WorkspaceManagerError::SystemDataDirectoryNotFound) => {
                // This is expected on some systems, test passes
            }
            Err(e) => {
                panic!("Unexpected error from new_system_default: {:?}", e);
            }
        }
    }

    #[test]
    fn test_workspace_folder_directory_creation() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        let workspace_folder_name = "test-workspace-folder-name";
        data_dir.ensure_workspace_folder_directory(workspace_folder_name).unwrap();
        
        assert!(data_dir.workspace_folder_data_directory(workspace_folder_name).exists());
        assert!(data_dir.workspace_folder_database_path(workspace_folder_name).exists());
        assert!(data_dir.workspace_folder_parquet_directory(workspace_folder_name).exists());
    }

    #[test]
    fn test_path_getters() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        let workspace_name = "test-workspace";
        
        // Test root path
        assert_eq!(data_dir.root_path(), temp_dir.path());
        
        // Test manifest path
        let expected_manifest = temp_dir.path().join(GKG_MANIFEST_FILE_NAME);
        assert_eq!(data_dir.manifest_path(), expected_manifest);
        
        // Test workspace folders directory
        let expected_workspace_folders = temp_dir.path().join(GKG_WORKSPACE_FOLDERS_NAME);
        assert_eq!(data_dir.workspace_folders_directory(), expected_workspace_folders);
        
        // Test workspace folder data directory
        let expected_data_dir = expected_workspace_folders.join(workspace_name);
        assert_eq!(data_dir.workspace_folder_data_directory(workspace_name), expected_data_dir);
        
        // Test database path
        let expected_db_path = expected_data_dir.join("kuzu_db");
        assert_eq!(data_dir.workspace_folder_database_path(workspace_name), expected_db_path);
        
        // Test parquet directory path
        let expected_parquet_path = expected_data_dir.join("parquet_files");
        assert_eq!(data_dir.workspace_folder_parquet_directory(workspace_name), expected_parquet_path);
    }

    #[test]
    fn test_remove_workspace_folder_directory() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        let workspace_name = "test-workspace-to-remove";
        
        // Create the workspace folder directory
        data_dir.ensure_workspace_folder_directory(workspace_name).unwrap();
        assert!(data_dir.workspace_folder_data_directory(workspace_name).exists());
        
        // Remove it
        data_dir.remove_workspace_folder_directory(workspace_name).unwrap();
        assert!(!data_dir.workspace_folder_data_directory(workspace_name).exists());
        
        // Removing non-existent directory should not error
        data_dir.remove_workspace_folder_directory("non-existent").unwrap();
    }

    #[test]
    fn test_list_workspace_folder_directories() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        // Initially empty
        let dirs = data_dir.list_workspace_folder_directories().unwrap();
        assert!(dirs.is_empty());
        
        // Create several workspace folders
        let workspace_names = vec!["workspace-z", "workspace-a", "workspace-m"];
        for name in &workspace_names {
            data_dir.ensure_workspace_folder_directory(name).unwrap();
        }
        
        // List should return sorted names
        let dirs = data_dir.list_workspace_folder_directories().unwrap();
        assert_eq!(dirs.len(), 3);
        assert_eq!(dirs, vec!["workspace-a", "workspace-m", "workspace-z"]);
    }

    #[test]
    fn test_directory_size_calculation() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        let workspace_name = "test-workspace-size";
        data_dir.ensure_workspace_folder_directory(workspace_name).unwrap();
        
        // Initially should be small (just empty directories)
        let initial_size = data_dir.get_workspace_folder_directory_size(workspace_name).unwrap();
        
        // Create some test files
        let workspace_dir = data_dir.workspace_folder_data_directory(workspace_name);
        let test_file = workspace_dir.join("test.txt");
        fs::write(&test_file, "Hello, World!").unwrap();
        
        // Size should increase
        let new_size = data_dir.get_workspace_folder_directory_size(workspace_name).unwrap();
        assert!(new_size > initial_size);
        assert!(new_size >= 13); // "Hello, World!" is 13 bytes
        
        // Test with non-existent directory
        let non_existent_size = data_dir.get_workspace_folder_directory_size("non-existent").unwrap();
        assert_eq!(non_existent_size, 0);
    }

    #[test]
    fn test_nested_directory_size_calculation() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        let workspace_name = "test-nested-size";
        data_dir.ensure_workspace_folder_directory(workspace_name).unwrap();
        
        let workspace_dir = data_dir.workspace_folder_data_directory(workspace_name);
        
        // Create nested directories with files
        let nested_dir = workspace_dir.join("nested").join("deep");
        fs::create_dir_all(&nested_dir).unwrap();
        
        fs::write(workspace_dir.join("root.txt"), "root").unwrap();
        fs::write(nested_dir.join("deep.txt"), "deep file content").unwrap();
        
        let total_size = data_dir.get_workspace_folder_directory_size(workspace_name).unwrap();
        assert!(total_size >= 21); // "root" (4) + "deep file content" (17) = 21 bytes minimum
    }

    #[test]
    fn test_get_info() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        // Create some workspace folders
        data_dir.ensure_workspace_folder_directory("workspace-1").unwrap();
        data_dir.ensure_workspace_folder_directory("workspace-2").unwrap();
        
        // Create a test file to add some size
        let workspace_dir = data_dir.workspace_folder_data_directory("workspace-1");
        fs::write(workspace_dir.join("test.txt"), "test content").unwrap();
        
        let info = data_dir.get_info().unwrap();
        
        assert_eq!(info.root_path, temp_dir.path());
        assert_eq!(info.workspace_folder_count, 2);
        assert!(info.workspace_folder_directories.contains(&"workspace-1".to_string()));
        assert!(info.workspace_folder_directories.contains(&"workspace-2".to_string()));
        assert!(info.total_size > 0);
        assert!(!info.manifest_exists); // We haven't created a manifest file
    }

    #[test]
    fn test_get_info_with_manifest() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        // Create a manifest file
        fs::write(data_dir.manifest_path(), r#"{"version": "1.0"}"#).unwrap();
        
        let info = data_dir.get_info().unwrap();
        assert!(info.manifest_exists);
    }

    #[test]
    fn test_ensure_directory_structure_idempotent() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        // Should be able to call multiple times without error
        data_dir.ensure_directory_structure().unwrap();
        data_dir.ensure_directory_structure().unwrap();
        
        assert!(data_dir.root_path().exists());
        assert!(data_dir.workspace_folders_directory().exists());
    }

    #[test]
    fn test_ensure_workspace_folder_directory_idempotent() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        let workspace_name = "test-idempotent";
        
        // Should be able to call multiple times without error
        data_dir.ensure_workspace_folder_directory(workspace_name).unwrap();
        data_dir.ensure_workspace_folder_directory(workspace_name).unwrap();
        
        assert!(data_dir.workspace_folder_data_directory(workspace_name).exists());
        assert!(data_dir.workspace_folder_database_path(workspace_name).exists());
        assert!(data_dir.workspace_folder_parquet_directory(workspace_name).exists());
    }

    #[test]
    fn test_workspace_folder_names_with_special_characters() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        // Test with various characters that might be in hash strings
        let workspace_names = vec![
            "workspace-with-dashes",
            "workspace_with_underscores",
            "workspace123with456numbers",
            "WorkspaceWithCamelCase",
        ];
        
        for name in &workspace_names {
            data_dir.ensure_workspace_folder_directory(name).unwrap();
            assert!(data_dir.workspace_folder_data_directory(name).exists());
        }
        
        let dirs = data_dir.list_workspace_folder_directories().unwrap();
        assert_eq!(dirs.len(), workspace_names.len());
        
        // All names should be present
        for name in workspace_names {
            assert!(dirs.contains(&name.to_string()));
        }
    }

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(format_bytes(1024_u64.pow(4)), "1.0 TB");
    }

    #[test]
    fn test_format_total_size() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        let info = data_dir.get_info().unwrap();
        let formatted = info.format_total_size();
        
        // Should be a valid formatted string (ends with a unit)
        assert!(formatted.ends_with(" B") || 
                formatted.ends_with(" KB") || 
                formatted.ends_with(" MB") || 
                formatted.ends_with(" GB") || 
                formatted.ends_with(" TB"));
    }

    #[test]
    fn test_list_workspace_folders_with_files_mixed() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        // Create some workspace folders
        data_dir.ensure_workspace_folder_directory("workspace-1").unwrap();
        data_dir.ensure_workspace_folder_directory("workspace-2").unwrap();
        
        // Create a regular file in the workspace folders directory (should be ignored)
        let workspace_folders_dir = data_dir.workspace_folders_directory();
        fs::write(workspace_folders_dir.join("regular-file.txt"), "content").unwrap();
        
        let dirs = data_dir.list_workspace_folder_directories().unwrap();
        assert_eq!(dirs.len(), 2);
        assert!(dirs.contains(&"workspace-1".to_string()));
        assert!(dirs.contains(&"workspace-2".to_string()));
        // Should not contain the regular file
        assert!(!dirs.contains(&"regular-file.txt".to_string()));
    }

    #[test]
    fn test_directory_size_with_empty_subdirectories() {
        let temp_dir = TempDir::new().unwrap();
        let data_dir = DataDirectory::new(temp_dir.path().to_path_buf()).unwrap();
        
        let workspace_name = "test-empty-subdirs";
        data_dir.ensure_workspace_folder_directory(workspace_name).unwrap();
        
        let workspace_dir = data_dir.workspace_folder_data_directory(workspace_name);
        
        // Create several levels of empty directories
        let deep_dir = workspace_dir.join("level1").join("level2").join("level3");
        fs::create_dir_all(&deep_dir).unwrap();
        
        // Size calculation should work even with just empty directories
        let _size = data_dir.get_workspace_folder_directory_size(workspace_name).unwrap();
        // Test passes if no errors are thrown during size calculation
    }
} 