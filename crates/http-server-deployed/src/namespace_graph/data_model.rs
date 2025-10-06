use std::sync::Arc;

use database::schema::types::{
    ArrowBatchConverter, ColumnDefinition, NodeFieldAccess, NodeTable, RelationshipTable,
};

macro_rules! kg_group_node_columns {
    ($macro:ident) => {
        $macro!(
            ("id", int64, primary_key),
            ("parent_id", int64, nullable),
            ("root_namespace_id", int64),
            ("traversal_ids", string),
            ("name", string, nullable),
            ("path", string, nullable),
            ("full_path", string, nullable),
            ("visibility_level", int32, nullable),
            ("description", string, nullable),
            ("namespace_type", string, nullable),
            ("created_at", string, nullable),
            ("updated_at", string, nullable)
        )
    };
}

macro_rules! kg_project_node_columns {
    ($macro:ident) => {
        $macro!(
            ("id", int64, primary_key),
            ("namespace_id", int64),
            ("root_namespace_id", int64),
            ("traversal_ids", string),
            ("name", string, nullable),
            ("path", string, nullable),
            ("full_path", string, nullable),
            ("visibility_level", int32, nullable),
            ("archived", uint8, nullable),
            ("description", string, nullable),
            ("created_at", string, nullable),
            ("updated_at", string, nullable),
            ("last_activity_at", string, nullable)
        )
    };
}

macro_rules! kg_merge_request_node_columns {
    ($macro:ident) => {
        $macro!(
            ("id", int64, primary_key),
            ("target_project_id", int64),
            ("source_project_id", int64, nullable),
            ("root_namespace_id", int64),
            ("traversal_ids", string),
            ("iid", int64, nullable),
            ("title", string),
            ("state_id", int32, nullable),
            ("author_id", int64, nullable),
            ("assignee_id", int64, nullable),
            ("draft", uint8, nullable),
            ("description", string, nullable),
            ("merge_status", string, nullable),
            ("target_branch", string, nullable),
            ("source_branch", string, nullable),
            ("created_at", string, nullable),
            ("updated_at", string, nullable),
            ("merged_at", string, nullable)
        )
    };
}

macro_rules! kg_issue_node_columns {
    ($macro:ident) => {
        $macro!(
            ("id", int64, primary_key),
            ("project_id", int64),
            ("namespace_id", int64),
            ("root_namespace_id", int64),
            ("traversal_ids", string),
            ("iid", int64, nullable),
            ("title", string),
            ("state_id", int32, nullable),
            ("author_id", int64, nullable),
            ("assignee_id", int64, nullable),
            ("confidential", uint8, nullable),
            ("description", string, nullable),
            ("created_at", string, nullable),
            ("updated_at", string, nullable),
            ("closed_at", string, nullable),
            ("due_date", string, nullable),
            ("milestone_id", int64, nullable)
        )
    };
}

macro_rules! kg_note_node_columns {
    ($macro:ident) => {
        $macro!(
            ("id", int64, primary_key),
            ("project_id", int64, nullable),
            ("namespace_id", int64, nullable),
            ("root_namespace_id", int64),
            ("traversal_ids", string),
            ("noteable_type", string),
            ("noteable_id", int64, nullable),
            ("author_id", int64, nullable),
            ("system", uint8, nullable),
            ("note", string, nullable),
            ("confidential", uint8, nullable),
            ("internal", uint8, nullable),
            ("created_at", string, nullable),
            ("updated_at", string, nullable)
        )
    };
}

macro_rules! kg_project_mr_rel_columns {
    ($macro:ident) => {
        $macro!(("edge_type", string))
    };
}

macro_rules! kg_mr_closes_issue_rel_columns {
    ($macro:ident) => {
        $macro!(
            ("from_description", uint8, nullable),
            ("created_at", string, nullable)
        )
    };
}

macro_rules! kg_issue_link_rel_columns {
    ($macro:ident) => {
        $macro!(("link_type", int32), ("created_at", string, nullable))
    };
}

macro_rules! kg_note_rel_columns {
    ($macro:ident) => {
        $macro!(("target_type", string))
    };
}

use super::hierarchy::NamespaceHierarchyEntry;

/// Represents a serialized traversal path suitable for storage.
/// Matches Rails' `Namespace#traversal_path`, which renders IDs joined by `/`
/// and terminated with a trailing slash (e.g. `1/5/9/`).
fn format_traversal_ids(path: &[i64]) -> String {
    // Pre-allocate a little extra room for delimiters and the trailing slash.
    let mut buffer = String::with_capacity(path.len().saturating_mul(12) + 1);

    for (index, id) in path.iter().enumerate() {
        if index > 0 {
            buffer.push('/');
        }
        buffer.push_str(&id.to_string());
    }

    buffer.push('/');
    buffer
}

