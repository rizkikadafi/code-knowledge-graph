use gitalisk_core::repository::gitalisk_repository::{FileStatusInfo, StatusCode};
use std::collections::HashSet;
use std::path::Path;
use crate::database::connection::KuzuConnection;

#[derive(Debug, Clone)]
pub struct FileChanges {
    pub changed_files: HashSet<String>,
    pub deleted_files: HashSet<String>,
    pub changed_dirs: HashSet<String>,
    pub deleted_dirs: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct ReindexingKuzuQueries {
    pub get_definition_nodes_query: String,
    pub get_file_nodes_query: String,
    pub get_directory_nodes_query: String,
    pub delete_definitions_query: String,
    pub delete_files_query: String,
    pub delete_dirs_query: String,
}

// HELPERS

// Convert a path to a relative path 
fn to_relative_path(path: &str, repo_path: &Path) -> String {
    Path::new(path)
        .strip_prefix(repo_path)
        .unwrap_or(Path::new(path))
        .to_string_lossy()
        .to_string()
}

/// Find the highest common ancestor directory from a set of paths
fn find_highest_common_ancestor(paths: &HashSet<&str>, repo_path: &Path) -> Option<String> {
    if paths.is_empty() {
        return None;
    }

    // Convert all paths to their components, stripping repo_path first
    let path_components: Vec<Vec<&str>> = paths
        .iter()
        .filter_map(|path| {
            Path::new(path.trim())
                .strip_prefix(repo_path)
                .ok()
                .map(|rel_path| {
                    rel_path
                        .components()
                        .filter_map(|comp| match comp {
                            std::path::Component::Normal(s) => Some(s.to_str().unwrap()),
                            _ => None,
                        })
                        .collect()
                })
        })
        .collect();

    if path_components.is_empty() {
        return None;
    }

    // Find the shortest path length to avoid index out of bounds
    let min_length = path_components
        .iter()
        .map(|components| components.len())
        .min()
        .unwrap_or(0);

    // Compare components at each level
    let mut common_components = Vec::new();
    'outer: for i in 0..min_length {
        let first_component = path_components[0][i];
        for components in path_components.iter().skip(1) {
            if components[i] != first_component {
                break 'outer;
            }
        }
        common_components.push(first_component);
    }

    if common_components.is_empty() {
        None
    } else {
        Some(common_components.join("/"))
    }
}

// Check if a path is a directory
fn is_dir(path: &str) -> bool {
    path.ends_with('/') || path.split('/').next_back().is_some_and(|s| !s.contains('.'))
}

impl FileChanges {
    pub fn from_git_status(git_status: Vec<FileStatusInfo>) -> Self {
        let mut changed_files = HashSet::new();
        let mut deleted_files = HashSet::new();
        let mut changed_dirs = HashSet::new();
        let mut deleted_dirs = HashSet::new();

        for status in git_status {
            let path = status.path;
            let is_dir = is_dir(&path);

            if status.status.index == StatusCode::Deleted
                || status.status.worktree == StatusCode::Deleted
            {
                match is_dir {
                    true => deleted_dirs.insert(path),
                    false => deleted_files.insert(path),
                };
            } else if status.status.index == StatusCode::Added
                || status.status.worktree == StatusCode::Added
            {
                match is_dir {
                    true => changed_dirs.insert(path),
                    false => changed_files.insert(path),
                };
            } else if status.status.index == StatusCode::Modified
                || status.status.worktree == StatusCode::Modified
            {
                match is_dir {
                    true => changed_dirs.insert(path),
                    false => changed_files.insert(path),
                };
            }
        }

        Self {
            changed_files,
            deleted_files,
            changed_dirs,
            deleted_dirs,
        }
    }

    pub fn from_watched_files(watched_files_paths: Vec<String>) -> Self {
        let mut changed_files = HashSet::new();
        let mut deleted_files = HashSet::new();
        let mut changed_dirs = HashSet::new();
        let mut deleted_dirs = HashSet::new();

        // Check file/directory validity via os
        for path_str in &watched_files_paths {
            let path = Path::new(path_str);
            if path.exists() {
                if path.is_file() {
                    changed_files.insert(path_str.to_string());
                } else if path.is_dir() {
                    changed_dirs.insert(path_str.to_string());
                }
            } else if is_dir(path_str) {
                deleted_dirs.insert(path_str.to_string());
            } else {
                deleted_files.insert(path_str.to_string());
            }
        }

        Self {
            changed_files,
            deleted_files,
            changed_dirs,
            deleted_dirs,
        }
    }

