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
    ColumnSpec::new("head_pipeline_id", ColumnType::Int64, true),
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

pub static MERGE_REQUEST_REVIEWERS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("merge_request_id", ColumnType::Int64, true),
    ColumnSpec::new("user_id", ColumnType::Int64, true),
    ColumnSpec::new("state", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
];

pub static MERGE_REQUEST_REVIEWERS_TABLE: TableSpec = TableSpec {
    name: "merge_request_reviewers",
    primary_key: &["id"],
    columns: MERGE_REQUEST_REVIEWERS_COLUMNS,
    partition_columns: &["project_id"],
};

// ===== CI Domain Tables =====

pub static CI_PIPELINES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("ref", ColumnType::String, true),
    ColumnSpec::new("sha", ColumnType::String, true),
    ColumnSpec::new("before_sha", ColumnType::String, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("tag", ColumnType::Boolean, true),
    ColumnSpec::new("yaml_errors", ColumnType::String, true),
    ColumnSpec::new("committed_at", ColumnType::String, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("status", ColumnType::String, true),
    ColumnSpec::new("started_at", ColumnType::String, true),
    ColumnSpec::new("finished_at", ColumnType::String, true),
    ColumnSpec::new("duration", ColumnType::Int64, true),
    ColumnSpec::new("user_id", ColumnType::Int64, true),
    ColumnSpec::new("pipeline_schedule_id", ColumnType::Int64, true),
    ColumnSpec::new("source", ColumnType::Int64, true),
    ColumnSpec::new("config_source", ColumnType::Int64, true),
    ColumnSpec::new("protected", ColumnType::Boolean, true),
    ColumnSpec::new("failure_reason", ColumnType::Int64, true),
    ColumnSpec::new("iid", ColumnType::Int64, true),
    ColumnSpec::new("merge_request_id", ColumnType::Int64, true),
    ColumnSpec::new("external_pull_request_id", ColumnType::Int64, true),
    ColumnSpec::new("ci_ref_id", ColumnType::Int64, true),
    ColumnSpec::new("auto_canceled_by_id", ColumnType::Int64, true),
    ColumnSpec::new("auto_canceled_by_partition_id", ColumnType::Int64, true),
    ColumnSpec::new("trigger_id", ColumnType::Int64, true),
];

pub static CI_PIPELINES_TABLE: TableSpec = TableSpec {
    name: "p_ci_pipelines",
    primary_key: &["id", "partition_id"],
    columns: CI_PIPELINES_COLUMNS,
    partition_columns: &["project_id"],
};

pub static CI_STAGES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("status", ColumnType::Int64, true),
    ColumnSpec::new("position", ColumnType::Int64, true),
    ColumnSpec::new("pipeline_id", ColumnType::Int64, true),
];

pub static CI_STAGES_TABLE: TableSpec = TableSpec {
    name: "p_ci_stages",
    primary_key: &["id", "partition_id"],
    columns: CI_STAGES_COLUMNS,
    partition_columns: &["project_id"],
};

