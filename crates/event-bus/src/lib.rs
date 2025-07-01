use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::sync::broadcast::{self, Sender};
use ts_rs::TS;

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../http-server/bindings/api.ts")]
#[serde(tag = "type", content = "payload")]
pub enum GkgEvent {
    WorkspaceIndexing(WorkspaceIndexingEvent),
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../http-server/bindings/api.ts")]
#[serde(tag = "status")]
pub enum WorkspaceIndexingEvent {
    Started(WorkspaceIndexingStarted),
    Project(ProjectIndexingEvent),
    Completed(WorkspaceIndexingCompleted),
    Failed(WorkspaceIndexingFailed),
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../http-server/bindings/api.ts")]
pub struct WorkspaceIndexingStarted {
    pub workspace_folder_path: String,
    pub projects_to_process: usize,
    pub started_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../http-server/bindings/api.ts")]
#[serde(tag = "status")]
pub enum ProjectIndexingEvent {
    Started(ProjectIndexingStarted),
    Completed(ProjectIndexingCompleted),
    Failed(ProjectIndexingFailed),
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../http-server/bindings/api.ts")]
pub struct ProjectIndexingStarted {
    pub project_path: String,
    pub started_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../http-server/bindings/api.ts")]
pub struct ProjectIndexingCompleted {
    pub project_path: String,
    pub completed_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../http-server/bindings/api.ts")]
pub struct ProjectIndexingFailed {
    pub project_path: String,
    pub error: String,
    pub failed_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../http-server/bindings/api.ts")]
pub struct WorkspaceIndexingCompleted {
    pub workspace_folder_path: String,
    pub completed_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[ts(export, export_to = "../../http-server/bindings/api.ts")]
pub struct WorkspaceIndexingFailed {
    pub workspace_folder_path: String,
    pub error: String,
    pub failed_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct EventBus {
    sender: Sender<GkgEvent>,
}

impl EventBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(1024);
        Self { sender }
    }

    pub fn send(&self, event: &GkgEvent) {
        if self.sender.send(event.clone()).is_err() {
            // This can happen if there are no receivers.
            // In our case, this is fine, we can just ignore the error.
            tracing::info!("No receivers for event bus, ignoring event: {:?}", &event);
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<GkgEvent> {
        self.sender.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}
