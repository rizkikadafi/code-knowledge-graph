use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

#[derive(Debug)]
pub struct IndexingJob {
    pub progress_tx: broadcast::Sender<String>,
    pub handle: JoinHandle<()>,
}

#[derive(Debug)]
pub struct Workspace {
    pub path: String,
    pub indexing_job: Option<IndexingJob>,
}

pub struct WorkspaceManager {
    pub workspaces: Mutex<HashMap<String, Arc<Mutex<Workspace>>>>,
}

impl WorkspaceManager {
    fn new() -> Self {
        Self {
            workspaces: Mutex::new(HashMap::new()),
        }
    }

    pub fn get_or_create(&self, path: &str) -> Arc<Mutex<Workspace>> {
        let mut workspaces = self.workspaces.lock().unwrap();
        workspaces
            .entry(path.to_string())
            .or_insert_with(|| {
                Arc::new(Mutex::new(Workspace {
                    path: path.to_string(),
                    indexing_job: None,
                }))
            })
            .clone()
    }

    pub fn remove(&self, path: &str) -> Option<Arc<Mutex<Workspace>>> {
        self.workspaces.lock().unwrap().remove(path)
    }
}

pub static WORKSPACE_MANAGER: Lazy<WorkspaceManager> = Lazy::new(WorkspaceManager::new);
