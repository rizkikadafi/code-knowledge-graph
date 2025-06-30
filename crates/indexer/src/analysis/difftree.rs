use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use crate::project::source::GitaliskFileSource;
use crate::indexer::{IndexingConfig, RepositoryIndexer};


/// Helper function to create a temporary git repository by copying existing fixture files
fn create_test_repository() -> TempDir {
    let temp_dir = TempDir::new().expect("Failed to create temp directory");
    let repo_path = temp_dir.path();

    // Create .git directory to make it look like a git repo
    fs::create_dir_all(repo_path.join(".git")).expect("Failed to create .git directory");
    fs::write(
        repo_path.join(".git/config"),
        "[core]\n    repositoryformatversion = 0\n",
    )
    .expect("Failed to write git config");

    // Copy fixture files from the existing fixtures directory
    let fixtures_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("fixtures/test-repo");

    copy_dir_all(&fixtures_path, repo_path).expect("Failed to copy fixture files");

    temp_dir
}

/// Recursively copy a directory and all its contents
fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    if !dst.exists() {
        fs::create_dir_all(dst)?;
    }

    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if src_path.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::project::source::FileSource;

    use super::*;
    use ego_tree::Tree;
    use gitalisk_core::{CoreGitaliskRepository, repository::gitalisk_repository::IterFileOptions};
    use std::path::Path;
    use std::time::Instant;
    use std::collections::HashMap;

    #[derive(Debug)]
    struct TreeNode {
        name: String,
        is_dir: bool,
    }

    fn build_tree(files: &[gitalisk_core::repository::gitalisk_repository::FileInfo]) -> Tree<TreeNode> {
        let mut tree = Tree::new(TreeNode {
            name: String::from("root"),
            is_dir: true,
        });

        // Keep track of created directory nodes
        let mut dir_nodes = HashMap::new();
        dir_nodes.insert("".to_string(), tree.root().id());

        for file in files {
            let path = file.path();
            let mut current_path = String::new();
            let components: Vec<_> = path.components().map(|c| c.as_os_str().to_string_lossy()).collect();

            // Create or get nodes for each directory in the path
            for (i, component) in components.iter().enumerate() {
                let is_last = i == components.len() - 1;
                if !current_path.is_empty() {
                    current_path.push('/');
                }
                current_path.push_str(component);

                if let Some(&parent_id) = dir_nodes.get(&if i == 0 { "".to_string() } else { components[..i].join("/") }) {
                    if !dir_nodes.contains_key(&current_path) {
                        let node_id = tree.get_mut(parent_id).unwrap().append(TreeNode {
                            name: component.to_string(),
                            is_dir: !is_last,
                        }).id();

                        if !is_last {
                            dir_nodes.insert(current_path.clone(), node_id);
                        }
                    }
                }
            }
        }

        tree
    }

    fn print_tree(tree: &Tree<TreeNode>, node_id: ego_tree::NodeId, depth: usize) {
        let node = tree.get(node_id).unwrap();
        let prefix = "  ".repeat(depth);
        let marker = if node.value().is_dir { "📁" } else { "📄" };
        println!("{}{} {}", prefix, marker, node.value().name);

        for child in node.children() {
            print_tree(tree, child.id(), depth + 1);
        }
    }


    #[test]
    fn test_local_tree_print() {
        let temp_repo = create_test_repository();
        let repo_path = temp_repo.path().to_str().unwrap();
    
        // Create a gitalisk repository wrapper
        let gitalisk_repo = CoreGitaliskRepository::new(repo_path.to_string(), repo_path.to_string());

        let indexing_config = IndexingConfig {
            worker_threads: 1,
            max_file_size: 5_000_000,
            respect_gitignore: false,
        };
    
        // Create our RepositoryIndexer wrapper
        let files = GitaliskFileSource::new(gitalisk_repo).get_files(&indexing_config);

        // strip repo path from files
        let files = files.map(|mut files| {
            for file in &mut files {
                file.path = file.path.strip_prefix(repo_path).unwrap().to_path_buf();
            }
            files
        });

        if let Ok(files) = files {
            let tree = build_tree(&files);
            print_tree(&tree, tree.root().id(), 0);
            for file in files {
                println!("{}", file.path.display());
            }
        }

    }
}