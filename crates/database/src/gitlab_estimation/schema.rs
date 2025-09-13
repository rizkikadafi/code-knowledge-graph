use crate::schema::types::{ColumnDefinition, NodeFieldAccess, NodeTable, RelationshipTable};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

// GitLab Node Types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabProject {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub visibility: String, // public, internal, private
    pub created_at: String,
    pub updated_at: String,
    pub stars_count: u32,
    pub forks_count: u32,
    pub issues_count: u32,
    pub merge_requests_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabUser {
    pub id: u32,
    pub username: String,
    pub name: String,
    pub email: String,
    pub created_at: String,
    pub is_admin: bool,
    pub is_bot: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabIssue {
    pub id: u32,
    pub iid: u32, // internal ID within project
    pub project_id: u32,
    pub author_id: u32,
    pub assignee_id: Option<u32>,
    pub title: String,
    pub description: String,
    pub state: String, // opened, closed
    pub created_at: String,
    pub updated_at: String,
    pub closed_at: Option<String>,
    pub labels: String, // JSON array as string
    pub weight: Option<u32>,
    pub milestone_id: Option<u32>,
    pub epic_id: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabMergeRequest {
    pub id: u32,
    pub iid: u32, // internal ID within project
    pub project_id: u32,
    pub author_id: u32,
    pub assignee_id: Option<u32>,
    pub title: String,
    pub description: String,
    pub state: String, // opened, closed, merged
    pub created_at: String,
    pub updated_at: String,
    pub merged_at: Option<String>,
    pub closed_at: Option<String>,
    pub source_branch: String,
    pub target_branch: String,
    pub labels: String, // JSON array as string
    pub draft: bool,
    pub changes_count: u32,
    pub additions: u32,
    pub deletions: u32,
    pub commits_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLabEpic {
    pub id: u32,
    pub iid: u32,
    pub group_id: u32,
    pub author_id: u32,
    pub title: String,
    pub description: String,
    pub state: String, // opened, closed
    pub created_at: String,
    pub updated_at: String,
    pub closed_at: Option<String>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub labels: String, // JSON array as string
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
    pub id: u32,
    pub name: String,
    pub path: String,
    pub description: String,
    pub visibility: String,
    pub created_at: String,
    pub updated_at: String,
    pub projects_count: u32,
    pub members_count: u32,
}

// Implement NodeFieldAccess for each type
impl NodeFieldAccess for GitLabProject {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "name" => Some(self.name.clone()),
            "description" => Some(self.description.clone()),
            "visibility" => Some(self.visibility.clone()),
            "created_at" => Some(self.created_at.clone()),
            "updated_at" => Some(self.updated_at.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "stars_count" => Some(self.stars_count),
            "forks_count" => Some(self.forks_count),
            "issues_count" => Some(self.issues_count),
            "merge_requests_count" => Some(self.merge_requests_count),
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabUser {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "username" => Some(self.username.clone()),
            "name" => Some(self.name.clone()),
            "email" => Some(self.email.clone()),
            "created_at" => Some(self.created_at.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "is_admin" => Some(if self.is_admin { 1 } else { 0 }),
            "is_bot" => Some(if self.is_bot { 1 } else { 0 }),
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabIssue {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => Some(self.title.clone()),
            "description" => Some(self.description.clone()),
            "state" => Some(self.state.clone()),
            "created_at" => Some(self.created_at.clone()),
            "updated_at" => Some(self.updated_at.clone()),
            "closed_at" => self.closed_at.clone(),
            "labels" => Some(self.labels.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "iid" => Some(self.iid),
            "project_id" => Some(self.project_id),
            "author_id" => Some(self.author_id),
            "assignee_id" => self.assignee_id,
            "weight" => self.weight,
            "milestone_id" => self.milestone_id,
            "epic_id" => self.epic_id,
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabMergeRequest {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => Some(self.title.clone()),
            "description" => Some(self.description.clone()),
            "state" => Some(self.state.clone()),
            "created_at" => Some(self.created_at.clone()),
            "updated_at" => Some(self.updated_at.clone()),
            "merged_at" => self.merged_at.clone(),
            "closed_at" => self.closed_at.clone(),
            "source_branch" => Some(self.source_branch.clone()),
            "target_branch" => Some(self.target_branch.clone()),
            "labels" => Some(self.labels.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "iid" => Some(self.iid),
            "project_id" => Some(self.project_id),
            "author_id" => Some(self.author_id),
            "assignee_id" => self.assignee_id,
            "changes_count" => Some(self.changes_count),
            "additions" => Some(self.additions),
            "deletions" => Some(self.deletions),
            "commits_count" => Some(self.commits_count),
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "draft" => Some(if self.draft { 1 } else { 0 }),
            _ => None,
        }
    }
}

impl NodeFieldAccess for GitLabEpic {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => Some(self.title.clone()),
            "description" => Some(self.description.clone()),
            "state" => Some(self.state.clone()),
            "created_at" => Some(self.created_at.clone()),
            "updated_at" => Some(self.updated_at.clone()),
            "closed_at" => self.closed_at.clone(),
            "start_date" => self.start_date.clone(),
            "due_date" => self.due_date.clone(),
            "labels" => Some(self.labels.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "iid" => Some(self.iid),
            "group_id" => Some(self.group_id),
            "author_id" => Some(self.author_id),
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
            "name" => Some(self.name.clone()),
            "path" => Some(self.path.clone()),
            "description" => Some(self.description.clone()),
            "visibility" => Some(self.visibility.clone()),
            "created_at" => Some(self.created_at.clone()),
            "updated_at" => Some(self.updated_at.clone()),
            _ => None,
        }
    }

    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "id" => Some(self.id),
            "projects_count" => Some(self.projects_count),
            "members_count" => Some(self.members_count),
            _ => None,
        }
    }
}

// Table definitions using LazyLock for static initialization
pub static GITLAB_PROJECT_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "GitLabProject",
    parquet_filename: "gitlab_projects.parquet",
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("name").string(),
        ColumnDefinition::new("description").string(),
        ColumnDefinition::new("visibility").string(),
        ColumnDefinition::new("created_at").string(),
        ColumnDefinition::new("updated_at").string(),
        ColumnDefinition::new("stars_count").uint32(),
        ColumnDefinition::new("forks_count").uint32(),
        ColumnDefinition::new("issues_count").uint32(),
        ColumnDefinition::new("merge_requests_count").uint32(),
    ],
    primary_key: "id",
});

pub static GITLAB_USER_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "GitLabUser",
    parquet_filename: "gitlab_users.parquet",
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("username").string(),
        ColumnDefinition::new("name").string(),
        ColumnDefinition::new("email").string(),
        ColumnDefinition::new("created_at").string(),
        ColumnDefinition::new("is_admin").uint8(),
        ColumnDefinition::new("is_bot").uint8(),
    ],
    primary_key: "id",
});

