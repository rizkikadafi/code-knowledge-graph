use crate::schema::types::{ColumnDefinition, NodeFieldAccess, NodeTable, RelationshipKind, RelationshipTable};
use serde::{Deserialize, Serialize};

// GitLab Node Types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabProject {
    pub id: u32,
    pub name: Option<String>,
    pub full_path: Option<String>,
    pub description: Option<String>,
    pub visibility_level: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub namespace_id: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabUser {
    pub id: u32,
    pub username: Option<String>,
    pub name: Option<String>,
    pub state: Option<String>,
    pub email: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabIssue {
    pub id: u32,
    pub iid: u32,
    pub title: Option<String>,
    pub state_id: String,
    pub project_id: u32,
    pub project_full_path: Option<String>,
    pub author_id: Option<u32>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub closed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabMergeRequest {
    pub id: u32,
    pub iid: u32,
    pub title: Option<String>,
    pub state_id: String,
    pub target_project_id: u32,
    pub project_full_path: Option<String>,
    pub source_project_id: Option<u32>,
    pub author_id: Option<u32>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub merged_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabEpic {
    pub id: u32,
    pub iid: u32,
    pub title: Option<String>,
    pub state_id: String,
    pub group_id: u32,
    pub group_full_path: Option<String>,
    pub author_id: Option<u32>,
    pub assignee_id: Option<u32>,
    pub confidential: bool,
    pub color: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub closed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabMilestone {
    pub id: u32,
    pub project_id: u32,
    pub title: String,
    pub description: String,
    pub state: String, // active, closed
    pub created_at: String,
    pub updated_at: String,
    pub due_date: Option<String>,
    pub start_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabGroup {
    pub group_id: u32,
    pub full_path: Option<String>,
    pub parent_id: Option<u32>,
    pub root_namespace_id: u32,
    pub name: Option<String>,
    pub visibility_level: Option<String>,
    pub description: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

// Implement NodeFieldAccess for each type
impl NodeFieldAccess for GitLabProject {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "name" => self.name.clone(),
            "full_path" => self.full_path.clone(),
            "description" => self.description.clone(),
            "visibility_level" => self.visibility_level.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "namespace_id" => Some(self.namespace_id),
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabUser {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "username" => self.username.clone(),
            "name" => self.name.clone(),
            "state" => self.state.clone(),
            "email" => self.email.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabIssue {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => self.title.clone(),
            "state_id" => Some(self.state_id.clone()),
            "project_full_path" => self.project_full_path.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "closed_at" => self.closed_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "iid" => Some(self.iid),
            "project_id" => Some(self.project_id),
            "author_id" => self.author_id,
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabMergeRequest {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => self.title.clone(),
            "state_id" => Some(self.state_id.clone()),
            "project_full_path" => self.project_full_path.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "merged_at" => self.merged_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "iid" => Some(self.iid),
            "target_project_id" => Some(self.target_project_id),
            "source_project_id" => self.source_project_id,
            "author_id" => self.author_id,
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabEpic {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => self.title.clone(),
            "state_id" => Some(self.state_id.clone()),
            "group_full_path" => self.group_full_path.clone(),
            "color" => self.color.clone(),
            "start_date" => self.start_date.clone(),
            "end_date" => self.end_date.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "closed_at" => self.closed_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "iid" => Some(self.iid),
            "group_id" => Some(self.group_id),
            "author_id" => self.author_id,
            "assignee_id" => self.assignee_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "confidential" => Some(if self.confidential { 1 } else { 0 }),
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabMilestone {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => Some(self.title.clone()),
            "description" => Some(self.description.clone()),
            "state" => Some(self.state.clone()),
            "created_at" => Some(self.created_at.clone()),
            "updated_at" => Some(self.updated_at.clone()),
            "due_date" => self.due_date.clone(),
            "start_date" => self.start_date.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "project_id" => Some(self.project_id),
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabGroup {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "name" => self.name.clone(),
            "full_path" => self.full_path.clone(),
            "description" => self.description.clone(),
            "visibility_level" => self.visibility_level.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "group_id" => Some(self.group_id),
            "parent_id" => self.parent_id,
            "root_namespace_id" => Some(self.root_namespace_id),
            _ => None,
        }
    }
}

// Table definitions
pub static GITLAB_PROJECT_TABLE: NodeTable = NodeTable {
    name: "GitLabProject",
    parquet_filename: "projects.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("name"),
        ColumnDefinition::new("full_path"),
        ColumnDefinition::new("description"),
        ColumnDefinition::new("visibility_level"),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
        ColumnDefinition::new("namespace_id").uint32(),
    ],
};

pub static GITLAB_USER_TABLE: NodeTable = NodeTable {
    name: "GitLabUser",
    parquet_filename: "users.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("username"),
        ColumnDefinition::new("name"),
        ColumnDefinition::new("state"),
        ColumnDefinition::new("email"),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
    ],
};

pub static GITLAB_ISSUE_TABLE: NodeTable = NodeTable {
    name: "GitLabIssue",
    parquet_filename: "issues.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("iid").uint32(),
        ColumnDefinition::new("title"),
        ColumnDefinition::new("state_id"),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("project_full_path"),
        ColumnDefinition::new("author_id").uint32().nullable(),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
        ColumnDefinition::new("closed_at").nullable(),
    ],
};

pub static GITLAB_MERGE_REQUEST_TABLE: NodeTable = NodeTable {
    name: "GitLabMergeRequest",
    parquet_filename: "merge_requests.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("iid").uint32(),
        ColumnDefinition::new("title"),
        ColumnDefinition::new("state_id"),
        ColumnDefinition::new("target_project_id").uint32(),
        ColumnDefinition::new("project_full_path"),
        ColumnDefinition::new("source_project_id").uint32().nullable(),
        ColumnDefinition::new("author_id").uint32().nullable(),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
        ColumnDefinition::new("merged_at").nullable(),
    ],
};

pub static GITLAB_EPIC_TABLE: NodeTable = NodeTable {
    name: "GitLabEpic",
    parquet_filename: "epics.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("iid").uint32(),
        ColumnDefinition::new("title"),
        ColumnDefinition::new("state_id"),
        ColumnDefinition::new("group_id").uint32(),
        ColumnDefinition::new("group_full_path"),
        ColumnDefinition::new("author_id").uint32().nullable(),
        ColumnDefinition::new("assignee_id").uint32().nullable(),
        ColumnDefinition::new("confidential").uint8(),
        ColumnDefinition::new("color"),
        ColumnDefinition::new("start_date"),
        ColumnDefinition::new("end_date"),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
        ColumnDefinition::new("closed_at").nullable(),
    ],
};

pub static GITLAB_MILESTONE_TABLE: NodeTable = NodeTable {
    name: "GitLabMilestone",
    parquet_filename: "milestones.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("title"),
        ColumnDefinition::new("description"),
        ColumnDefinition::new("state"),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
        ColumnDefinition::new("due_date").nullable(),
        ColumnDefinition::new("start_date").nullable(),
    ],
};

pub static GITLAB_GROUP_TABLE: NodeTable = NodeTable {
    name: "GitLabGroup",
    parquet_filename: "groups.parquet",
    columns: &[
        ColumnDefinition::new("group_id").uint32().primary_key(),
        ColumnDefinition::new("full_path"),
        ColumnDefinition::new("parent_id").uint32().nullable(),
        ColumnDefinition::new("root_namespace_id").uint32(),
        ColumnDefinition::new("name"),
        ColumnDefinition::new("visibility_level"),
        ColumnDefinition::new("description"),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
    ],
};

// ====== Branch Node ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabBranch {
    pub id: u32,
    pub project_id: u32,
    pub project_full_path: Option<String>,
    pub name: String,
    pub head_sha: Option<String>,
}

impl NodeFieldAccess for GitLabBranch {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "name" => Some(self.name.clone()),
            "head_sha" => self.head_sha.clone(),
            "project_full_path" => self.project_full_path.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "project_id" => Some(self.project_id),
            _ => None,
        }
    }
}

pub static GITLAB_BRANCH_TABLE: NodeTable = NodeTable {
    name: "GitLabBranch",
    parquet_filename: "branches.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("project_full_path").nullable(),
        ColumnDefinition::new("name"),
        ColumnDefinition::new("head_sha").nullable(),
    ],
};

