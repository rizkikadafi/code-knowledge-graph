use std::collections::HashMap;
use std::path::{Path, PathBuf};
use notify::EventKind;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum ChangeType {
    Create,
    Modify,
    Remove,
}

impl From<EventKind> for ChangeType {
    fn from(kind: EventKind) -> Self {
        match kind {
            EventKind::Create(_) => ChangeType::Create,
            EventKind::Modify(_) => ChangeType::Modify,
            EventKind::Remove(_) => ChangeType::Remove,
            _ => ChangeType::Modify, // Default case for other event types
        }
    }
}

#[derive(Debug)]
pub struct Node {
    path: PathBuf,
    change: ChangeType,
    children: HashMap<String, Node>,
}

impl Node {
    fn new(path: PathBuf, change: ChangeType) -> Self {
        Self {
            path,
            change,
            children: HashMap::new(),
        }
    }

    fn apply_change(&mut self, components: &[String], change: ChangeType) {
        if components.is_empty() {
            self.change = change;
            return;
        }

        let component = &components[0];
        let remaining = &components[1..];

        let child = self.children
            .entry(component.clone())
            .or_insert_with(|| {
                let mut child_path = self.path.clone();
                child_path.push(component);
                Node::new(child_path, change.clone())
            });

        child.apply_change(remaining, change);
    }

    fn write_tree(&self, f: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result {
        let indent = "  ".repeat(depth);
        let name = self.path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned());
            
        writeln!(f, "{}{}  ({:?})", indent, name, self.change)?;
        
        let mut children: Vec<_> = self.children.values().collect();
        children.sort_by(|a, b| a.path.file_name().cmp(&b.path.file_name()));
        
        for child in children {
            child.write_tree(f, depth + 1)?;
        }
        Ok(())
    }
}

impl fmt::Display for DiffTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.root {
            Some(root) => root.write_tree(f, 0),
            None => writeln!(f, "<empty tree>"),
        }
    }
}

#[derive(Debug, Default)]
pub struct DiffTree {
    root: Option<Node>,
}

impl DiffTree {
    pub fn new() -> Self {
        Self { root: None }
    }

    pub fn build(changes: &[(PathBuf, ChangeType)]) -> Self {
        let mut tree = Self::new();
        for (path, change) in changes {
            tree.apply_change(path, change.clone());
        }
        tree
    }