pub static GITLAB_ISSUE_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "GitLabIssue",
    parquet_filename: "gitlab_issues.parquet",
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("iid").uint32(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("author_id").uint32(),
        ColumnDefinition::new("assignee_id").uint32().nullable(),
        ColumnDefinition::new("title").string(),
        ColumnDefinition::new("description").string(),
        ColumnDefinition::new("state").string(),
        ColumnDefinition::new("created_at").string(),
        ColumnDefinition::new("updated_at").string(),
        ColumnDefinition::new("closed_at").string().nullable(),
        ColumnDefinition::new("labels").string(),
        ColumnDefinition::new("weight").uint32().nullable(),
        ColumnDefinition::new("milestone_id").uint32().nullable(),
        ColumnDefinition::new("epic_id").uint32().nullable(),
    ],
    primary_key: "id",
});

pub static GITLAB_MERGE_REQUEST_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "GitLabMergeRequest",
    parquet_filename: "gitlab_merge_requests.parquet",
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("iid").uint32(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("author_id").uint32(),
        ColumnDefinition::new("assignee_id").uint32().nullable(),
        ColumnDefinition::new("title").string(),
        ColumnDefinition::new("description").string(),
        ColumnDefinition::new("state").string(),
        ColumnDefinition::new("created_at").string(),
        ColumnDefinition::new("updated_at").string(),
        ColumnDefinition::new("merged_at").string().nullable(),
        ColumnDefinition::new("closed_at").string().nullable(),
        ColumnDefinition::new("source_branch").string(),
        ColumnDefinition::new("target_branch").string(),
        ColumnDefinition::new("labels").string(),
        ColumnDefinition::new("draft").uint8(),
        ColumnDefinition::new("changes_count").uint32(),
        ColumnDefinition::new("additions").uint32(),
        ColumnDefinition::new("deletions").uint32(),
        ColumnDefinition::new("commits_count").uint32(),
    ],
    primary_key: "id",
});