// ====== Description Nodes ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabIssueDescription {
    pub issue_id: u32,
    pub description: Option<String>,
    pub updated_at: String,
}

impl NodeFieldAccess for GitLabIssueDescription {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "description" => self.description.clone(),
            "updated_at" => Some(self.updated_at.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "issue_id" => Some(self.issue_id),
            _ => None,
        }
    }
}

pub static GITLAB_ISSUE_DESCRIPTION_TABLE: NodeTable = NodeTable {
    name: "GitLabIssueDescription",
    parquet_filename: "issue_descriptions.parquet",
    columns: &[
        ColumnDefinition::new("issue_id").uint32().primary_key(),
        ColumnDefinition::new("description").nullable(),
        ColumnDefinition::new("updated_at"),
    ],
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabMRDescription {
    pub merge_request_id: u32,
    pub description: Option<String>,
    pub updated_at: String,
}

impl NodeFieldAccess for GitLabMRDescription {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "description" => self.description.clone(),
            "updated_at" => Some(self.updated_at.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "merge_request_id" => Some(self.merge_request_id),
            _ => None,
        }
    }
}

pub static GITLAB_MR_DESCRIPTION_TABLE: NodeTable = NodeTable {
    name: "GitLabMRDescription",
    parquet_filename: "mr_descriptions.parquet",
    columns: &[
        ColumnDefinition::new("merge_request_id").uint32().primary_key(),
        ColumnDefinition::new("description").nullable(),
        ColumnDefinition::new("updated_at"),
    ],
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabEpicDescription {
    pub epic_id: u32,
    pub description: Option<String>,
    pub updated_at: String,
}

impl NodeFieldAccess for GitLabEpicDescription {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "description" => self.description.clone(),
            "updated_at" => Some(self.updated_at.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "epic_id" => Some(self.epic_id),
            _ => None,
        }
    }
}

pub static GITLAB_EPIC_DESCRIPTION_TABLE: NodeTable = NodeTable {
    name: "GitLabEpicDescription",
    parquet_filename: "epic_descriptions.parquet",
    columns: &[
        ColumnDefinition::new("epic_id").uint32().primary_key(),
        ColumnDefinition::new("description").nullable(),
        ColumnDefinition::new("updated_at"),
    ],
};