/// Node representing a GitLab namespace (group or user namespace).
#[derive(Debug, Clone)]
pub struct GroupNode {
    pub namespace_id: i64,
    pub parent_id: Option<i64>,
    pub root_namespace_id: i64,
    pub traversal_path: Arc<[i64]>,
    pub name: Option<String>,
    pub path: Option<String>,
    pub full_path: Option<String>,
    pub visibility_level: Option<i32>,
    pub description: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub namespace_type: Option<String>,
}

impl GroupNode {
    pub fn from_namespace(entry: &NamespaceHierarchyEntry) -> Self {
        Self {
            namespace_id: entry.id(),
            parent_id: entry.parent_id(),
            root_namespace_id: entry.root_id(),
            traversal_path: Arc::from(entry.traversal_path().to_vec()),
            name: entry.name().map(ToOwned::to_owned),
            path: entry.path().map(ToOwned::to_owned),
            full_path: entry.path().map(ToOwned::to_owned),
            visibility_level: None,
            description: None,
            created_at: None,
            updated_at: None,
            namespace_type: None,
        }
    }

    pub fn traversal_string(&self) -> String {
        format_traversal_ids(&self.traversal_path)
    }
}

impl NodeFieldAccess for GroupNode {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "name" => self.name.clone(),
            "path" => self.path.clone(),
            "full_path" => self.full_path.clone(),
            "traversal_ids" => Some(self.traversal_string()),
            "description" => self.description.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "namespace_type" => self.namespace_type.clone(),
            _ => None,
        }
    }

    fn get_i64_field(&self, field_name: &str) -> Option<i64> {
        match field_name {
            "id" => Some(self.namespace_id),
            "parent_id" => self.parent_id,
            "root_namespace_id" => Some(self.root_namespace_id),
            _ => None,
        }
    }

    fn get_i32_field(&self, field_name: &str) -> Option<i32> {
        match field_name {
            "visibility_level" => self.visibility_level,
            _ => None,
        }
    }
}

pub static GROUP_NODE_TABLE: NodeTable = NodeTable {
    name: "Group",
    parquet_filename: "groups.parquet",
    columns: kg_group_node_columns!(kg_columns_array),
};

#[derive(Debug, Clone)]
pub struct ProjectNode {
    pub project_id: i64,
    pub namespace_id: i64,
    pub root_namespace_id: i64,
    pub traversal_path: Arc<[i64]>,
    pub name: Option<String>,
    pub path: Option<String>,
    pub full_path: Option<String>,
    pub visibility_level: Option<i32>,
    pub archived: Option<bool>,
    pub description: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub last_activity_at: Option<String>,
}

impl ProjectNode {
    pub fn traversal_string(&self) -> String {
        format_traversal_ids(&self.traversal_path)
    }
}

