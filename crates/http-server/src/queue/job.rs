use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
#[derive(Default)]
pub enum JobPriority {
    Low = 0,
    #[default]
    Normal = 1,
    High = 2,
}


#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
#[serde(tag = "type", content = "data")]
pub enum Job {
    IndexWorkspaceFolder {
        workspace_folder_path: String,
        priority: JobPriority,
    },
}

impl Job {
    pub fn workspace_path(&self) -> &str {
        match self {
            Job::IndexWorkspaceFolder {
                workspace_folder_path,
                ..
            } => workspace_folder_path,
        }
    }

    pub fn priority(&self) -> JobPriority {
        match self {
            Job::IndexWorkspaceFolder { priority, .. } => priority.clone(),
        }
    }

    pub fn job_type(&self) -> &'static str {
        match self {
            Job::IndexWorkspaceFolder { .. } => "IndexWorkspaceFolder",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct JobInfo {
    pub id: String,
    pub job: Job,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub status: JobStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub enum JobStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}