// ====== Note Nodes ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabIssueNote {
    pub id: u32,
    pub note: Option<String>,
    pub noteable_id: u32,
    pub author_id: Option<u32>,
    pub system: bool,
    pub internal: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl NodeFieldAccess for GitLabIssueNote {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "note" => self.note.clone(),
            "created_at" => Some(self.created_at.clone()),
            "updated_at" => Some(self.updated_at.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "noteable_id" => Some(self.noteable_id),
            "author_id" => self.author_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "system" => Some(if self.system { 1 } else { 0 }),
            "internal" => Some(if self.internal { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static GITLAB_ISSUE_NOTE_TABLE: NodeTable = NodeTable {
    name: "GitLabIssueNote",
    parquet_filename: "issue_notes.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("note").nullable(),
        ColumnDefinition::new("noteable_id").uint32(),
        ColumnDefinition::new("author_id").uint32().nullable(),
        ColumnDefinition::new("system").uint8(),
        ColumnDefinition::new("internal").uint8(),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
    ],
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabMRNote {
    pub id: u32,
    pub note: Option<String>,
    pub noteable_id: u32,
    pub author_id: Option<u32>,
    pub system: bool,
    pub internal: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl NodeFieldAccess for GitLabMRNote {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "note" => self.note.clone(),
            "created_at" => Some(self.created_at.clone()),
            "updated_at" => Some(self.updated_at.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "noteable_id" => Some(self.noteable_id),
            "author_id" => self.author_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "system" => Some(if self.system { 1 } else { 0 }),
            "internal" => Some(if self.internal { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static GITLAB_MR_NOTE_TABLE: NodeTable = NodeTable {
    name: "GitLabMRNote",
    parquet_filename: "mr_notes.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("note").nullable(),
        ColumnDefinition::new("noteable_id").uint32(),
        ColumnDefinition::new("author_id").uint32().nullable(),
        ColumnDefinition::new("system").uint8(),
        ColumnDefinition::new("internal").uint8(),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
    ],
};

// ====== CI Pipeline Node ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabCIPipeline {
    pub id: u32,
    pub partition_id: u32,
    pub project_id: u32,
    pub project_full_path: Option<String>,
    pub status: Option<String>,
    pub source: Option<String>,
    pub config_source: Option<String>,
    pub user_id: Option<u32>,
    pub ref_name: Option<String>,
    pub sha: Option<String>,
    pub before_sha: Option<String>,
    pub duration: Option<u32>,
    pub tag: Option<bool>,
    pub yaml_errors: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub iid: Option<u32>,
    pub merge_request_id: Option<u32>,
    pub pipeline_schedule_id: Option<u32>,
    pub metadata_name: Option<String>,
    pub auto_cancel_on_new_commit: Option<String>,
    pub auto_cancel_on_job_failure: Option<String>,
}

impl NodeFieldAccess for GitLabCIPipeline {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "status" => self.status.clone(),
            "source" => self.source.clone(),
            "config_source" => self.config_source.clone(),
            "ref" => self.ref_name.clone(),
            "sha" => self.sha.clone(),
            "before_sha" => self.before_sha.clone(),
            "yaml_errors" => self.yaml_errors.clone(),
            "started_at" => self.started_at.clone(),
            "finished_at" => self.finished_at.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "metadata_name" => self.metadata_name.clone(),
            "auto_cancel_on_new_commit" => self.auto_cancel_on_new_commit.clone(),
            "auto_cancel_on_job_failure" => self.auto_cancel_on_job_failure.clone(),
            "project_full_path" => self.project_full_path.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "partition_id" => Some(self.partition_id),
            "project_id" => Some(self.project_id),
            "user_id" => self.user_id,
            "duration" => self.duration,
            "iid" => self.iid,
            "merge_request_id" => self.merge_request_id,
            "pipeline_schedule_id" => self.pipeline_schedule_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "tag" => self.tag.map(|b| if b { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static GITLAB_CI_PIPELINE_TABLE: NodeTable = NodeTable {
    name: "GitLabCIPipeline",
    parquet_filename: "ci_pipelines.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("partition_id").uint32(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("project_full_path").nullable(),
        ColumnDefinition::new("status").nullable(),
        ColumnDefinition::new("source").nullable(),
        ColumnDefinition::new("config_source").nullable(),
        ColumnDefinition::new("user_id").uint32().nullable(),
        ColumnDefinition::new("ref").nullable(),
        ColumnDefinition::new("sha").nullable(),
        ColumnDefinition::new("before_sha").nullable(),
        ColumnDefinition::new("duration").uint32().nullable(),
        ColumnDefinition::new("tag").uint8().nullable(),
        ColumnDefinition::new("yaml_errors").nullable(),
        ColumnDefinition::new("started_at").nullable(),
        ColumnDefinition::new("finished_at").nullable(),
        ColumnDefinition::new("created_at").nullable(),
        ColumnDefinition::new("updated_at").nullable(),
        ColumnDefinition::new("iid").uint32().nullable(),
        ColumnDefinition::new("merge_request_id").uint32().nullable(),
        ColumnDefinition::new("pipeline_schedule_id").uint32().nullable(),
        ColumnDefinition::new("metadata_name").nullable(),
        ColumnDefinition::new("auto_cancel_on_new_commit").nullable(),
        ColumnDefinition::new("auto_cancel_on_job_failure").nullable(),
    ],
};

// ====== CI Stage Node ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabCIStage {
    pub id: u32,
    pub partition_id: u32,
    pub pipeline_id: u32,
    pub pipeline_partition_id: u32,
    pub project_id: u32,
    pub name: Option<String>,
    pub status: Option<String>,
    pub position: Option<u32>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl NodeFieldAccess for GitLabCIStage {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "name" => self.name.clone(),
            "status" => self.status.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "partition_id" => Some(self.partition_id),
            "pipeline_id" => Some(self.pipeline_id),
            "pipeline_partition_id" => Some(self.pipeline_partition_id),
            "project_id" => Some(self.project_id),
            "position" => self.position,
            _ => None,
        }
    }
}

pub static GITLAB_CI_STAGE_TABLE: NodeTable = NodeTable {
    name: "GitLabCIStage",
    parquet_filename: "ci_stages.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("partition_id").uint32(),
        ColumnDefinition::new("pipeline_id").uint32(),
        ColumnDefinition::new("pipeline_partition_id").uint32(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("name").nullable(),
        ColumnDefinition::new("status").nullable(),
        ColumnDefinition::new("position").uint32().nullable(),
        ColumnDefinition::new("created_at").nullable(),
        ColumnDefinition::new("updated_at").nullable(),
    ],
};

// ====== CI Job Node ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabCIJob {
    pub id: u32,
    pub partition_id: u32,
    pub pipeline_id: u32,
    pub pipeline_partition_id: u32,
    pub stage_id: Option<u32>,
    pub stage_partition_id: Option<u32>,
    pub project_id: u32,
    pub project_full_path: Option<String>,
    pub name: Option<String>,
    pub status: Option<String>,
    pub allow_failure: Option<bool>,
    pub execution_condition: Option<String>,
    pub queued_at: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub erased_at: Option<String>,
    pub retried: Option<bool>,
    pub failure_reason: Option<String>,
    pub scheduled_at: Option<String>,
    pub user_id: Option<u32>,
    pub runner_id: Option<u32>,
    pub auto_canceled_by_id: Option<u32>,
}

impl NodeFieldAccess for GitLabCIJob {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "name" => self.name.clone(),
            "status" => self.status.clone(),
            "execution_condition" => self.execution_condition.clone(),
            "queued_at" => self.queued_at.clone(),
            "started_at" => self.started_at.clone(),
            "finished_at" => self.finished_at.clone(),
            "erased_at" => self.erased_at.clone(),
            "failure_reason" => self.failure_reason.clone(),
            "scheduled_at" => self.scheduled_at.clone(),
            "project_full_path" => self.project_full_path.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "partition_id" => Some(self.partition_id),
            "pipeline_id" => Some(self.pipeline_id),
            "pipeline_partition_id" => Some(self.pipeline_partition_id),
            "stage_id" => self.stage_id,
            "stage_partition_id" => self.stage_partition_id,
            "project_id" => Some(self.project_id),
            "user_id" => self.user_id,
            "runner_id" => self.runner_id,
            "auto_canceled_by_id" => self.auto_canceled_by_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "allow_failure" => self.allow_failure.map(|b| if b { 1 } else { 0 }),
            "retried" => self.retried.map(|b| if b { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static GITLAB_CI_JOB_TABLE: NodeTable = NodeTable {
    name: "GitLabCIJob",
    parquet_filename: "ci_jobs.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("partition_id").uint32(),
        ColumnDefinition::new("pipeline_id").uint32(),
        ColumnDefinition::new("pipeline_partition_id").uint32(),
        ColumnDefinition::new("stage_id").uint32().nullable(),
        ColumnDefinition::new("stage_partition_id").uint32().nullable(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("project_full_path").nullable(),
        ColumnDefinition::new("name").nullable(),
        ColumnDefinition::new("status").nullable(),
        ColumnDefinition::new("allow_failure").uint8().nullable(),
        ColumnDefinition::new("execution_condition").nullable(),
        ColumnDefinition::new("queued_at").nullable(),
        ColumnDefinition::new("started_at").nullable(),
        ColumnDefinition::new("finished_at").nullable(),
        ColumnDefinition::new("erased_at").nullable(),
        ColumnDefinition::new("retried").uint8().nullable(),
        ColumnDefinition::new("failure_reason").nullable(),
        ColumnDefinition::new("scheduled_at").nullable(),
        ColumnDefinition::new("user_id").uint32().nullable(),
        ColumnDefinition::new("runner_id").uint32().nullable(),
        ColumnDefinition::new("auto_canceled_by_id").uint32().nullable(),
    ],
};

// ====== CI Runner Node ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabCIRunner {
    pub id: u32,
    pub runner_type: Option<String>,
    pub access_level: Option<String>,
    pub creation_state: Option<String>,
    pub registration_type: Option<String>,
    pub active: Option<bool>,
    pub run_untagged: Option<bool>,
    pub locked: Option<bool>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub maintainer_note: Option<String>,
    pub maximum_timeout: Option<u32>,
    pub creator_id: Option<u32>,
    pub organization_id: Option<u32>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub contacted_at: Option<String>,
    pub token_expires_at: Option<String>,
}

impl NodeFieldAccess for GitLabCIRunner {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "runner_type" => self.runner_type.clone(),
            "access_level" => self.access_level.clone(),
            "creation_state" => self.creation_state.clone(),
            "registration_type" => self.registration_type.clone(),
            "name" => self.name.clone(),
            "description" => self.description.clone(),
            "maintainer_note" => self.maintainer_note.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "contacted_at" => self.contacted_at.clone(),
            "token_expires_at" => self.token_expires_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "maximum_timeout" => self.maximum_timeout,
            "creator_id" => self.creator_id,
            "organization_id" => self.organization_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "active" => self.active.map(|b| if b { 1 } else { 0 }),
            "run_untagged" => self.run_untagged.map(|b| if b { 1 } else { 0 }),
            "locked" => self.locked.map(|b| if b { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static GITLAB_CI_RUNNER_TABLE: NodeTable = NodeTable {
    name: "GitLabCIRunner",
    parquet_filename: "ci_runners.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("runner_type").nullable(),
        ColumnDefinition::new("access_level").nullable(),
        ColumnDefinition::new("creation_state").nullable(),
        ColumnDefinition::new("registration_type").nullable(),
        ColumnDefinition::new("active").uint8().nullable(),
        ColumnDefinition::new("run_untagged").uint8().nullable(),
        ColumnDefinition::new("locked").uint8().nullable(),
        ColumnDefinition::new("name").nullable(),
        ColumnDefinition::new("description").nullable(),
        ColumnDefinition::new("maintainer_note").nullable(),
        ColumnDefinition::new("maximum_timeout").uint32().nullable(),
        ColumnDefinition::new("creator_id").uint32().nullable(),
        ColumnDefinition::new("organization_id").uint32().nullable(),
        ColumnDefinition::new("created_at").nullable(),
        ColumnDefinition::new("updated_at").nullable(),
        ColumnDefinition::new("contacted_at").nullable(),
        ColumnDefinition::new("token_expires_at").nullable(),
    ],
};

// ====== CI Runner Machine Node ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabCIRunnerMachine {
    pub id: u32,
    pub runner_id: u32,
    pub runner_type: Option<String>,
    pub executor_type: Option<String>,
    pub creation_state: Option<String>,
    pub system_xid: String,
    pub platform: Option<String>,
    pub architecture: Option<String>,
    pub revision: Option<String>,
    pub ip_address: Option<String>,
    pub version: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub contacted_at: Option<String>,
    pub organization_id: Option<u32>,
}

impl NodeFieldAccess for GitLabCIRunnerMachine {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "runner_type" => self.runner_type.clone(),
            "executor_type" => self.executor_type.clone(),
            "creation_state" => self.creation_state.clone(),
            "system_xid" => Some(self.system_xid.clone()),
            "platform" => self.platform.clone(),
            "architecture" => self.architecture.clone(),
            "revision" => self.revision.clone(),
            "ip_address" => self.ip_address.clone(),
            "version" => self.version.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "contacted_at" => self.contacted_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "runner_id" => Some(self.runner_id),
            "organization_id" => self.organization_id,
            _ => None,
        }
    }
}

pub static GITLAB_CI_RUNNER_MACHINE_TABLE: NodeTable = NodeTable {
    name: "GitLabCIRunnerMachine",
    parquet_filename: "ci_runner_machines.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("runner_id").uint32(),
        ColumnDefinition::new("runner_type").nullable(),
        ColumnDefinition::new("executor_type").nullable(),
        ColumnDefinition::new("creation_state").nullable(),
        ColumnDefinition::new("system_xid"),
        ColumnDefinition::new("platform").nullable(),
        ColumnDefinition::new("architecture").nullable(),
        ColumnDefinition::new("revision").nullable(),
        ColumnDefinition::new("ip_address").nullable(),
        ColumnDefinition::new("version").nullable(),
        ColumnDefinition::new("created_at").nullable(),
        ColumnDefinition::new("updated_at").nullable(),
        ColumnDefinition::new("contacted_at").nullable(),
        ColumnDefinition::new("organization_id").uint32().nullable(),
    ],
};

// ====== CI Pipeline Variable Node ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabCIPipelineVariable {
    pub id: u32,
    pub pipeline_id: u32,
    pub pipeline_partition_id: u32,
    pub project_id: u32,
    pub key: String,
    pub value: Option<String>,
    pub raw: Option<bool>,
    pub variable_type: Option<String>,
}

impl NodeFieldAccess for GitLabCIPipelineVariable {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "key" => Some(self.key.clone()),
            "value" => self.value.clone(),
            "variable_type" => self.variable_type.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "pipeline_id" => Some(self.pipeline_id),
            "pipeline_partition_id" => Some(self.pipeline_partition_id),
            "project_id" => Some(self.project_id),
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "raw" => self.raw.map(|b| if b { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static GITLAB_CI_PIPELINE_VARIABLE_TABLE: NodeTable = NodeTable {
    name: "GitLabCIPipelineVariable",
    parquet_filename: "ci_pipeline_variables.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("pipeline_id").uint32(),
        ColumnDefinition::new("pipeline_partition_id").uint32(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("key"),
        ColumnDefinition::new("value").nullable(),
        ColumnDefinition::new("raw").uint8().nullable(),
        ColumnDefinition::new("variable_type").nullable(),
    ],
};

// ====== Vulnerability Nodes ======
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabVulnerability {
    pub id: u32,
    pub project_id: u32,
    pub title: Option<String>,
    pub severity: Option<String>,
    pub state: Option<String>,
    pub report_type: Option<String>,
    pub author_id: Option<u32>,
    pub resolved_by_id: Option<u32>,
    pub confirmed_by_id: Option<u32>,
    pub dismissed_by_id: Option<u32>,
    pub finding_id: Option<u32>,
    pub severity_overridden: Option<bool>,
    pub resolved_on_default_branch: Option<bool>,
    pub present_on_default_branch: Option<bool>,
    pub auto_resolved: Option<bool>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub detected_at: Option<String>,
    pub resolved_at: Option<String>,
    pub dismissed_at: Option<String>,
}

impl NodeFieldAccess for GitLabVulnerability {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => self.title.clone(),
            "severity" => self.severity.clone(),
            "state" => self.state.clone(),
            "report_type" => self.report_type.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "detected_at" => self.detected_at.clone(),
            "resolved_at" => self.resolved_at.clone(),
            "dismissed_at" => self.dismissed_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "project_id" => Some(self.project_id),
            "author_id" => self.author_id,
            "resolved_by_id" => self.resolved_by_id,
            "confirmed_by_id" => self.confirmed_by_id,
            "dismissed_by_id" => self.dismissed_by_id,
            "finding_id" => self.finding_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "severity_overridden" => self.severity_overridden.map(|b| if b { 1 } else { 0 }),
            "resolved_on_default_branch" => self.resolved_on_default_branch.map(|b| if b { 1 } else { 0 }),
            "present_on_default_branch" => self.present_on_default_branch.map(|b| if b { 1 } else { 0 }),
            "auto_resolved" => self.auto_resolved.map(|b| if b { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static GITLAB_VULNERABILITY_TABLE: NodeTable = NodeTable {
    name: "GitLabVulnerability",
    parquet_filename: "vulnerabilities.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("title").nullable(),
        ColumnDefinition::new("severity").nullable(),
        ColumnDefinition::new("state").nullable(),
        ColumnDefinition::new("report_type").nullable(),
        ColumnDefinition::new("author_id").uint32().nullable(),
        ColumnDefinition::new("resolved_by_id").uint32().nullable(),
        ColumnDefinition::new("confirmed_by_id").uint32().nullable(),
        ColumnDefinition::new("dismissed_by_id").uint32().nullable(),
        ColumnDefinition::new("finding_id").uint32().nullable(),
        ColumnDefinition::new("severity_overridden").uint8().nullable(),
        ColumnDefinition::new("resolved_on_default_branch").uint8().nullable(),
        ColumnDefinition::new("present_on_default_branch").uint8().nullable(),
        ColumnDefinition::new("auto_resolved").uint8().nullable(),
        ColumnDefinition::new("created_at").nullable(),
        ColumnDefinition::new("updated_at").nullable(),
        ColumnDefinition::new("detected_at").nullable(),
        ColumnDefinition::new("resolved_at").nullable(),
        ColumnDefinition::new("dismissed_at").nullable(),
    ],
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabVulnerabilityFinding {
    pub id: u32,
    pub project_id: u32,
    pub vulnerability_id: Option<u32>,
    pub scanner_id: Option<u32>,
    pub primary_identifier_id: Option<u32>,
    pub severity: Option<String>,
    pub report_type: Option<String>,
    pub detection_method: Option<String>,
    pub uuid: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub solution: Option<String>,
    pub cve: Option<String>,
    pub initial_pipeline_id: Option<u32>,
    pub latest_pipeline_id: Option<u32>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub detected_at: Option<String>,
}

impl NodeFieldAccess for GitLabVulnerabilityFinding {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "severity" => self.severity.clone(),
            "report_type" => self.report_type.clone(),
            "detection_method" => self.detection_method.clone(),
            "uuid" => self.uuid.clone(),
            "name" => self.name.clone(),
            "description" => self.description.clone(),
            "solution" => self.solution.clone(),
            "cve" => self.cve.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "detected_at" => self.detected_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "project_id" => Some(self.project_id),
            "vulnerability_id" => self.vulnerability_id,
            "scanner_id" => self.scanner_id,
            "primary_identifier_id" => self.primary_identifier_id,
            "initial_pipeline_id" => self.initial_pipeline_id,
            "latest_pipeline_id" => self.latest_pipeline_id,
            _ => None,
        }
    }
}

pub static GITLAB_VULNERABILITY_FINDING_TABLE: NodeTable = NodeTable {
    name: "GitLabVulnerabilityFinding",
    parquet_filename: "vulnerability_findings.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("vulnerability_id").uint32().nullable(),
        ColumnDefinition::new("scanner_id").uint32().nullable(),
        ColumnDefinition::new("primary_identifier_id").uint32().nullable(),
        ColumnDefinition::new("severity").nullable(),
        ColumnDefinition::new("report_type").nullable(),
        ColumnDefinition::new("detection_method").nullable(),
        ColumnDefinition::new("uuid").nullable(),
        ColumnDefinition::new("name").nullable(),
        ColumnDefinition::new("description").nullable(),
        ColumnDefinition::new("solution").nullable(),
        ColumnDefinition::new("cve").nullable(),
        ColumnDefinition::new("initial_pipeline_id").uint32().nullable(),
        ColumnDefinition::new("latest_pipeline_id").uint32().nullable(),
        ColumnDefinition::new("created_at").nullable(),
        ColumnDefinition::new("updated_at").nullable(),
        ColumnDefinition::new("detected_at").nullable(),
    ],
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabVulnerabilityScanner {
    pub id: u32,
    pub project_id: u32,
    pub external_id: String,
    pub name: String,
    pub vendor: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl NodeFieldAccess for GitLabVulnerabilityScanner {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "external_id" => Some(self.external_id.clone()),
            "name" => Some(self.name.clone()),
            "vendor" => self.vendor.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "project_id" => Some(self.project_id),
            _ => None,
        }
    }
}

pub static GITLAB_VULNERABILITY_SCANNER_TABLE: NodeTable = NodeTable {
    name: "GitLabVulnerabilityScanner",
    parquet_filename: "vulnerability_scanners.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("external_id"),
        ColumnDefinition::new("name"),
        ColumnDefinition::new("vendor").nullable(),
        ColumnDefinition::new("created_at").nullable(),
        ColumnDefinition::new("updated_at").nullable(),
    ],
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabVulnerabilityIdentifier {
    pub id: u32,
    pub project_id: u32,
    pub external_type: String,
    pub external_id: String,
    pub name: Option<String>,
    pub url: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl NodeFieldAccess for GitLabVulnerabilityIdentifier {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "external_type" => Some(self.external_type.clone()),
            "external_id" => Some(self.external_id.clone()),
            "name" => self.name.clone(),
            "url" => self.url.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "project_id" => Some(self.project_id),
            _ => None,
        }
    }
}

pub static GITLAB_VULNERABILITY_IDENTIFIER_TABLE: NodeTable = NodeTable {
    name: "GitLabVulnerabilityIdentifier",
    parquet_filename: "vulnerability_identifiers.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("external_type"),
        ColumnDefinition::new("external_id"),
        ColumnDefinition::new("name").nullable(),
        ColumnDefinition::new("url").nullable(),
        ColumnDefinition::new("created_at").nullable(),
        ColumnDefinition::new("updated_at").nullable(),
    ],
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabVulnerabilityFeedback {
    pub id: u32,
    pub project_id: u32,
    pub author_id: Option<u32>,
    pub pipeline_id: Option<u32>,
    pub issue_id: Option<u32>,
    pub merge_request_id: Option<u32>,
    pub feedback_type: Option<String>,
    pub category: Option<String>,
    pub dismissal_reason: Option<String>,
    pub comment: Option<String>,
    pub comment_timestamp: Option<String>,
    pub finding_uuid: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl NodeFieldAccess for GitLabVulnerabilityFeedback {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "feedback_type" => self.feedback_type.clone(),
            "category" => self.category.clone(),
            "dismissal_reason" => self.dismissal_reason.clone(),
            "comment" => self.comment.clone(),
            "comment_timestamp" => self.comment_timestamp.clone(),
            "finding_uuid" => self.finding_uuid.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "project_id" => Some(self.project_id),
            "author_id" => self.author_id,
            "pipeline_id" => self.pipeline_id,
            "issue_id" => self.issue_id,
            "merge_request_id" => self.merge_request_id,
            _ => None,
        }
    }
}

pub static GITLAB_VULNERABILITY_FEEDBACK_TABLE: NodeTable = NodeTable {
    name: "GitLabVulnerabilityFeedback",
    parquet_filename: "vulnerability_feedback.parquet",
    columns: &[
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("author_id").uint32().nullable(),
        ColumnDefinition::new("pipeline_id").uint32().nullable(),
        ColumnDefinition::new("issue_id").uint32().nullable(),
        ColumnDefinition::new("merge_request_id").uint32().nullable(),
        ColumnDefinition::new("feedback_type").nullable(),
        ColumnDefinition::new("category").nullable(),
        ColumnDefinition::new("dismissal_reason").nullable(),
        ColumnDefinition::new("comment").nullable(),
        ColumnDefinition::new("comment_timestamp").nullable(),
        ColumnDefinition::new("finding_uuid").nullable(),
        ColumnDefinition::new("created_at").nullable(),
        ColumnDefinition::new("updated_at").nullable(),
    ],
};

// Collect all GitLab node tables
pub static GITLAB_NODE_TABLES: &[NodeTable] = &[
    GITLAB_PROJECT_TABLE,
    GITLAB_USER_TABLE,
    GITLAB_ISSUE_TABLE,
    GITLAB_MERGE_REQUEST_TABLE,
    GITLAB_EPIC_TABLE,
    GITLAB_MILESTONE_TABLE,
    GITLAB_GROUP_TABLE,
    GITLAB_BRANCH_TABLE,
    GITLAB_ISSUE_DESCRIPTION_TABLE,
    GITLAB_MR_DESCRIPTION_TABLE,
    GITLAB_EPIC_DESCRIPTION_TABLE,
    GITLAB_ISSUE_NOTE_TABLE,
    GITLAB_MR_NOTE_TABLE,
    GITLAB_CI_PIPELINE_TABLE,
    GITLAB_CI_STAGE_TABLE,
    GITLAB_CI_JOB_TABLE,
    GITLAB_CI_RUNNER_TABLE,
    GITLAB_CI_RUNNER_MACHINE_TABLE,
    GITLAB_CI_PIPELINE_VARIABLE_TABLE,
    GITLAB_VULNERABILITY_TABLE,
    GITLAB_VULNERABILITY_FINDING_TABLE,
    GITLAB_VULNERABILITY_SCANNER_TABLE,
    GITLAB_VULNERABILITY_IDENTIFIER_TABLE,
    GITLAB_VULNERABILITY_FEEDBACK_TABLE,
];

// Individual relationship tables for each relationship type
pub static OWNS_PROJECT: RelationshipTable = RelationshipTable {
    name: "OWNS_PROJECT",
    columns: &[],
    from_to_pairs: &[(&GITLAB_USER_TABLE, &GITLAB_PROJECT_TABLE, Some(&RelationshipKind::OwnsProject))],
};

pub static CONTAINS_PROJECT: RelationshipTable = RelationshipTable {
    name: "CONTAINS_PROJECT",
    columns: &[],
    from_to_pairs: &[(&GITLAB_GROUP_TABLE, &GITLAB_PROJECT_TABLE, Some(&RelationshipKind::ContainsProject))],
};

pub static BELONGS_TO_PROJECT: RelationshipTable = RelationshipTable {
    name: "BELONGS_TO_PROJECT",
    columns: &[],
    from_to_pairs: &[
        (&GITLAB_ISSUE_TABLE, &GITLAB_PROJECT_TABLE, Some(&RelationshipKind::BelongsToProject)),
        (&GITLAB_MERGE_REQUEST_TABLE, &GITLAB_PROJECT_TABLE, Some(&RelationshipKind::BelongsToProject)),
        (&GITLAB_MILESTONE_TABLE, &GITLAB_PROJECT_TABLE, Some(&RelationshipKind::BelongsToProject)),
    ],
};

pub static AUTHORED_BY: RelationshipTable = RelationshipTable {
    name: "AUTHORED_BY",
    columns: &[],
    from_to_pairs: &[
        (&GITLAB_ISSUE_TABLE, &GITLAB_USER_TABLE, Some(&RelationshipKind::AuthoredBy)),
        (&GITLAB_MERGE_REQUEST_TABLE, &GITLAB_USER_TABLE, Some(&RelationshipKind::AuthoredBy)),
        (&GITLAB_EPIC_TABLE, &GITLAB_USER_TABLE, Some(&RelationshipKind::AuthoredBy)),
    ],
};

pub static ASSIGNED_TO: RelationshipTable = RelationshipTable {
    name: "ASSIGNED_TO",
    columns: &[],
    from_to_pairs: &[
        (&GITLAB_ISSUE_TABLE, &GITLAB_USER_TABLE, Some(&RelationshipKind::AssignedTo)),
        (&GITLAB_MERGE_REQUEST_TABLE, &GITLAB_USER_TABLE, Some(&RelationshipKind::AssignedTo)),
    ],
};

pub static IN_MILESTONE: RelationshipTable = RelationshipTable {
    name: "IN_MILESTONE",
    columns: &[],
    from_to_pairs: &[(&GITLAB_ISSUE_TABLE, &GITLAB_MILESTONE_TABLE, Some(&RelationshipKind::InMilestone))],
};

pub static IN_EPIC: RelationshipTable = RelationshipTable {
    name: "IN_EPIC",
    columns: &[],
    from_to_pairs: &[(&GITLAB_ISSUE_TABLE, &GITLAB_EPIC_TABLE, Some(&RelationshipKind::InEpic))],
};

pub static CLOSES_ISSUE: RelationshipTable = RelationshipTable {
    name: "CLOSES_ISSUE",
    columns: &[],
    from_to_pairs: &[(&GITLAB_MERGE_REQUEST_TABLE, &GITLAB_ISSUE_TABLE, Some(&RelationshipKind::ClosesIssue))],
};

pub static BELONGS_TO_GROUP: RelationshipTable = RelationshipTable {
    name: "BELONGS_TO_GROUP",
    columns: &[],
    from_to_pairs: &[(&GITLAB_EPIC_TABLE, &GITLAB_GROUP_TABLE, Some(&RelationshipKind::BelongsToGroup))],
};

pub static MEMBER_OF_GROUP: RelationshipTable = RelationshipTable {
    name: "MEMBER_OF_GROUP",
    columns: &[],
    from_to_pairs: &[(&GITLAB_USER_TABLE, &GITLAB_GROUP_TABLE, Some(&RelationshipKind::MemberOfGroup))],
};

pub static MEMBER_OF_PROJECT: RelationshipTable = RelationshipTable {
    name: "MEMBER_OF_PROJECT",
    columns: &[],
    from_to_pairs: &[(&GITLAB_USER_TABLE, &GITLAB_PROJECT_TABLE, Some(&RelationshipKind::MemberOfProject))],
};

pub static PARENT_GROUP: RelationshipTable = RelationshipTable {
    name: "PARENT_GROUP",
    columns: &[],
    from_to_pairs: &[(&GITLAB_GROUP_TABLE, &GITLAB_GROUP_TABLE, Some(&RelationshipKind::ParentGroup))],
};

pub static PROJECT_TO_GROUP: RelationshipTable = RelationshipTable {
    name: "PROJECT_TO_GROUP",
    columns: &[],
    from_to_pairs: &[(&GITLAB_PROJECT_TABLE, &GITLAB_GROUP_TABLE, Some(&RelationshipKind::ProjectToGroup))],
};

pub static RELATED_TO_ISSUE: RelationshipTable = RelationshipTable {
    name: "RELATED_TO_ISSUE",
    columns: &[],
    from_to_pairs: &[(&GITLAB_ISSUE_TABLE, &GITLAB_ISSUE_TABLE, Some(&RelationshipKind::RelatedToIssue))],
};

pub static RELATED_TO_MERGE_REQUEST: RelationshipTable = RelationshipTable {
    name: "RELATED_TO_MERGE_REQUEST",
    columns: &[],
    from_to_pairs: &[(&GITLAB_MERGE_REQUEST_TABLE, &GITLAB_MERGE_REQUEST_TABLE, Some(&RelationshipKind::RelatedToMergeRequest))],
};

// Collect all GitLab relationship tables
pub static GITLAB_RELATIONSHIP_TABLES: &[RelationshipTable] = &[
    OWNS_PROJECT,
    CONTAINS_PROJECT,
    BELONGS_TO_PROJECT,
    AUTHORED_BY,
    ASSIGNED_TO,
    IN_MILESTONE,
    IN_EPIC,
    CLOSES_ISSUE,
    BELONGS_TO_GROUP,
    MEMBER_OF_GROUP,
    MEMBER_OF_PROJECT,
    PARENT_GROUP,
    PROJECT_TO_GROUP,
    RELATED_TO_ISSUE,
    RELATED_TO_MERGE_REQUEST,
];