    pub fn has_changes(&self) -> bool {
        !self.changed_files.is_empty()
            || !self.deleted_files.is_empty()
            || !self.changed_dirs.is_empty()
            || !self.deleted_dirs.is_empty()
    }

    pub fn pretty_print(&self) {
        println!("Changed files: {:?}", self.changed_files.len());
        println!("Deleted files: {:?}", self.deleted_files.len());
        println!("Changed dirs: {:?}", self.changed_dirs.len());
        println!("Deleted dirs: {:?}", self.deleted_dirs.len());

        println!("\nChanged files:");
        for file in &self.changed_files {
            println!("  {file}");
        }

        println!("Deleted files:");
        for file in &self.deleted_files {
            println!("  {file}");
        }

        println!("Changed dirs:");
        for dir in &self.changed_dirs {
            println!("  {dir}");
        }

        println!("Deleted dirs:");
        for dir in &self.deleted_dirs {
            println!("  {dir}");
        }
    }

    pub fn get_changed_files_rel_paths(&self, repo_path: &str) -> Vec<String> {
        let repo_path = Path::new(repo_path);
        self.changed_files
            .iter()
            .map(|p| to_relative_path(p, repo_path))
            .collect::<Vec<_>>()
    }

    pub fn get_deleted_files_rel_paths(&self, repo_path: &str) -> Vec<String> {
        let repo_path = Path::new(repo_path);
        self.deleted_files
            .iter()
            .map(|p| to_relative_path(p, repo_path))
            .collect::<Vec<_>>()
    }

    pub fn get_changed_dirs_rel_paths(&self, repo_path: &str) -> Vec<String> {
        let repo_path = Path::new(repo_path);
        self.changed_dirs
            .iter()
            .map(|p| to_relative_path(p, repo_path))
            .collect::<Vec<_>>()
    }

    pub fn get_deleted_dirs_rel_paths(&self, repo_path: &str) -> Vec<String> {
        let repo_path = Path::new(repo_path);
        self.deleted_dirs
            .iter()
            .map(|p| to_relative_path(p, repo_path))
            .collect::<Vec<_>>()
    }

    pub fn to_kuzu_queries(&self, repo_path: &str) -> ReindexingKuzuQueries {
        let deleted_files = self.get_deleted_files_rel_paths(repo_path);
        let deleted_dirs = self.get_deleted_dirs_rel_paths(repo_path);
        let changed_files = self.get_changed_files_rel_paths(repo_path);
        let changed_dirs = self.get_changed_dirs_rel_paths(repo_path);

        // Delete definitions + files
        let deleted_files_str = deleted_files
            .iter()
            .map(|path| format!("'{path}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let delete_definitions_query = format!(
            "MATCH (n:DefinitionNode) WHERE n.primary_file_path IN [{deleted_files_str}] DETACH DELETE n"
        );
        let delete_files_query = format!(
            "MATCH (n:FileNode) WHERE n.path IN [{deleted_files_str}] DETACH DELETE n"
        );

        // Delete dirs
        let deleted_dirs_str = deleted_dirs
            .iter()
            .map(|path| format!("'{path}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let delete_dirs_query = format!(
            "MATCH (n:DirectoryNode) WHERE n.path IN [{deleted_dirs_str}] DETACH DELETE n"
        );

        // Get definition nodes
        let changed_files_str = changed_files
            .iter()
            .map(|path| format!("'{path}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let get_definition_nodes_query = format!(
            "MATCH (n:DefinitionNode) WHERE n.primary_file_path IN [{changed_files_str}] RETURN n"
        );

        // Get file nodes
        let get_file_nodes_query = format!(
            "MATCH (n:FileNode) WHERE n.path IN [{changed_files_str}] RETURN n"
        );

        // Get directory nodes
        let changed_dirs_str = changed_dirs
            .iter()
            .map(|path| format!("'{path}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let get_directory_nodes_query = format!(
            "MATCH (n:DirectoryNode) WHERE n.path IN [{changed_dirs_str}] RETURN n"
        );

        ReindexingKuzuQueries {
            get_definition_nodes_query,
            get_file_nodes_query,
            get_directory_nodes_query,
            delete_definitions_query,
            delete_files_query,
            delete_dirs_query,
        }
    }
}