impl NodeFieldAccess for ProjectNode {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "name" => self.name.clone(),
            "path" => self.path.clone(),
            "full_path" => self.full_path.clone(),
            "traversal_ids" => Some(self.traversal_string()),
            "description" => self.description.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "last_activity_at" => self.last_activity_at.clone(),
            _ => None,
        }
    }

    fn get_i64_field(&self, field_name: &str) -> Option<i64> {
        match field_name {
            "id" => Some(self.project_id),
            "namespace_id" => Some(self.namespace_id),
            "root_namespace_id" => Some(self.root_namespace_id),
            _ => None,
        }
    }

    fn get_i32_field(&self, field_name: &str) -> Option<i32> {
        match field_name {
            "visibility_level" => self.visibility_level,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "archived" => self.archived.map(|a| if a { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static PROJECT_NODE_TABLE: NodeTable = NodeTable {
    name: "Project",
    parquet_filename: "projects.parquet",
    columns: kg_project_node_columns!(kg_columns_array),
};

#[derive(Debug, Clone)]
pub struct MergeRequestNode {
    pub merge_request_id: i64,
    pub target_project_id: i64,
    pub source_project_id: Option<i64>,
    pub root_namespace_id: i64,
    pub traversal_path: Arc<[i64]>,
    pub iid: Option<i64>,
    pub title: Option<String>,
    pub state_id: Option<i32>,
    pub author_id: Option<i64>,
    pub assignee_id: Option<i64>,
    pub draft: Option<bool>,
    pub description: Option<String>,
    pub merge_status: Option<String>,
    pub target_branch: Option<String>,
    pub source_branch: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub merged_at: Option<String>,
}

impl MergeRequestNode {
    pub fn traversal_string(&self) -> String {
        format_traversal_ids(&self.traversal_path)
    }
}

impl NodeFieldAccess for MergeRequestNode {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => self.title.clone(),
            "traversal_ids" => Some(self.traversal_string()),
            "description" => self.description.clone(),
            "merge_status" => self.merge_status.clone(),
            "target_branch" => self.target_branch.clone(),
            "source_branch" => self.source_branch.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "merged_at" => self.merged_at.clone(),
            _ => None,
        }
    }

    fn get_i64_field(&self, field_name: &str) -> Option<i64> {
        match field_name {
            "id" => Some(self.merge_request_id),
            "target_project_id" => Some(self.target_project_id),
            "source_project_id" => self.source_project_id,
            "root_namespace_id" => Some(self.root_namespace_id),
            "iid" => self.iid,
            "author_id" => self.author_id,
            "assignee_id" => self.assignee_id,
            _ => None,
        }
    }

    fn get_i32_field(&self, field_name: &str) -> Option<i32> {
        match field_name {
            "state_id" => self.state_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "draft" => self.draft.map(|d| if d { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static MERGE_REQUEST_NODE_TABLE: NodeTable = NodeTable {
    name: "MergeRequest",
    parquet_filename: "merge_requests.parquet",
    columns: kg_merge_request_node_columns!(kg_columns_array),
};

#[derive(Debug, Clone)]
pub struct IssueNode {
    pub issue_id: i64,
    pub project_id: i64,
    pub namespace_id: i64,
    pub root_namespace_id: i64,
    pub traversal_path: Arc<[i64]>,
    pub iid: Option<i64>,
    pub title: Option<String>,
    pub state_id: Option<i32>,
    pub author_id: Option<i64>,
    pub assignee_id: Option<i64>,
    pub confidential: Option<bool>,
    pub description: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub closed_at: Option<String>,
    pub due_date: Option<String>,
    pub milestone_id: Option<i64>,
}

impl IssueNode {
    pub fn traversal_string(&self) -> String {
        format_traversal_ids(&self.traversal_path)
    }
}

impl NodeFieldAccess for IssueNode {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "title" => self.title.clone(),
            "traversal_ids" => Some(self.traversal_string()),
            "description" => self.description.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            "closed_at" => self.closed_at.clone(),
            "due_date" => self.due_date.clone(),
            _ => None,
        }
    }

    fn get_i64_field(&self, field_name: &str) -> Option<i64> {
        match field_name {
            "id" => Some(self.issue_id),
            "project_id" => Some(self.project_id),
            "namespace_id" => Some(self.namespace_id),
            "root_namespace_id" => Some(self.root_namespace_id),
            "iid" => self.iid,
            "author_id" => self.author_id,
            "assignee_id" => self.assignee_id,
            "milestone_id" => self.milestone_id,
            _ => None,
        }
    }

    fn get_i32_field(&self, field_name: &str) -> Option<i32> {
        match field_name {
            "state_id" => self.state_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "confidential" => self.confidential.map(|c| if c { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static ISSUE_NODE_TABLE: NodeTable = NodeTable {
    name: "Issue",
    parquet_filename: "issues.parquet",
    columns: kg_issue_node_columns!(kg_columns_array),
};

#[derive(Debug, Clone)]
pub struct NoteNode {
    pub note_id: i64,
    pub project_id: Option<i64>,
    pub namespace_id: Option<i64>,
    pub root_namespace_id: i64,
    pub traversal_path: Arc<[i64]>,
    pub noteable_type: Option<String>,
    pub noteable_id: Option<i64>,
    pub author_id: Option<i64>,
    pub system: Option<bool>,
    pub note: Option<String>,
    pub confidential: Option<bool>,
    pub internal: Option<bool>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl NoteNode {
    pub fn traversal_string(&self) -> String {
        format_traversal_ids(&self.traversal_path)
    }
}

impl NodeFieldAccess for NoteNode {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "noteable_type" => self.noteable_type.clone(),
            "traversal_ids" => Some(self.traversal_string()),
            "note" => self.note.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_i64_field(&self, field_name: &str) -> Option<i64> {
        match field_name {
            "id" => Some(self.note_id),
            "project_id" => self.project_id,
            "namespace_id" => self.namespace_id,
            "root_namespace_id" => Some(self.root_namespace_id),
            "noteable_id" => self.noteable_id,
            "author_id" => self.author_id,
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "system" => self.system.map(|s| if s { 1 } else { 0 }),
            "confidential" => self.confidential.map(|s| if s { 1 } else { 0 }),
            "internal" => self.internal.map(|s| if s { 1 } else { 0 }),
            _ => None,
        }
    }
}

pub static NOTE_NODE_TABLE: NodeTable = NodeTable {
    name: "Note",
    parquet_filename: "notes.parquet",
    columns: kg_note_node_columns!(kg_columns_array),
};

pub static NAMESPACE_GRAPH_NODE_TABLES: &[&NodeTable] = &[
    &GROUP_NODE_TABLE,
    &PROJECT_NODE_TABLE,
    &MERGE_REQUEST_NODE_TABLE,
    &ISSUE_NODE_TABLE,
    &NOTE_NODE_TABLE,
];

/// Relationship edge where a group contains a subgroup.
#[derive(Debug, Clone)]
pub struct GroupHierarchyEdge {
    pub parent_id: i64,
    pub child_id: i64,
}

impl NodeFieldAccess for GroupHierarchyEdge {
    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "source_id" => self.parent_id.try_into().ok(),
            "target_id" => self.child_id.try_into().ok(),
            _ => None,
        }
    }
}

pub static GROUP_HIERARCHY_REL_TABLE: RelationshipTable = RelationshipTable {
    name: "GROUP_HIERARCHY",
    columns: &[],
    from_to_pairs: &[(&GROUP_NODE_TABLE, &GROUP_NODE_TABLE)],
};

#[derive(Debug, Clone)]
pub struct GroupProjectEdge {
    pub group_id: i64,
    pub project_id: i64,
}

impl NodeFieldAccess for GroupProjectEdge {
    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "source_id" => self.group_id.try_into().ok(),
            "target_id" => self.project_id.try_into().ok(),
            _ => None,
        }
    }
}

pub static GROUP_PROJECT_REL_TABLE: RelationshipTable = RelationshipTable {
    name: "GROUP_PROJECT",
    columns: &[],
    from_to_pairs: &[(&GROUP_NODE_TABLE, &PROJECT_NODE_TABLE)],
};

#[derive(Debug, Clone)]
pub struct ProjectIssueEdge {
    pub project_id: i64,
    pub issue_id: i64,
}

impl NodeFieldAccess for ProjectIssueEdge {
    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "source_id" => self.project_id.try_into().ok(),
            "target_id" => self.issue_id.try_into().ok(),
            _ => None,
        }
    }
}

pub static PROJECT_ISSUE_REL_TABLE: RelationshipTable = RelationshipTable {
    name: "PROJECT_ISSUE",
    columns: &[],
    from_to_pairs: &[(&PROJECT_NODE_TABLE, &ISSUE_NODE_TABLE)],
};

#[derive(Debug, Clone)]
pub struct ProjectMergeRequestEdge {
    pub project_id: i64,
    pub merge_request_id: i64,
    pub relationship: ProjectMergeRequestEdgeType,
}

#[derive(Debug, Clone, Copy)]
pub enum ProjectMergeRequestEdgeType {
    Target,
    Source,
}

impl ProjectMergeRequestEdge {
    fn relationship_type_value(&self) -> &'static str {
        match self.relationship {
            ProjectMergeRequestEdgeType::Target => "target",
            ProjectMergeRequestEdgeType::Source => "source",
        }
    }
}

impl NodeFieldAccess for ProjectMergeRequestEdge {
    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "source_id" => self.project_id.try_into().ok(),
            "target_id" => self.merge_request_id.try_into().ok(),
            _ => None,
        }
    }

    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "edge_type" => Some(self.relationship_type_value().to_owned()),
            _ => None,
        }
    }
}