pub static GITLAB_EPIC_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "GitLabEpic",
    parquet_filename: "gitlab_epics.parquet",
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("iid").uint32(),
        ColumnDefinition::new("group_id").uint32(),
        ColumnDefinition::new("author_id").uint32(),
        ColumnDefinition::new("title").string(),
        ColumnDefinition::new("description").string(),
        ColumnDefinition::new("state").string(),
        ColumnDefinition::new("created_at").string(),
        ColumnDefinition::new("updated_at").string(),
        ColumnDefinition::new("closed_at").string().nullable(),
        ColumnDefinition::new("start_date").string().nullable(),
        ColumnDefinition::new("due_date").string().nullable(),
        ColumnDefinition::new("labels").string(),
    ],
    primary_key: "id",
});

pub static GITLAB_MILESTONE_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "GitLabMilestone",
    parquet_filename: "gitlab_milestones.parquet",
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("project_id").uint32(),
        ColumnDefinition::new("title").string(),
        ColumnDefinition::new("description").string(),
        ColumnDefinition::new("state").string(),
        ColumnDefinition::new("created_at").string(),
        ColumnDefinition::new("updated_at").string(),
        ColumnDefinition::new("due_date").string().nullable(),
        ColumnDefinition::new("start_date").string().nullable(),
    ],
    primary_key: "id",
});

pub static GITLAB_GROUP_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "GitLabGroup",
    parquet_filename: "gitlab_groups.parquet",
    columns: vec![
        ColumnDefinition::new("id").uint32().primary_key(),
        ColumnDefinition::new("name").string(),
        ColumnDefinition::new("path").string(),
        ColumnDefinition::new("description").string(),
        ColumnDefinition::new("visibility").string(),
        ColumnDefinition::new("created_at").string(),
        ColumnDefinition::new("updated_at").string(),
        ColumnDefinition::new("projects_count").uint32(),
        ColumnDefinition::new("members_count").uint32(),
    ],
    primary_key: "id",
});

// Collect all GitLab node tables
pub static GITLAB_NODE_TABLES: LazyLock<Vec<&'static NodeTable>> = LazyLock::new(|| {
    vec![
        &*GITLAB_PROJECT_TABLE,
        &*GITLAB_USER_TABLE,
        &*GITLAB_ISSUE_TABLE,
        &*GITLAB_MERGE_REQUEST_TABLE,
        &*GITLAB_EPIC_TABLE,
        &*GITLAB_MILESTONE_TABLE,
        &*GITLAB_GROUP_TABLE,
    ]
});

// Individual relationship tables for each relationship type
pub static OWNS_PROJECT: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "OWNS_PROJECT",
    columns: vec![],
    from_to_pairs: vec![(&*GITLAB_USER_TABLE, &*GITLAB_PROJECT_TABLE)],
});

pub static CONTAINS_PROJECT: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "CONTAINS_PROJECT",
    columns: vec![],
    from_to_pairs: vec![(&*GITLAB_GROUP_TABLE, &*GITLAB_PROJECT_TABLE)],
});