pub static CI_BUILDS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("status", ColumnType::String, true),
    ColumnSpec::new("finished_at", ColumnType::String, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("started_at", ColumnType::String, true),
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("allow_failure", ColumnType::Boolean, true),
    ColumnSpec::new("stage_idx", ColumnType::Int64, true),
    ColumnSpec::new("ref", ColumnType::String, true),
    ColumnSpec::new("type", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("erased_at", ColumnType::String, true),
    ColumnSpec::new("artifacts_expire_at", ColumnType::String, true),
    ColumnSpec::new("environment", ColumnType::String, true),
    ColumnSpec::new("when", ColumnType::String, true),
    ColumnSpec::new("queued_at", ColumnType::String, true),
    ColumnSpec::new("retried", ColumnType::Boolean, true),
    ColumnSpec::new("protected", ColumnType::Boolean, true),
    ColumnSpec::new("failure_reason", ColumnType::Int64, true),
    ColumnSpec::new("scheduled_at", ColumnType::String, true),
    ColumnSpec::new("token_encrypted", ColumnType::String, true),
    ColumnSpec::new("waiting_for_resource_at", ColumnType::String, true),
    ColumnSpec::new("processed", ColumnType::Boolean, true),
    ColumnSpec::new("scheduling_type", ColumnType::Int64, true),
    ColumnSpec::new("stage_id", ColumnType::Int64, true),
    ColumnSpec::new("auto_canceled_by_id", ColumnType::Int64, true),
    ColumnSpec::new("auto_canceled_by_partition_id", ColumnType::Int64, true),
    ColumnSpec::new("commit_id", ColumnType::Int64, true),
    ColumnSpec::new("erased_by_id", ColumnType::Int64, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("runner_id", ColumnType::Int64, true),
    ColumnSpec::new("upstream_pipeline_id", ColumnType::Int64, true),
    ColumnSpec::new("user_id", ColumnType::Int64, true),
    ColumnSpec::new("execution_config_id", ColumnType::Int64, true),
    ColumnSpec::new("upstream_pipeline_partition_id", ColumnType::Int64, true),
    ColumnSpec::new("timeout", ColumnType::Int64, true),
    ColumnSpec::new("timeout_source", ColumnType::Int64, true),
    ColumnSpec::new("exit_code", ColumnType::Int64, true),
    ColumnSpec::new("debug_trace_enabled", ColumnType::Boolean, true),
];

pub static CI_BUILDS_TABLE: TableSpec = TableSpec {
    name: "p_ci_builds",
    primary_key: &["id", "partition_id"],
    columns: CI_BUILDS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static CI_PIPELINE_VARIABLES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("key", ColumnType::String, false),
    ColumnSpec::new("value", ColumnType::String, true),
    ColumnSpec::new("encrypted_value", ColumnType::String, true),
    ColumnSpec::new("encrypted_value_salt", ColumnType::String, true),
    ColumnSpec::new("encrypted_value_iv", ColumnType::String, true),
    ColumnSpec::new("variable_type", ColumnType::Int64, true),
    ColumnSpec::new("raw", ColumnType::Boolean, true),
    ColumnSpec::new("pipeline_id", ColumnType::Int64, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
];

pub static CI_PIPELINE_VARIABLES_TABLE: TableSpec = TableSpec {
    name: "p_ci_pipeline_variables",
    primary_key: &["id", "partition_id"],
    columns: CI_PIPELINE_VARIABLES_COLUMNS,
    partition_columns: &["project_id"],
};

pub static CI_RUNNER_MACHINE_BUILDS_COLUMNS: &[ColumnSpec] =
    &[ColumnSpec::new("project_id", ColumnType::Int64, true)];

pub static CI_RUNNER_MACHINE_BUILDS_TABLE: TableSpec = TableSpec {
    name: "p_ci_runner_machine_builds",
    primary_key: &["build_id", "runner_machine_id", "partition_id"],
    columns: CI_RUNNER_MACHINE_BUILDS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static CI_RUNNING_BUILDS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("build_id", ColumnType::Int64, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("runner_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("runner_type", ColumnType::Int64, true),
    ColumnSpec::new("partition_id", ColumnType::Int64, true),
];

pub static CI_RUNNING_BUILDS_TABLE: TableSpec = TableSpec {
    name: "ci_running_builds",
    primary_key: &["id"],
    columns: CI_RUNNING_BUILDS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static CI_RUNNERS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("creator_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("contacted_at", ColumnType::String, true),
    ColumnSpec::new("token_expires_at", ColumnType::String, true),
    ColumnSpec::new("access_level", ColumnType::Int64, true),
    ColumnSpec::new("maximum_timeout", ColumnType::Int64, true),
    ColumnSpec::new("runner_type", ColumnType::Int64, true),
    ColumnSpec::new("registration_type", ColumnType::Int64, true),
    ColumnSpec::new("creation_state", ColumnType::Int64, true),
    ColumnSpec::new("active", ColumnType::Boolean, true),
    ColumnSpec::new("run_untagged", ColumnType::Boolean, true),
    ColumnSpec::new("locked", ColumnType::Boolean, true),
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("maintainer_note", ColumnType::String, true),
    ColumnSpec::new("organization_id", ColumnType::Int64, true),
];

pub static CI_RUNNERS_TABLE: TableSpec = TableSpec {
    name: "ci_runners",
    primary_key: &["id"],
    columns: CI_RUNNERS_COLUMNS,
    partition_columns: &[],
};

pub static CI_RUNNER_MACHINES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("runner_id", ColumnType::Int64, false),
    ColumnSpec::new("created_at", ColumnType::String, false),
    ColumnSpec::new("updated_at", ColumnType::String, false),
    ColumnSpec::new("contacted_at", ColumnType::String, true),
    ColumnSpec::new("creation_state", ColumnType::Int64, true),
    ColumnSpec::new("executor_type", ColumnType::Int64, true),
    ColumnSpec::new("runner_type", ColumnType::Int64, true),
    ColumnSpec::new("config", ColumnType::String, true),
    ColumnSpec::new("system_xid", ColumnType::String, false),
    ColumnSpec::new("platform", ColumnType::String, true),
    ColumnSpec::new("architecture", ColumnType::String, true),
    ColumnSpec::new("revision", ColumnType::String, true),
    ColumnSpec::new("ip_address", ColumnType::String, true),
    ColumnSpec::new("version", ColumnType::String, true),
    ColumnSpec::new("runtime_features", ColumnType::String, true),
    ColumnSpec::new("organization_id", ColumnType::Int64, true),
    ColumnSpec::new("labels", ColumnType::String, true),
];

pub static CI_RUNNER_MACHINES_TABLE: TableSpec = TableSpec {
    name: "ci_runner_machines",
    primary_key: &["id"],
    columns: CI_RUNNER_MACHINES_COLUMNS,
    partition_columns: &[],
};

pub static CI_RUNNER_PROJECTS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("runner_id", ColumnType::Int64, false),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
];

pub static CI_RUNNER_PROJECTS_TABLE: TableSpec = TableSpec {
    name: "ci_runner_projects",
    primary_key: &["id"],
    columns: CI_RUNNER_PROJECTS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static CI_RUNNER_NAMESPACES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("runner_id", ColumnType::Int64, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
];

pub static CI_RUNNER_NAMESPACES_TABLE: TableSpec = TableSpec {
    name: "ci_runner_namespaces",
    primary_key: &["id"],
    columns: CI_RUNNER_NAMESPACES_COLUMNS,
    partition_columns: &["namespace_id"],
};

pub static CI_RUNNER_TAGGINGS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("tag_id", ColumnType::Int64, false),
    ColumnSpec::new("runner_id", ColumnType::Int64, false),
    ColumnSpec::new("runner_type", ColumnType::Int64, false),
    ColumnSpec::new("organization_id", ColumnType::Int64, true),
    ColumnSpec::new("tag_name", ColumnType::String, true),
];

pub static CI_RUNNER_TAGGINGS_TABLE: TableSpec = TableSpec {
    name: "ci_runner_taggings",
    primary_key: &["id"],
    columns: CI_RUNNER_TAGGINGS_COLUMNS,
    partition_columns: &[],
};

pub static CI_PIPELINE_METADATA_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("project_id", ColumnType::Int64, false),
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("auto_cancel_on_new_commit", ColumnType::Int64, true),
    ColumnSpec::new("auto_cancel_on_job_failure", ColumnType::Int64, true),
];

pub static CI_PIPELINE_METADATA_TABLE: TableSpec = TableSpec {
    name: "ci_pipeline_metadata",
    primary_key: &["pipeline_id", "partition_id"],
    columns: CI_PIPELINE_METADATA_COLUMNS,
    partition_columns: &["project_id"],
};

// ===== Vulnerability Domain Tables =====

pub static VULNERABILITIES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("project_id", ColumnType::Int64, false),
    ColumnSpec::new("author_id", ColumnType::Int64, false),
    ColumnSpec::new("created_at", ColumnType::String, false),
    ColumnSpec::new("updated_at", ColumnType::String, false),
    ColumnSpec::new("title", ColumnType::String, false),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("state", ColumnType::Int64, false),
    ColumnSpec::new("severity", ColumnType::Int64, false),
    ColumnSpec::new("severity_overridden", ColumnType::Boolean, true),
    ColumnSpec::new("resolved_by_id", ColumnType::Int64, true),
    ColumnSpec::new("resolved_at", ColumnType::String, true),
    ColumnSpec::new("report_type", ColumnType::Int64, false),
    ColumnSpec::new("confirmed_by_id", ColumnType::Int64, true),
    ColumnSpec::new("confirmed_at", ColumnType::String, true),
    ColumnSpec::new("dismissed_at", ColumnType::String, true),
    ColumnSpec::new("dismissed_by_id", ColumnType::Int64, true),
    ColumnSpec::new("detected_at", ColumnType::String, true),
    ColumnSpec::new("finding_id", ColumnType::Int64, true),
    ColumnSpec::new("resolved_on_default_branch", ColumnType::Boolean, true),
    ColumnSpec::new("present_on_default_branch", ColumnType::Boolean, true),
    ColumnSpec::new("auto_resolved", ColumnType::Boolean, true),
];

pub static VULNERABILITIES_TABLE: TableSpec = TableSpec {
    name: "vulnerabilities",
    primary_key: &["id"],
    columns: VULNERABILITIES_COLUMNS,
    partition_columns: &["project_id"],
};

pub static VULNERABILITY_OCCURRENCES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("created_at", ColumnType::String, false),
    ColumnSpec::new("updated_at", ColumnType::String, false),
    ColumnSpec::new("severity", ColumnType::Int64, false),
    ColumnSpec::new("report_type", ColumnType::Int64, false),
    ColumnSpec::new("project_id", ColumnType::Int64, false),
    ColumnSpec::new("scanner_id", ColumnType::Int64, false),
    ColumnSpec::new("primary_identifier_id", ColumnType::Int64, false),
    ColumnSpec::new("name", ColumnType::String, false),
    ColumnSpec::new("vulnerability_id", ColumnType::Int64, true),
    ColumnSpec::new("details", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("solution", ColumnType::String, true),
    ColumnSpec::new("cve", ColumnType::String, true),
    ColumnSpec::new("detection_method", ColumnType::Int64, false),
    ColumnSpec::new("uuid", ColumnType::String, false),
    ColumnSpec::new("initial_pipeline_id", ColumnType::Int64, true),
    ColumnSpec::new("latest_pipeline_id", ColumnType::Int64, true),
    ColumnSpec::new("detected_at", ColumnType::String, true),
    ColumnSpec::new("new_uuid", ColumnType::String, true),
    ColumnSpec::new(
        "security_project_tracked_context_id",
        ColumnType::Int64,
        true,
    ),
];

pub static VULNERABILITY_OCCURRENCES_TABLE: TableSpec = TableSpec {
    name: "vulnerability_occurrences",
    primary_key: &["id"],
    columns: VULNERABILITY_OCCURRENCES_COLUMNS,
    partition_columns: &["project_id"],
};

pub static VULNERABILITY_SCANNERS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("created_at", ColumnType::String, false),
    ColumnSpec::new("updated_at", ColumnType::String, false),
    ColumnSpec::new("project_id", ColumnType::Int64, false),
    ColumnSpec::new("external_id", ColumnType::String, false),
    ColumnSpec::new("name", ColumnType::String, false),
    ColumnSpec::new("vendor", ColumnType::String, false),
];

pub static VULNERABILITY_SCANNERS_TABLE: TableSpec = TableSpec {
    name: "vulnerability_scanners",
    primary_key: &["id"],
    columns: VULNERABILITY_SCANNERS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static VULNERABILITY_IDENTIFIERS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("created_at", ColumnType::String, false),
    ColumnSpec::new("updated_at", ColumnType::String, false),
    ColumnSpec::new("project_id", ColumnType::Int64, false),
    ColumnSpec::new("external_type", ColumnType::String, false),
    ColumnSpec::new("external_id", ColumnType::String, false),
    ColumnSpec::new("name", ColumnType::String, false),
    ColumnSpec::new("url", ColumnType::String, true),
];

pub static VULNERABILITY_IDENTIFIERS_TABLE: TableSpec = TableSpec {
    name: "vulnerability_identifiers",
    primary_key: &["id"],
    columns: VULNERABILITY_IDENTIFIERS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static VULNERABILITY_FEEDBACK_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("created_at", ColumnType::String, false),
    ColumnSpec::new("updated_at", ColumnType::String, false),
    ColumnSpec::new("feedback_type", ColumnType::Int64, false),
    ColumnSpec::new("category", ColumnType::Int64, false),
    ColumnSpec::new("project_id", ColumnType::Int64, false),
    ColumnSpec::new("author_id", ColumnType::Int64, false),
    ColumnSpec::new("issue_id", ColumnType::Int64, true),
    ColumnSpec::new("merge_request_id", ColumnType::Int64, true),
    ColumnSpec::new("comment_author_id", ColumnType::Int64, true),
    ColumnSpec::new("comment", ColumnType::String, true),
    ColumnSpec::new("comment_timestamp", ColumnType::String, true),
    ColumnSpec::new("finding_uuid", ColumnType::String, true),
    ColumnSpec::new("dismissal_reason", ColumnType::Int64, true),
    ColumnSpec::new("migrated_to_state_transition", ColumnType::Boolean, true),
    ColumnSpec::new("pipeline_id", ColumnType::Int64, true),
];

pub static VULNERABILITY_FEEDBACK_TABLE: TableSpec = TableSpec {
    name: "vulnerability_feedback",
    primary_key: &["id"],
    columns: VULNERABILITY_FEEDBACK_COLUMNS,
    partition_columns: &["project_id"],
};

pub static VULNERABILITY_MERGE_REQUEST_LINKS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("vulnerability_id", ColumnType::Int64, false),
    ColumnSpec::new("merge_request_id", ColumnType::Int64, false),
    ColumnSpec::new("created_at", ColumnType::String, false),
    ColumnSpec::new("updated_at", ColumnType::String, false),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("vulnerability_occurrence_id", ColumnType::Int64, true),
];

