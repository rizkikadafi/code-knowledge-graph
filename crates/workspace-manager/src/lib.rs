//! # Workspace Manager
//!
//! A stateful project management system for the GitLab Knowledge Graph framework.
//!
//! This crate provides:
//! - Workspace folder registration and lifecycle management
//! - Centralized data directory management  
//! - State persistence for indexed workspaces
//! - Project metadata and status tracking
//! - Git remote detection and integration
//!
//! ## Usage
//!
//! ```rust,no_run
//! use workspace_manager::WorkspaceManager;
//! use std::path::Path;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! // Create a workspace manager with system default data directory
//! let manager = WorkspaceManager::new_system_default()?;
//!
//! // Discover and register a workspace folder
//! let workspace_path = Path::new("/path/to/workspace");
//! let discovery_result = manager.discover_and_register_workspace(workspace_path)?;
//!
//! println!("Found {} projects in workspace", discovery_result.projects_found.len());
//!
//! // List all registered projects
//! let projects = manager.list_all_projects();
//! for project in projects {
//!     println!("Project: {} (Status: {:?})", project.project_path, project.status);
//! }
//!
//! // Mark a project as being indexed
//! if let Some(project) = discovery_result.projects_found.first() {
//!     manager.mark_project_indexing(&discovery_result.workspace_path, &project.project_path)?;
//! }
//! # Ok(())
//! # }
//! ```

pub mod data_directory;
pub mod errors;
pub mod manifest;
pub mod state_service;
pub mod workspace_manager;

// Re-export main types for easier access
pub use data_directory::{DataDirectory, WorkspaceFolderDataDirectoryInfo, format_bytes};
pub use errors::{Result, WorkspaceManagerError};
pub use manifest::{
    Manifest, ProjectMetadata, Status, WorkspaceFolderMetadata, generate_path_hash,
};
pub use state_service::LocalStateService;
pub use workspace_manager::{
    WorkspaceManager, WorkspaceInfo, ProjectInfo, DiscoveryResult, ProjectDiscovery,
};