pub static BELONGS_TO_PROJECT: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "BELONGS_TO_PROJECT",
    columns: vec![],
    from_to_pairs: vec![
        (&*GITLAB_ISSUE_TABLE, &*GITLAB_PROJECT_TABLE),
        (&*GITLAB_MERGE_REQUEST_TABLE, &*GITLAB_PROJECT_TABLE),
        (&*GITLAB_MILESTONE_TABLE, &*GITLAB_PROJECT_TABLE),
    ],
});

pub static AUTHORED_BY: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "AUTHORED_BY",
    columns: vec![],
    from_to_pairs: vec![
        (&*GITLAB_ISSUE_TABLE, &*GITLAB_USER_TABLE),
        (&*GITLAB_MERGE_REQUEST_TABLE, &*GITLAB_USER_TABLE),
        (&*GITLAB_EPIC_TABLE, &*GITLAB_USER_TABLE),
    ],
});

pub static ASSIGNED_TO: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "ASSIGNED_TO",
    columns: vec![],
    from_to_pairs: vec![
        (&*GITLAB_ISSUE_TABLE, &*GITLAB_USER_TABLE),
        (&*GITLAB_MERGE_REQUEST_TABLE, &*GITLAB_USER_TABLE),
    ],
});

pub static IN_MILESTONE: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "IN_MILESTONE",
    columns: vec![],
    from_to_pairs: vec![(&*GITLAB_ISSUE_TABLE, &*GITLAB_MILESTONE_TABLE)],
});

pub static IN_EPIC: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "IN_EPIC",
    columns: vec![],
    from_to_pairs: vec![(&*GITLAB_ISSUE_TABLE, &*GITLAB_EPIC_TABLE)],
});

pub static CLOSES_ISSUE: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "CLOSES_ISSUE",
    columns: vec![],
    from_to_pairs: vec![(&*GITLAB_MERGE_REQUEST_TABLE, &*GITLAB_ISSUE_TABLE)],
});

pub static BELONGS_TO_GROUP: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "BELONGS_TO_GROUP",
    columns: vec![],
    from_to_pairs: vec![(&*GITLAB_EPIC_TABLE, &*GITLAB_GROUP_TABLE)],
});

pub static MEMBER_OF_GROUP: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "MEMBER_OF_GROUP",
    columns: vec![],
    from_to_pairs: vec![(&*GITLAB_USER_TABLE, &*GITLAB_GROUP_TABLE)],
});

pub static MEMBER_OF_PROJECT: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "MEMBER_OF_PROJECT",
    columns: vec![],
    from_to_pairs: vec![(&*GITLAB_USER_TABLE, &*GITLAB_PROJECT_TABLE)],
});

pub static RELATED_TO_ISSUE: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "RELATED_TO_ISSUE",
    columns: vec![],
    from_to_pairs: vec![(&*GITLAB_ISSUE_TABLE, &*GITLAB_ISSUE_TABLE)],
});

pub static RELATED_TO_MERGE_REQUEST: LazyLock<RelationshipTable> =
    LazyLock::new(|| RelationshipTable {
        name: "RELATED_TO_MERGE_REQUEST",
        columns: vec![],
        from_to_pairs: vec![(&*GITLAB_MERGE_REQUEST_TABLE, &*GITLAB_MERGE_REQUEST_TABLE)],
    });

// Collect all GitLab relationship tables
pub static GITLAB_RELATIONSHIP_TABLES: LazyLock<Vec<&'static RelationshipTable>> =
    LazyLock::new(|| {
        vec![
            &*OWNS_PROJECT,
            &*CONTAINS_PROJECT,
            &*BELONGS_TO_PROJECT,
            &*AUTHORED_BY,
            &*ASSIGNED_TO,
            &*IN_MILESTONE,
            &*IN_EPIC,
            &*CLOSES_ISSUE,
            &*BELONGS_TO_GROUP,
            &*MEMBER_OF_GROUP,
            &*MEMBER_OF_PROJECT,
            &*RELATED_TO_ISSUE,
            &*RELATED_TO_MERGE_REQUEST,
        ]
    });