    pub fn apply_change(&mut self, path: &Path, change: ChangeType) {
        let components: Vec<String> = path
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();

        if components.is_empty() {
            return;
        }

        if self.root.is_none() {
            let root_path = PathBuf::from(&components[0]);
            self.root = Some(Node::new(root_path, change.clone()));
        }

        if let Some(root) = &mut self.root {
            root.apply_change(&components[1..], change);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::EventKind;

    fn create_change(path: &str, kind: EventKind) -> (PathBuf, ChangeType) {
        (PathBuf::from(path), kind.into())
    }

    #[test]
    fn test_simple_file_creation() {
        let changes = vec![
            create_change("src/main.rs", EventKind::Create(notify::event::CreateKind::File)),
        ];

        let tree = DiffTree::build(&changes);
        let root = tree.root.unwrap();
        
        assert_eq!(root.path, PathBuf::from("src"));
        assert_eq!(root.children.len(), 1);
        
        let main_file = root.children.get("main.rs").unwrap();
        assert_eq!(main_file.change, ChangeType::Create);
        assert_eq!(main_file.children.len(), 0);
    }

    #[test]
    fn test_file_modification_sequence() {
        let changes = vec![
            create_change("src/lib.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/lib.rs", EventKind::Modify(notify::event::ModifyKind::Data(notify::event::DataChange::Any))),
            create_change("src/lib.rs", EventKind::Modify(notify::event::ModifyKind::Data(notify::event::DataChange::Any))),
        ];

        let tree = DiffTree::build(&changes);
        let root = tree.root.unwrap();
        
        let lib_file = root.children.get("lib.rs").unwrap();
        assert_eq!(lib_file.change, ChangeType::Modify);
    }

    #[test]
    fn test_nested_directory_operations() {
        let changes = vec![
            create_change("src/models/user.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/models/post.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/models/user.rs", EventKind::Modify(notify::event::ModifyKind::Data(notify::event::DataChange::Any))),
        ];

        let tree = DiffTree::build(&changes);
        let root = tree.root.unwrap();
        
        let models = root.children.get("models").unwrap();
        assert_eq!(models.children.len(), 2);
        
        let user_file = models.children.get("user.rs").unwrap();
        assert_eq!(user_file.change, ChangeType::Modify);
        
        let post_file = models.children.get("post.rs").unwrap();
        assert_eq!(post_file.change, ChangeType::Create);
    }

    #[test]
    fn test_file_removal() {
        let changes = vec![
            create_change("src/old.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/new.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/old.rs", EventKind::Remove(notify::event::RemoveKind::File)),
        ];

        let tree = DiffTree::build(&changes);
        let root = tree.root.unwrap();
        
        assert_eq!(root.children.len(), 2);
        assert_eq!(root.children.get("old.rs").unwrap().change, ChangeType::Remove);
        assert_eq!(root.children.get("new.rs").unwrap().change, ChangeType::Create);
    }

    #[test]
    fn test_tree_display() {
        let changes = vec![
            create_change("src/models/user.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/models/post.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/main.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/models/user.rs", EventKind::Modify(notify::event::ModifyKind::Data(notify::event::DataChange::Any))),
            create_change("src/models/comment.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/models/post.rs", EventKind::Remove(notify::event::RemoveKind::File)),
        ];

        let tree = DiffTree::build(&changes);
        println!("Tree structure:\n{}", tree);
        
        // The output will look like:
        // src
        //   main.rs  (Create)
        //   models
        //     comment.rs  (Create)
        //     post.rs  (Remove)
        //     user.rs  (Modify)
    }

    #[test]
    fn test_simple_move() {
        let changes = vec![
            create_change("src/file.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/file.rs", EventKind::Remove(notify::event::RemoveKind::File)),
            create_change("lib/file.rs", EventKind::Create(notify::event::CreateKind::File)),
        ];

        let tree = DiffTree::build(&changes);
        println!("Simple move:\n{}", tree);
        
        // Verify both paths exist in tree
        let root = tree.root.unwrap();
        assert!(root.children.contains_key("src"));
        assert!(root.children.contains_key("lib"));
        
        // Verify final states
        assert_eq!(root.children.get("src").unwrap().children.get("file.rs").unwrap().change, ChangeType::Remove);
        assert_eq!(root.children.get("lib").unwrap().children.get("file.rs").unwrap().change, ChangeType::Create);
    }

    #[test]
    fn test_root_directory_move() {
        let changes = vec![
            create_change("old_root/src/main.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("old_root/src/lib.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("old_root/src/main.rs", EventKind::Remove(notify::event::RemoveKind::File)),
            create_change("old_root/src/lib.rs", EventKind::Remove(notify::event::RemoveKind::File)),
            create_change("new_root/src/main.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("new_root/src/lib.rs", EventKind::Create(notify::event::CreateKind::File)),
        ];

        let tree = DiffTree::build(&changes);
        println!("Root directory move:\n{}", tree);
        
        let root = tree.root.unwrap();
        
        // Verify both old and new roots exist
        assert!(root.children.contains_key("old_root"));
        assert!(root.children.contains_key("new_root"));
        
        // Check old root structure
        let old_root = root.children.get("old_root").unwrap();
        let old_src = old_root.children.get("src").unwrap();
        assert_eq!(old_src.children.get("main.rs").unwrap().change, ChangeType::Remove);
        assert_eq!(old_src.children.get("lib.rs").unwrap().change, ChangeType::Remove);
        
        // Check new root structure
        let new_root = root.children.get("new_root").unwrap();
        let new_src = new_root.children.get("src").unwrap();
        assert_eq!(new_src.children.get("main.rs").unwrap().change, ChangeType::Create);
        assert_eq!(new_src.children.get("lib.rs").unwrap().change, ChangeType::Create);
    }

    #[test]
    fn test_nested_directory_move() {
        let changes = vec![
            // Create initial structure
            create_change("app/models/user.rb", EventKind::Create(notify::event::CreateKind::File)),
            create_change("app/models/post.rb", EventKind::Create(notify::event::CreateKind::File)),
            // Move models directory to lib
            create_change("app/models/user.rb", EventKind::Remove(notify::event::RemoveKind::File)),
            create_change("app/models/post.rb", EventKind::Remove(notify::event::RemoveKind::File)),
            create_change("lib/models/user.rb", EventKind::Create(notify::event::CreateKind::File)),
            create_change("lib/models/post.rb", EventKind::Create(notify::event::CreateKind::File)),
        ];

        let tree = DiffTree::build(&changes);
        println!("Nested directory move:\n{}", tree);
        
        let root = tree.root.unwrap();
        
        // Verify app/models shows as removed
        let app = root.children.get("app").unwrap();
        let app_models = app.children.get("models").unwrap();
        assert_eq!(app_models.children.get("user.rb").unwrap().change, ChangeType::Remove);
        assert_eq!(app_models.children.get("post.rb").unwrap().change, ChangeType::Remove);
        
        // Verify lib/models shows as created
        let lib = root.children.get("lib").unwrap();
        let lib_models = lib.children.get("models").unwrap();
        assert_eq!(lib_models.children.get("user.rb").unwrap().change, ChangeType::Create);
        assert_eq!(lib_models.children.get("post.rb").unwrap().change, ChangeType::Create);
    }

    #[test]
    fn test_complex_root_restructure() {
        let changes = vec![
            // Initial structure in src/
            create_change("src/api/endpoints.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/api/models.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("src/api/tests.rs", EventKind::Create(notify::event::CreateKind::File)),
            
            // Move to new structure: api/src/
            create_change("src/api/endpoints.rs", EventKind::Remove(notify::event::RemoveKind::File)),
            create_change("src/api/models.rs", EventKind::Remove(notify::event::RemoveKind::File)),
            create_change("src/api/tests.rs", EventKind::Remove(notify::event::RemoveKind::File)),
            
            create_change("api/src/endpoints.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("api/src/models.rs", EventKind::Create(notify::event::CreateKind::File)),
            create_change("api/src/tests.rs", EventKind::Create(notify::event::CreateKind::File)),
            
            // Additional changes in new location
            create_change("api/src/models.rs", EventKind::Modify(notify::event::ModifyKind::Data(notify::event::DataChange::Any))),
            create_change("api/src/handlers.rs", EventKind::Create(notify::event::CreateKind::File)),
        ];

        let tree = DiffTree::build(&changes);
        println!("Complex root restructure:\n{}", tree);
        
        let root = tree.root.unwrap();
        
        // Check old structure is marked as removed
        let src = root.children.get("src").unwrap();
        let src_api = src.children.get("api").unwrap();
        assert_eq!(src_api.children.get("endpoints.rs").unwrap().change, ChangeType::Remove);
        assert_eq!(src_api.children.get("models.rs").unwrap().change, ChangeType::Remove);
        assert_eq!(src_api.children.get("tests.rs").unwrap().change, ChangeType::Remove);
        
        // Check new structure has correct final states
        let api = root.children.get("api").unwrap();
        let api_src = api.children.get("src").unwrap();
        assert_eq!(api_src.children.get("endpoints.rs").unwrap().change, ChangeType::Create);
        assert_eq!(api_src.children.get("models.rs").unwrap().change, ChangeType::Modify);
        assert_eq!(api_src.children.get("tests.rs").unwrap().change, ChangeType::Create);
        assert_eq!(api_src.children.get("handlers.rs").unwrap().change, ChangeType::Create);
    }

    fn test_local_tree_print(){
        
    }
}
