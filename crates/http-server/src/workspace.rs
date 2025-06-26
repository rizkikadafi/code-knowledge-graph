use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct Workspace {
    pub path: String,
    pub indexing: bool,
}

pub struct WorkspaceManager {
    pub workspaces: Mutex<HashMap<String, Workspace>>,
}

impl WorkspaceManager {
    fn new() -> Self {
        Self {
            workspaces: Mutex::new(HashMap::new()),
        }
    }

    pub fn get_or_create(&self, path: &str) -> Workspace {
        let mut workspaces = self.workspaces.lock().unwrap();
        workspaces
            .entry(path.to_string())
            .or_insert_with(|| Workspace {
                path: path.to_string(),
                indexing: false,
            })
            .clone()
    }

    pub fn remove(&self, path: &str) -> Option<Workspace> {
        self.workspaces.lock().unwrap().remove(path)
    }
}

pub static WORKSPACE_MANAGER: Lazy<WorkspaceManager> = Lazy::new(WorkspaceManager::new);
