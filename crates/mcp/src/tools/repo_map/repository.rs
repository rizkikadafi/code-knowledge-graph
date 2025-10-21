use std::collections::HashSet;
use std::path::Path;
use std::pin::Pin;
use std::future::Future;

use server_common::file_provider::RepositoryFileProvider;

/// Collects files and directories from the given relative paths using the file provider.
/// Returns (relative_file_paths, relative_directory_paths).
pub async fn collect_paths_ignore(
    file_provider: &dyn RepositoryFileProvider,
    relative_paths: &[String],
    dir_depth: u64,
) -> Result<(Vec<String>, Vec<String>), rmcp::ErrorData> {
    let dir_depth = dir_depth.min(3);
    let mut files_rel: Vec<String> = Vec::new();
    let mut directories_rel_set: HashSet<String> = HashSet::new();
    let mut seen_files_rel: HashSet<String> = HashSet::new();
    let mut has_dir_input = false;

    for rel in relative_paths {
        // Normalize path: trim slashes and convert "." to empty string
        let rel = rel.trim_start_matches('/');
        let rel = if rel == "." { "" } else { rel };

        // Check if path exists and is file or directory
        let exists = file_provider.exists(rel).await.unwrap_or(false);
        if !exists {
            log::info!("Skipping path: {} (does not exist)", rel);
            continue;
        }

        // Try to list as directory - if it fails, treat as file
        match file_provider.list_directory(rel).await {
            Ok(_) => {
                // It's a directory
                has_dir_input = true;
                collect_directory_recursive(
                    file_provider,
                    rel,
                    dir_depth,
                    0,
                    &mut files_rel,
                    &mut directories_rel_set,
                    &mut seen_files_rel,
                )
                .await?;
            }
            Err(_) => {
                // It's a file
                if seen_files_rel.insert(rel.to_string()) {
                    files_rel.push(rel.to_string());
                }

                // Add parent directory
                if let Some(parent) = Path::new(rel).parent() {
                    let parent_str = parent.to_string_lossy().to_string();
                    if !parent_str.is_empty() {
                        directories_rel_set.insert(parent_str);
                    }
                }
            }
        }
    }

    // Build directory list from files respecting depth rules.
    // - If any directory was provided as input, include ancestors up to dir_depth.
    // - If only files were provided, include immediate parent directories only.
    for file_rel in &files_rel {
        let parent = match Path::new(file_rel).parent() {
            Some(p) => p,
            None => continue,
        };

        if has_dir_input {
            // include ancestors up to dir_depth using OS path operations
            let mut acc = std::path::PathBuf::new();
            let mut count = 0usize;
            for comp in parent.components() {
                acc.push(comp.as_os_str());
                count += 1;
                directories_rel_set.insert(acc.to_string_lossy().to_string());
                if count >= dir_depth as usize {
                    break;
                }
            }
        } else {
            // only immediate parent if within depth
            let depth = parent.components().count();
            if depth <= dir_depth as usize {
                directories_rel_set.insert(parent.to_string_lossy().to_string());
            }
        }
    }

    let mut directories_rel: Vec<String> = directories_rel_set.into_iter().collect();
    directories_rel.sort();
    Ok((files_rel, directories_rel))
}

