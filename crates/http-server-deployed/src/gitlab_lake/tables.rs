use crate::gitlab_lake::delta_writer::TableSpec;
use crate::gitlab_lake::delta_writer::{ColumnSpec, ColumnType};

pub static USERS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("username", ColumnType::String, true),
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("email", ColumnType::String, true),
    ColumnSpec::new("state", ColumnType::String, true),
    ColumnSpec::new("admin", ColumnType::Boolean, true),
    ColumnSpec::new("organization_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
];

pub static USERS_TABLE: TableSpec = TableSpec {
    name: "users",
    primary_key: &["id"],
    columns: USERS_COLUMNS,
    partition_columns: &[],
};

pub static NAMESPACES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("path", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("type", ColumnType::String, true),
    ColumnSpec::new("visibility_level", ColumnType::Int64, true),
    ColumnSpec::new("traversal_ids", ColumnType::Int64List, false),
    ColumnSpec::new("parent_id", ColumnType::Int64, true),
    ColumnSpec::new("organization_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
];

pub static NAMESPACES_TABLE: TableSpec = TableSpec {
    name: "namespaces",
    primary_key: &["id"],
    columns: NAMESPACES_COLUMNS,
    partition_columns: &[],
};

pub static PROJECTS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("path", ColumnType::String, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
    ColumnSpec::new("visibility_level", ColumnType::Int64, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("archived", ColumnType::Boolean, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("last_activity_at", ColumnType::String, true),
];

pub static PROJECTS_TABLE: TableSpec = TableSpec {
    name: "projects",
    primary_key: &["id"],
    columns: PROJECTS_COLUMNS,
    partition_columns: &[],
};

pub static ISSUES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("title", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
    ColumnSpec::new("author_id", ColumnType::Int64, true),
    ColumnSpec::new("state_id", ColumnType::Int64, true),
    ColumnSpec::new("iid", ColumnType::Int64, true),
    ColumnSpec::new("confidential", ColumnType::Boolean, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("closed_at", ColumnType::String, true),
    ColumnSpec::new("closed_by_id", ColumnType::Int64, true),
    ColumnSpec::new("due_date", ColumnType::String, true),
];

pub static ISSUES_TABLE: TableSpec = TableSpec {
    name: "issues",
    primary_key: &["id"],
    columns: ISSUES_COLUMNS,
    partition_columns: &["namespace_id"],
};

pub static MERGE_REQUESTS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("title", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("target_project_id", ColumnType::Int64, true),
    ColumnSpec::new("source_project_id", ColumnType::Int64, true),
    ColumnSpec::new("author_id", ColumnType::Int64, true),
    ColumnSpec::new("state_id", ColumnType::Int64, true),
    ColumnSpec::new("iid", ColumnType::Int64, true),
    ColumnSpec::new("draft", ColumnType::Boolean, true),
    ColumnSpec::new("source_branch", ColumnType::String, true),
    ColumnSpec::new("target_branch", ColumnType::String, true),
    ColumnSpec::new("merge_status", ColumnType::String, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("merged_at", ColumnType::String, true),
];

pub static MERGE_REQUESTS_TABLE: TableSpec = TableSpec {
    name: "merge_requests",
    primary_key: &["id"],
    columns: MERGE_REQUESTS_COLUMNS,
    partition_columns: &["target_project_id"],
};

pub static EPICS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("group_id", ColumnType::Int64, true),
    ColumnSpec::new("author_id", ColumnType::Int64, true),
    ColumnSpec::new("assignee_id", ColumnType::Int64, true),
    ColumnSpec::new("iid", ColumnType::Int64, true),
    ColumnSpec::new("title", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("state_id", ColumnType::Int64, true),
    ColumnSpec::new("parent_id", ColumnType::Int64, true),
    ColumnSpec::new("confidential", ColumnType::Boolean, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("closed_at", ColumnType::String, true),
    ColumnSpec::new("start_date", ColumnType::String, true),
    ColumnSpec::new("end_date", ColumnType::String, true),
    ColumnSpec::new("color", ColumnType::String, true),
    ColumnSpec::new("issue_id", ColumnType::Int64, true),
    ColumnSpec::new("work_item_parent_link_id", ColumnType::Int64, true),
];

pub static EPICS_TABLE: TableSpec = TableSpec {
    name: "epics",
    primary_key: &["id"],
    columns: EPICS_COLUMNS,
    partition_columns: &["group_id"],
};

pub static EPIC_ISSUES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("epic_id", ColumnType::Int64, true),
    ColumnSpec::new("issue_id", ColumnType::Int64, true),
    ColumnSpec::new("relative_position", ColumnType::Int64, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
    ColumnSpec::new("work_item_parent_link_id", ColumnType::Int64, true),
];

pub static EPIC_ISSUES_TABLE: TableSpec = TableSpec {
    name: "epic_issues",
    primary_key: &["id"],
    columns: EPIC_ISSUES_COLUMNS,
    partition_columns: &["namespace_id"],
};

pub static EPIC_USER_MENTIONS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("epic_id", ColumnType::Int64, true),
    ColumnSpec::new("mentioned_users_ids", ColumnType::Int64List, true),
    ColumnSpec::new("mentioned_projects_ids", ColumnType::Int64List, true),
    ColumnSpec::new("mentioned_groups_ids", ColumnType::Int64List, true),
    ColumnSpec::new("note_id", ColumnType::Int64, true),
    ColumnSpec::new("group_id", ColumnType::Int64, true),
];

pub static EPIC_USER_MENTIONS_TABLE: TableSpec = TableSpec {
    name: "epic_user_mentions",
    primary_key: &["id"],
    columns: EPIC_USER_MENTIONS_COLUMNS,
    partition_columns: &["group_id"],
};

pub static RELATED_EPIC_LINKS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("source_id", ColumnType::Int64, true),
    ColumnSpec::new("target_id", ColumnType::Int64, true),
    ColumnSpec::new("link_type", ColumnType::Int64, true),
    ColumnSpec::new("group_id", ColumnType::Int64, true),
    ColumnSpec::new("issue_link_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
];

pub static RELATED_EPIC_LINKS_TABLE: TableSpec = TableSpec {
    name: "related_epic_links",
    primary_key: &["id"],
    columns: RELATED_EPIC_LINKS_COLUMNS,
    partition_columns: &["group_id"],
};

pub static EVENTS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("author_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("action", ColumnType::Int64, true),
    ColumnSpec::new("target_type", ColumnType::String, true),
    ColumnSpec::new("target_id", ColumnType::Int64, true),
    ColumnSpec::new("group_id", ColumnType::Int64, true),
    ColumnSpec::new("personal_namespace_id", ColumnType::Int64, true),
];

pub static EVENTS_TABLE: TableSpec = TableSpec {
    name: "events",
    primary_key: &["id"],
    columns: EVENTS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static PUSH_EVENT_PAYLOADS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("event_id", ColumnType::Int64, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("commit_count", ColumnType::Int64, true),
    ColumnSpec::new("action", ColumnType::Int64, true),
    ColumnSpec::new("ref_type", ColumnType::Int64, true),
    ColumnSpec::new("commit_from", ColumnType::String, true),
    ColumnSpec::new("commit_to", ColumnType::String, true),
    ColumnSpec::new("ref", ColumnType::String, true),
    ColumnSpec::new("commit_title", ColumnType::String, true),
    ColumnSpec::new("ref_count", ColumnType::Int64, true),
];

pub static PUSH_EVENT_PAYLOADS_TABLE: TableSpec = TableSpec {
    name: "push_event_payloads",
    primary_key: &["event_id"],
    columns: PUSH_EVENT_PAYLOADS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static MR_CLOSES_ISSUES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("merge_request_id", ColumnType::Int64, true),
    ColumnSpec::new("issue_id", ColumnType::Int64, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("from_mr_description", ColumnType::Boolean, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
];

pub static MR_CLOSES_ISSUES_TABLE: TableSpec = TableSpec {
    name: "merge_requests_closing_issues",
    primary_key: &["id"],
    columns: MR_CLOSES_ISSUES_COLUMNS,
    partition_columns: &["project_id"],
};

pub static ISSUE_LINKS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("source_id", ColumnType::Int64, true),
    ColumnSpec::new("target_id", ColumnType::Int64, true),
    ColumnSpec::new("link_type", ColumnType::Int64, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
];

pub static ISSUE_LINKS_TABLE: TableSpec = TableSpec {
    name: "issue_links",
    primary_key: &["id"],
    columns: ISSUE_LINKS_COLUMNS,
    partition_columns: &["namespace_id"],
};

pub static NOTES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("note", ColumnType::String, true),
    ColumnSpec::new("noteable_type", ColumnType::String, true),
    ColumnSpec::new("noteable_id", ColumnType::Int64, true),
    ColumnSpec::new("author_id", ColumnType::Int64, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
    ColumnSpec::new("system", ColumnType::Boolean, true),
    ColumnSpec::new("confidential", ColumnType::Boolean, true),
    ColumnSpec::new("internal", ColumnType::Boolean, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
];

pub static NOTES_TABLE: TableSpec = TableSpec {
    name: "notes",
    primary_key: &["id"],
    columns: NOTES_COLUMNS,
    partition_columns: &["namespace_id"],
};

pub static MEMBERS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("access_level", ColumnType::Int64, false),
    ColumnSpec::new("source_id", ColumnType::Int64, false),
    ColumnSpec::new("source_type", ColumnType::String, false),
    ColumnSpec::new("user_id", ColumnType::Int64, true),
    ColumnSpec::new("notification_level", ColumnType::Int64, false),
    ColumnSpec::new("type", ColumnType::String, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("created_by_id", ColumnType::Int64, true),
    ColumnSpec::new("invite_email", ColumnType::String, true),
    ColumnSpec::new("invite_accepted_at", ColumnType::String, true),
    ColumnSpec::new("requested_at", ColumnType::String, true),
    ColumnSpec::new("expires_at", ColumnType::String, true),
    ColumnSpec::new("state", ColumnType::Int64, true),
    ColumnSpec::new("member_namespace_id", ColumnType::Int64, true),
];

pub static MEMBERS_TABLE: TableSpec = TableSpec {
    name: "members",
    primary_key: &["id"],
    columns: MEMBERS_COLUMNS,
    partition_columns: &[],
};

pub static ISSUE_ASSIGNEES_COLUMNS: &[ColumnSpec] =
    &[ColumnSpec::new("namespace_id", ColumnType::Int64, true)];

pub static ISSUE_ASSIGNEES_TABLE: TableSpec = TableSpec {
    name: "issue_assignees",
    primary_key: &["issue_id", "user_id"],
    columns: ISSUE_ASSIGNEES_COLUMNS,
    partition_columns: &[],
};

pub static MERGE_REQUEST_ASSIGNEES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("merge_request_id", ColumnType::Int64, false),
    ColumnSpec::new("user_id", ColumnType::Int64, false),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
];

pub static MERGE_REQUEST_ASSIGNEES_TABLE: TableSpec = TableSpec {
    name: "merge_request_assignees",
    primary_key: &["id"],
    columns: MERGE_REQUEST_ASSIGNEES_COLUMNS,
    partition_columns: &[],
};