pub static PROJECT_MR_REL_TABLE: RelationshipTable = RelationshipTable {
    name: "PROJECT_MERGE_REQUEST",
    columns: kg_project_mr_rel_columns!(kg_columns_array),
    from_to_pairs: &[(&PROJECT_NODE_TABLE, &MERGE_REQUEST_NODE_TABLE)],
};

#[derive(Debug, Clone)]
pub struct MergeRequestClosesIssueEdge {
    pub merge_request_id: i64,
    pub issue_id: i64,
    pub from_description: Option<bool>,
    pub created_at: Option<String>,
}

impl NodeFieldAccess for MergeRequestClosesIssueEdge {
    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "source_id" => self.merge_request_id.try_into().ok(),
            "target_id" => self.issue_id.try_into().ok(),
            _ => None,
        }
    }

    fn get_u8_field(&self, field_name: &str) -> Option<u8> {
        match field_name {
            "from_description" => self.from_description.map(|b| if b { 1 } else { 0 }),
            _ => None,
        }
    }

    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "created_at" => self.created_at.clone(),
            _ => None,
        }
    }
}

pub static MR_CLOSES_ISSUE_REL_TABLE: RelationshipTable = RelationshipTable {
    name: "MERGE_REQUEST_CLOSES_ISSUE",
    columns: kg_mr_closes_issue_rel_columns!(kg_columns_array),
    from_to_pairs: &[(&MERGE_REQUEST_NODE_TABLE, &ISSUE_NODE_TABLE)],
};