pub static VULNERABILITY_MERGE_REQUEST_LINKS_TABLE: TableSpec = TableSpec {
    name: "vulnerability_merge_request_links",
    primary_key: &["id"],
    columns: VULNERABILITY_MERGE_REQUEST_LINKS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static VULNERABILITY_ISSUE_LINKS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("vulnerability_id", ColumnType::Int64, false),
    ColumnSpec::new("issue_id", ColumnType::Int64, false),
    ColumnSpec::new("link_type", ColumnType::Int64, false),
    ColumnSpec::new("created_at", ColumnType::String, false),
    ColumnSpec::new("updated_at", ColumnType::String, false),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("vulnerability_occurrence_id", ColumnType::Int64, true),
];

pub static VULNERABILITY_ISSUE_LINKS_TABLE: TableSpec = TableSpec {
    name: "vulnerability_issue_links",
    primary_key: &["id"],
    columns: VULNERABILITY_ISSUE_LINKS_COLUMNS,
    partition_columns: &["project_id"],
};

pub static VULNERABILITY_READS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("vulnerability_id", ColumnType::Int64, false),
    ColumnSpec::new("project_id", ColumnType::Int64, false),
    ColumnSpec::new("scanner_id", ColumnType::Int64, false),
    ColumnSpec::new("report_type", ColumnType::Int64, false),
    ColumnSpec::new("severity", ColumnType::Int64, false),
    ColumnSpec::new("state", ColumnType::Int64, false),
    ColumnSpec::new("has_issues", ColumnType::Boolean, false),
    ColumnSpec::new("resolved_on_default_branch", ColumnType::Boolean, false),
    ColumnSpec::new("uuid", ColumnType::String, false),
    ColumnSpec::new("has_merge_request", ColumnType::Boolean, false),
    ColumnSpec::new("has_remediations", ColumnType::Boolean, false),
    ColumnSpec::new("created_at", ColumnType::String, false),
    ColumnSpec::new("updated_at", ColumnType::String, false),
    ColumnSpec::new("traversal_ids", ColumnType::Int64List, true),
];

pub static VULNERABILITY_READS_TABLE: TableSpec = TableSpec {
    name: "vulnerability_reads",
    primary_key: &["id"],
    columns: VULNERABILITY_READS_COLUMNS,
    partition_columns: &["project_id"],
};
