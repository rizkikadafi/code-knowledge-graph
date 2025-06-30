#[cfg(test)]
mod tests {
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
        // let start_path: &Path = Path::new("../../../gdk/gitlab");
        let start_path: &Path = Path::new("../../fixtures/test-repo");
        let absolute_path = start_path.canonicalize().unwrap();
        println!("Processing repository at: {}", absolute_path.to_string_lossy());

        let start = Instant::now();
        // let repo = CoreGitaliskRepository::new(absolute_path.to_string_lossy().to_string(), "".to_string());
        let repo = CoreGitaliskRepository::new(absolute_path.to_string_lossy().to_string(), "".to_string());

        let files = repo.get_repo_files(IterFileOptions {
            include_ignored: false,
            include_hidden: false,
        });
        
        if let Ok(files) = files {
            let elapsed = start.elapsed();
            println!("Time taken for collection: {:?}", elapsed);
            println!("Number of files: {}", files.len());

            let tree_start = Instant::now();
            let tree = build_tree(&files);
            println!("Time taken for tree building: {:?}", tree_start.elapsed());
            
            // println!("\nFile Tree Structure:");
            print_tree(&tree, tree.root().id(), 0);
        }
    }
}