#[derive(Debug, Clone)]
pub struct IssueLinkEdge {
    pub source_id: i64,
    pub target_id: i64,
    pub link_type: i32,
    pub created_at: Option<String>,
}

impl NodeFieldAccess for IssueLinkEdge {
    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "source_id" => self.source_id.try_into().ok(),
            "target_id" => self.target_id.try_into().ok(),
            _ => None,
        }
    }

    fn get_i32_field(&self, field_name: &str) -> Option<i32> {
        match field_name {
            "link_type" => Some(self.link_type),
            _ => None,
        }
    }

    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "created_at" => self.created_at.clone(),
            _ => None,
        }
    }
}

pub static ISSUE_LINK_REL_TABLE: RelationshipTable = RelationshipTable {
    name: "ISSUE_LINK",
    columns: kg_issue_link_rel_columns!(kg_columns_array),
    from_to_pairs: &[(&ISSUE_NODE_TABLE, &ISSUE_NODE_TABLE)],
};

#[derive(Debug, Clone)]
pub struct NoteEdge {
    pub note_id: i64,
    pub target_id: i64,
    pub target_kind: NoteTargetKind,
}

#[derive(Debug, Clone, Copy)]
pub enum NoteTargetKind {
    Issue,
    MergeRequest,
}

impl NoteEdge {
    fn relationship_type_value(&self) -> &'static str {
        match self.target_kind {
            NoteTargetKind::Issue => "Issue",
            NoteTargetKind::MergeRequest => "MergeRequest",
        }
    }
}

impl NodeFieldAccess for NoteEdge {
    fn get_u32_field(&self, field_name: &str) -> Option<u32> {
        match field_name {
            "source_id" => self.note_id.try_into().ok(),
            "target_id" => self.target_id.try_into().ok(),
            _ => None,
        }
    }

    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "target_type" => Some(self.relationship_type_value().to_owned()),
            _ => None,
        }
    }
}

pub static NOTE_REL_TABLE: RelationshipTable = RelationshipTable {
    name: "NOTE_TARGET",
    columns: kg_note_rel_columns!(kg_columns_array),
    from_to_pairs: &[
        (&NOTE_NODE_TABLE, &ISSUE_NODE_TABLE),
        (&NOTE_NODE_TABLE, &MERGE_REQUEST_NODE_TABLE),
    ],
};

pub static NAMESPACE_GRAPH_REL_TABLES: &[&RelationshipTable] = &[
    &GROUP_HIERARCHY_REL_TABLE,
    &GROUP_PROJECT_REL_TABLE,
    &PROJECT_ISSUE_REL_TABLE,
    &PROJECT_MR_REL_TABLE,
    &MR_CLOSES_ISSUE_REL_TABLE,
    &ISSUE_LINK_REL_TABLE,
    &NOTE_REL_TABLE,
];

/// Helper alias to simplify callers that want to generate record batches.
pub type GroupBatchConverter = ArrowBatchConverter;
pub type ProjectBatchConverter = ArrowBatchConverter;
pub type MergeRequestBatchConverter = ArrowBatchConverter;
pub type IssueBatchConverter = ArrowBatchConverter;
pub type NoteBatchConverter = ArrowBatchConverter;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traversal_formatting_is_stable() {
        let data = vec![1_i64, 42, 9001];
        assert_eq!(format_traversal_ids(&data), "1/42/9001/");
    }

    #[test]
    fn group_node_serializes_fields() {
        let node = GroupNode {
            namespace_id: 10,
            parent_id: Some(5),
            root_namespace_id: 5,
            traversal_path: Arc::from([5, 10]),
            name: Some("dev".into()),
            path: Some("dev".into()),
            full_path: Some("dev".into()),
            visibility_level: None,
            description: None,
            created_at: None,
            updated_at: None,
            namespace_type: None,
        };
        assert_eq!(node.get_i64_field("id"), Some(10));
        assert_eq!(node.get_i64_field("parent_id"), Some(5));
        assert_eq!(node.get_string_field("traversal_ids"), Some("5/10/".into()));
    }
}