/// Recursively collect files and directories from a directory path
fn collect_directory_recursive<'a>(
    file_provider: &'a dyn RepositoryFileProvider,
    dir_path: &'a str,
    max_depth: u64,
    current_depth: u64,
    files_rel: &'a mut Vec<String>,
    directories_rel_set: &'a mut HashSet<String>,
    seen_files_rel: &'a mut HashSet<String>,
) -> Pin<Box<dyn Future<Output = Result<(), rmcp::ErrorData>> + Send + 'a>> {
    Box::pin(async move {
        // Add current directory if within depth bounds
        if current_depth > 0 && current_depth <= max_depth {
            directories_rel_set.insert(dir_path.to_string());
        }

        // Don't recurse beyond max_depth + 1 (to get files in deepest directories)
        if current_depth > max_depth {
            return Ok(());
        }

        let entries = file_provider
            .list_directory(dir_path)
            .await
            .map_err(|e| {
                rmcp::ErrorData::new(
                    rmcp::model::ErrorCode::INTERNAL_ERROR,
                    format!("Failed to list directory {}: {}", dir_path, e),
                    None,
                )
            })?;

        for entry in entries {
            // Skip hidden files and directories (starting with .)
            if entry.name.starts_with('.') {
                continue;
            }

            if entry.is_dir {
                // Recurse into subdirectory
                collect_directory_recursive(
                    file_provider,
                    &entry.path,
                    max_depth,
                    current_depth + 1,
                    files_rel,
                    directories_rel_set,
                    seen_files_rel,
                )
                .await?;
            } else {
                // Add file
                if seen_files_rel.insert(entry.path.clone()) {
                    files_rel.push(entry.path);
                }
            }
        }

        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use server_common::file_provider::LocalFileProvider;
    use std::fs;
    use tempfile::TempDir;

    fn setup_tree() -> (TempDir, std::path::PathBuf) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        // dirs
        fs::create_dir_all(root.join("app/models")).unwrap();
        fs::create_dir_all(root.join("lib")).unwrap();
        fs::create_dir_all(root.join(".git/hooks")).unwrap();
        // files
        fs::write(root.join("main.ts"), "console.log('main');").unwrap();
        fs::write(root.join("app/app.ts"), "export {};").unwrap();
        fs::write(root.join("app/models/user.ts"), "export class User {}").unwrap();
        fs::write(root.join("lib/util.ts"), "export const util = () => {};").unwrap();
        (tmp, root)
    }

    #[tokio::test]
    async fn test_collect_paths_ignore_depth_one_lists_only_first_level_dirs() {
        let (_tmp, root) = setup_tree();
        let provider = LocalFileProvider::new(root.clone());
        let (files, dirs) = collect_paths_ignore(&provider, &[".".to_string()], 1)
            .await
            .unwrap();
        let dir_set: std::collections::HashSet<_> = dirs.iter().cloned().collect();
        assert!(dir_set.contains("app"));
        assert!(dir_set.contains("lib"));
        assert!(!dir_set.contains("app/models"));
        // files should include depth 0 and depth 1 files, but not deeper
        let files_set: std::collections::HashSet<_> = files.iter().cloned().collect();
        assert!(files_set.contains("main.ts"));
        assert!(files_set.contains("app/app.ts"));
        // app/models/user.ts is depth=2 and should be excluded at depth=1
        assert!(!files_set.contains("app/models/user.ts"));
    }

    #[tokio::test]
    async fn test_collect_paths_ignore_depth_two_includes_nested_dirs() {
        let (_tmp, root) = setup_tree();
        let provider = LocalFileProvider::new(root.clone());
        let (_files, dirs) = collect_paths_ignore(&provider, &[".".to_string()], 2)
            .await
            .unwrap();
        let dir_set: std::collections::HashSet<_> = dirs.iter().cloned().collect();
        assert!(dir_set.contains("app"));
        assert!(dir_set.contains("lib"));
        assert!(dir_set.contains("app/models"));
    }

    #[tokio::test]
    async fn test_collect_paths_ignore_file_input_includes_parent_dir() {
        let (_tmp, root) = setup_tree();
        let provider = LocalFileProvider::new(root.clone());
        let rel = vec!["app/models/user.ts".to_string()];
        let (files, dirs) = collect_paths_ignore(&provider, &rel, 2).await.unwrap();
        assert!(dirs.contains(&"app/models".to_string()));
        assert!(files.iter().any(|f| f == "app/models/user.ts"));
    }

    #[tokio::test]
    async fn test_collect_paths_ignore_skips_hidden_git() {
        let (_tmp, root) = setup_tree();
        let provider = LocalFileProvider::new(root.clone());
        let (_files, dirs) = collect_paths_ignore(&provider, &[".".to_string()], 2)
            .await
            .unwrap();
        assert!(!dirs.iter().any(|d| d.starts_with(".git")));
    }
}
