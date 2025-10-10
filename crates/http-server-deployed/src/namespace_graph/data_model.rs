use database::schema::types::{ColumnDefinition, NodeTable, RelationshipTable};

pub const VISIBILITY_LEVEL_VALUES: &[(i64, &str)] =
    &[(0, "private"), (10, "internal"), (20, "public")];

pub const ISSUABLE_STATE_VALUES: &[(i64, &str)] =
    &[(1, "opened"), (2, "closed"), (3, "merged"), (4, "locked")];

pub const ISSUE_LINK_TYPE_VALUES: &[(i64, &str)] = &[(0, "relates_to"), (1, "blocks")];

#[allow(dead_code)]
pub const EVENT_ACTION_VALUES: &[(i64, &str)] = &[
    (1, "created"),
    (2, "updated"),
    (3, "closed"),
    (4, "reopened"),
    (5, "pushed"),
    (6, "commented"),
    (7, "merged"),
    (8, "joined"),
    (9, "left"),
    (10, "destroyed"),
    (11, "expired"),
    (12, "approved"),
];

#[allow(dead_code)]
pub const PUSH_EVENT_ACTION_VALUES: &[(i64, &str)] =
    &[(0, "created"), (1, "removed"), (2, "pushed")];

#[allow(dead_code)]
pub const PUSH_EVENT_REF_TYPE_VALUES: &[(i64, &str)] = &[(0, "branch"), (1, "tag")];

pub const ACCESS_LEVEL_VALUES: &[(i64, &str)] = &[
    (0, "none"),
    (5, "minimal_access"),
    (10, "guest"),
    (15, "planner"),
    (20, "reporter"),
    (30, "developer"),
    (40, "maintainer"),
    (50, "owner"),
];

pub const MEMBER_STATE_VALUES: &[(i64, &str)] = &[(0, "active"), (1, "awaiting")];

#[allow(dead_code)]
pub const NOTIFICATION_LEVEL_VALUES: &[(i64, &str)] = &[
    (0, "disabled"),
    (1, "participating"),
    (2, "watch"),
    (3, "global"),
    (4, "mention"),
    (5, "custom"),
];

pub const MR_REVIEWER_STATE_VALUES: &[(i64, &str)] = &[
    (0, "unreviewed"),
    (1, "reviewed"),
    (2, "requested_changes"),
    (3, "approved"),
    (4, "unapproved"),
    (5, "review_started"),
];

// ====== Group Node (renamed to gl_group) ======
pub static GROUP_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("group_id").int64().primary_key(),
    ColumnDefinition::new("full_path").string().nullable(),
    ColumnDefinition::new("parent_id").int64().nullable(),
    ColumnDefinition::new("root_namespace_id").int64(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("visibility_level")
        .string()
        .nullable()
        .with_enum_mapping(VISIBILITY_LEVEL_VALUES, "unknown"),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static GROUP_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_group",
    parquet_filename: "groups.parquet",
    columns: GROUP_NODE_COLUMNS,
};

pub static PARENT_GROUP_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PARENT_GROUP",
    columns: &[],
    from_to_pairs: &[(&GROUP_NODE_TABLE, &GROUP_NODE_TABLE)],
    use_int64_ids: true,
};

// ====== Project Node (renamed to gl_project) ======
pub static PROJECT_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("full_path").string().nullable(),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("visibility_level")
        .string()
        .nullable()
        .with_enum_mapping(VISIBILITY_LEVEL_VALUES, "unknown"),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
    ColumnDefinition::new("namespace_id").int64(),
];

pub static PROJECT_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_project",
    parquet_filename: "projects.parquet",
    columns: PROJECT_NODE_COLUMNS,
};

pub static PROJECT_TO_GROUP_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PROJECT_TO_GROUP",
    columns: &[],
    from_to_pairs: &[(&PROJECT_NODE_TABLE, &GROUP_NODE_TABLE)],
    use_int64_ids: true,
};

// ====== Branch Node ======
pub static BRANCH_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("project_full_path")
        .string()
        .nullable(),
    ColumnDefinition::new("name").string(),
    ColumnDefinition::new("head_sha").string().nullable(),
];

pub static BRANCH_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_branch",
    parquet_filename: "branches.parquet",
    columns: BRANCH_NODE_COLUMNS,
};

// ====== Issue Node (description moved to separate node) ======
pub static ISSUE_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("iid").int64(),
    ColumnDefinition::new("title").string().nullable(),
    ColumnDefinition::new("state_id")
        .string()
        .with_enum_mapping(ISSUABLE_STATE_VALUES, "unknown"),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("project_full_path")
        .string()
        .nullable(),
    ColumnDefinition::new("author_id").int64().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
    ColumnDefinition::new("closed_at").timestamp().nullable(),
];

pub static ISSUE_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_issue",
    parquet_filename: "issues.parquet",
    columns: ISSUE_NODE_COLUMNS,
};

// ====== Issue Description Node ======
pub static ISSUE_DESCRIPTION_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("issue_id").int64().primary_key(),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static ISSUE_DESCRIPTION_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_issue_description",
    parquet_filename: "issue_descriptions.parquet",
    columns: ISSUE_DESCRIPTION_NODE_COLUMNS,
};

// ====== MergeRequest Node (description moved to separate node) ======
pub static MERGE_REQUEST_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("iid").int64(),
    ColumnDefinition::new("title").string().nullable(),
    ColumnDefinition::new("state_id")
        .string()
        .with_enum_mapping(ISSUABLE_STATE_VALUES, "unknown"),
    ColumnDefinition::new("target_project_id").int64(),
    ColumnDefinition::new("project_full_path")
        .string()
        .nullable(),
    ColumnDefinition::new("source_project_id")
        .int64()
        .nullable(),
    ColumnDefinition::new("author_id").int64().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
    ColumnDefinition::new("merged_at").timestamp().nullable(),
];

pub static MERGE_REQUEST_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_mr",
    parquet_filename: "merge_requests.parquet",
    columns: MERGE_REQUEST_NODE_COLUMNS,
};

// ====== MergeRequest Description Node ======
pub static MR_DESCRIPTION_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("merge_request_id")
        .int64()
        .primary_key(),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static MR_DESCRIPTION_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_mr_description",
    parquet_filename: "mr_descriptions.parquet",
    columns: MR_DESCRIPTION_NODE_COLUMNS,
};

// ====== Epic Node ======
pub static EPIC_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("iid").int64(),
    ColumnDefinition::new("title").string().nullable(),
    ColumnDefinition::new("state_id")
        .string()
        .with_enum_mapping(ISSUABLE_STATE_VALUES, "unknown"),
    ColumnDefinition::new("group_id").int64(),
    ColumnDefinition::new("group_full_path").string().nullable(),
    ColumnDefinition::new("author_id").int64().nullable(),
    ColumnDefinition::new("assignee_id").int64().nullable(),
    ColumnDefinition::new("confidential").boolean(),
    ColumnDefinition::new("color").string().nullable(),
    ColumnDefinition::new("start_date").string().nullable(),
    ColumnDefinition::new("end_date").string().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
    ColumnDefinition::new("closed_at").timestamp().nullable(),
];

pub static EPIC_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_epic",
    parquet_filename: "epics.parquet",
    columns: EPIC_NODE_COLUMNS,
};

// ====== Epic Description Node ======
pub static EPIC_DESCRIPTION_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("epic_id").int64().primary_key(),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static EPIC_DESCRIPTION_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_epic_description",
    parquet_filename: "epic_descriptions.parquet",
    columns: EPIC_DESCRIPTION_NODE_COLUMNS,
};

// ====== Issue Notes Node ======
pub static ISSUE_NOTES_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("note").string().nullable(),
    ColumnDefinition::new("noteable_id").int64(),
    ColumnDefinition::new("author_id").int64().nullable(),
    ColumnDefinition::new("system").boolean(),
    ColumnDefinition::new("internal").boolean(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static ISSUE_NOTES_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_issue_note",
    parquet_filename: "issue_notes.parquet",
    columns: ISSUE_NOTES_NODE_COLUMNS,
};

// ====== MR Notes Node ======
pub static MR_NOTES_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("note").string().nullable(),
    ColumnDefinition::new("noteable_id").int64(),
    ColumnDefinition::new("author_id").int64().nullable(),
    ColumnDefinition::new("system").boolean(),
    ColumnDefinition::new("internal").boolean(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static MR_NOTES_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_mr_note",
    parquet_filename: "mr_notes.parquet",
    columns: MR_NOTES_NODE_COLUMNS,
};

// ====== CI Pipeline Node ======
pub static CI_PIPELINE_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("partition_id").int64(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("project_full_path")
        .string()
        .nullable(),
    ColumnDefinition::new("status").string().nullable(),
    ColumnDefinition::new("source").string().nullable(),
    ColumnDefinition::new("config_source").string().nullable(),
    ColumnDefinition::new("user_id").int64().nullable(),
    ColumnDefinition::new("ref").string().nullable(),
    ColumnDefinition::new("sha").string().nullable(),
    ColumnDefinition::new("before_sha").string().nullable(),
    ColumnDefinition::new("duration").int64().nullable(),
    ColumnDefinition::new("tag").boolean().nullable(),
    ColumnDefinition::new("yaml_errors").string().nullable(),
    ColumnDefinition::new("started_at").timestamp().nullable(),
    ColumnDefinition::new("finished_at").timestamp().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
    ColumnDefinition::new("iid").int64().nullable(),
    ColumnDefinition::new("merge_request_id").int64().nullable(),
    ColumnDefinition::new("pipeline_schedule_id")
        .int64()
        .nullable(),
    ColumnDefinition::new("metadata_name").string().nullable(),
    ColumnDefinition::new("auto_cancel_on_new_commit")
        .string()
        .nullable(),
    ColumnDefinition::new("auto_cancel_on_job_failure")
        .string()
        .nullable(),
];

pub static CI_PIPELINE_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_ci_pipeline",
    parquet_filename: "ci_pipelines.parquet",
    columns: CI_PIPELINE_NODE_COLUMNS,
};

// ====== CI Stage Node ======
pub static CI_STAGE_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("partition_id").int64(),
    ColumnDefinition::new("pipeline_id").int64(),
    ColumnDefinition::new("pipeline_partition_id").int64(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("status").string().nullable(),
    ColumnDefinition::new("position").int64().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static CI_STAGE_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_ci_stage",
    parquet_filename: "ci_stages.parquet",
    columns: CI_STAGE_NODE_COLUMNS,
};

// ====== CI Job Node ======
pub static CI_JOB_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("partition_id").int64(),
    ColumnDefinition::new("pipeline_id").int64(),
    ColumnDefinition::new("pipeline_partition_id").int64(),
    ColumnDefinition::new("stage_id").int64().nullable(),
    ColumnDefinition::new("stage_partition_id")
        .int64()
        .nullable(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("project_full_path")
        .string()
        .nullable(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("status").string().nullable(),
    ColumnDefinition::new("allow_failure").boolean().nullable(),
    ColumnDefinition::new("execution_condition")
        .string()
        .nullable(),
    ColumnDefinition::new("queued_at").timestamp().nullable(),
    ColumnDefinition::new("started_at").timestamp().nullable(),
    ColumnDefinition::new("finished_at").timestamp().nullable(),
    ColumnDefinition::new("erased_at").timestamp().nullable(),
    ColumnDefinition::new("retried").boolean().nullable(),
    ColumnDefinition::new("failure_reason").string().nullable(),
    ColumnDefinition::new("scheduled_at").timestamp().nullable(),
    ColumnDefinition::new("user_id").int64().nullable(),
    ColumnDefinition::new("runner_id").int64().nullable(),
    ColumnDefinition::new("auto_canceled_by_id")
        .int64()
        .nullable(),
];

pub static CI_JOB_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_ci_job",
    parquet_filename: "ci_jobs.parquet",
    columns: CI_JOB_NODE_COLUMNS,
};

// ====== CI Pipeline Variable Node ======
pub static CI_PIPELINE_VARIABLE_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("pipeline_id").int64(),
    ColumnDefinition::new("pipeline_partition_id").int64(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("key").string(),
    ColumnDefinition::new("value").string().nullable(),
    ColumnDefinition::new("raw").boolean().nullable(),
    ColumnDefinition::new("variable_type").string().nullable(),
];

pub static CI_PIPELINE_VARIABLE_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_ci_pipeline_variable",
    parquet_filename: "ci_pipeline_variables.parquet",
    columns: CI_PIPELINE_VARIABLE_NODE_COLUMNS,
};

// ====== CI Runner Node ======
pub static CI_RUNNER_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("runner_type").string().nullable(),
    ColumnDefinition::new("access_level").string().nullable(),
    ColumnDefinition::new("creation_state").string().nullable(),
    ColumnDefinition::new("registration_type")
        .string()
        .nullable(),
    ColumnDefinition::new("active").boolean().nullable(),
    ColumnDefinition::new("run_untagged").boolean().nullable(),
    ColumnDefinition::new("locked").boolean().nullable(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("maintainer_note").string().nullable(),
    ColumnDefinition::new("maximum_timeout").int64().nullable(),
    ColumnDefinition::new("creator_id").int64().nullable(),
    ColumnDefinition::new("organization_id").int64().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
    ColumnDefinition::new("contacted_at").timestamp().nullable(),
    ColumnDefinition::new("token_expires_at")
        .timestamp()
        .nullable(),
];

pub static CI_RUNNER_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_ci_runner",
    parquet_filename: "ci_runners.parquet",
    columns: CI_RUNNER_NODE_COLUMNS,
};

// ====== CI Runner Machine Node ======
pub static CI_RUNNER_MACHINE_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("runner_id").int64(),
    ColumnDefinition::new("runner_type").string().nullable(),
    ColumnDefinition::new("executor_type").string().nullable(),
    ColumnDefinition::new("creation_state").string().nullable(),
    ColumnDefinition::new("system_xid").string(),
    ColumnDefinition::new("platform").string().nullable(),
    ColumnDefinition::new("architecture").string().nullable(),
    ColumnDefinition::new("revision").string().nullable(),
    ColumnDefinition::new("ip_address").string().nullable(),
    ColumnDefinition::new("version").string().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
    ColumnDefinition::new("contacted_at").timestamp().nullable(),
    ColumnDefinition::new("organization_id").int64().nullable(),
];

pub static CI_RUNNER_MACHINE_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_ci_runner_machine",
    parquet_filename: "ci_runner_machines.parquet",
    columns: CI_RUNNER_MACHINE_NODE_COLUMNS,
};

// ====== Vulnerability Nodes ======
pub static VULNERABILITY_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("title").string().nullable(),
    ColumnDefinition::new("severity").string().nullable(),
    ColumnDefinition::new("state").string().nullable(),
    ColumnDefinition::new("report_type").string().nullable(),
    ColumnDefinition::new("author_id").int64().nullable(),
    ColumnDefinition::new("resolved_by_id").int64().nullable(),
    ColumnDefinition::new("confirmed_by_id").int64().nullable(),
    ColumnDefinition::new("dismissed_by_id").int64().nullable(),
    ColumnDefinition::new("finding_id").int64().nullable(),
    ColumnDefinition::new("severity_overridden")
        .boolean()
        .nullable(),
    ColumnDefinition::new("resolved_on_default_branch")
        .boolean()
        .nullable(),
    ColumnDefinition::new("present_on_default_branch")
        .boolean()
        .nullable(),
    ColumnDefinition::new("auto_resolved").boolean().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
    ColumnDefinition::new("detected_at").timestamp().nullable(),
    ColumnDefinition::new("resolved_at").timestamp().nullable(),
    ColumnDefinition::new("dismissed_at").timestamp().nullable(),
];

pub static VULNERABILITY_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_vulnerability",
    parquet_filename: "vulnerabilities.parquet",
    columns: VULNERABILITY_NODE_COLUMNS,
};

pub static VULNERABILITY_FINDING_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("vulnerability_id").int64().nullable(),
    ColumnDefinition::new("scanner_id").int64().nullable(),
    ColumnDefinition::new("primary_identifier_id")
        .int64()
        .nullable(),
    ColumnDefinition::new("severity").string().nullable(),
    ColumnDefinition::new("report_type").string().nullable(),
    ColumnDefinition::new("detection_method")
        .string()
        .nullable(),
    ColumnDefinition::new("uuid").string().nullable(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("solution").string().nullable(),
    ColumnDefinition::new("cve").string().nullable(),
    ColumnDefinition::new("initial_pipeline_id")
        .int64()
        .nullable(),
    ColumnDefinition::new("latest_pipeline_id")
        .int64()
        .nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
    ColumnDefinition::new("detected_at").timestamp().nullable(),
];

pub static VULNERABILITY_FINDING_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_vulnerability_finding",
    parquet_filename: "vulnerability_findings.parquet",
    columns: VULNERABILITY_FINDING_NODE_COLUMNS,
};

pub static VULNERABILITY_SCANNER_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("external_id").string(),
    ColumnDefinition::new("name").string(),
    ColumnDefinition::new("vendor").string().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static VULNERABILITY_SCANNER_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_vulnerability_scanner",
    parquet_filename: "vulnerability_scanners.parquet",
    columns: VULNERABILITY_SCANNER_NODE_COLUMNS,
};

pub static VULNERABILITY_IDENTIFIER_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("external_type").string(),
    ColumnDefinition::new("external_id").string(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("url").string().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static VULNERABILITY_IDENTIFIER_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_vulnerability_identifier",
    parquet_filename: "vulnerability_identifiers.parquet",
    columns: VULNERABILITY_IDENTIFIER_NODE_COLUMNS,
};

pub static VULNERABILITY_FEEDBACK_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("author_id").int64().nullable(),
    ColumnDefinition::new("pipeline_id").int64().nullable(),
    ColumnDefinition::new("issue_id").int64().nullable(),
    ColumnDefinition::new("merge_request_id").int64().nullable(),
    ColumnDefinition::new("feedback_type").string().nullable(),
    ColumnDefinition::new("category").string().nullable(),
    ColumnDefinition::new("dismissal_reason")
        .string()
        .nullable(),
    ColumnDefinition::new("comment").string().nullable(),
    ColumnDefinition::new("comment_timestamp")
        .timestamp()
        .nullable(),
    ColumnDefinition::new("finding_uuid").string().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static VULNERABILITY_FEEDBACK_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_vulnerability_feedback",
    parquet_filename: "vulnerability_feedback.parquet",
    columns: VULNERABILITY_FEEDBACK_NODE_COLUMNS,
};

pub static NAMESPACE_NODE_TABLES: &[NodeTable] = &[
    GROUP_NODE_TABLE,
    PROJECT_NODE_TABLE,
    BRANCH_NODE_TABLE,
    USER_NODE_TABLE,
    ISSUE_NODE_TABLE,
    ISSUE_DESCRIPTION_NODE_TABLE,
    MERGE_REQUEST_NODE_TABLE,
    MR_DESCRIPTION_NODE_TABLE,
    EPIC_NODE_TABLE,
    EPIC_DESCRIPTION_NODE_TABLE,
    ISSUE_NOTES_NODE_TABLE,
    MR_NOTES_NODE_TABLE,
    CI_PIPELINE_NODE_TABLE,
    CI_STAGE_NODE_TABLE,
    CI_JOB_NODE_TABLE,
    CI_PIPELINE_VARIABLE_NODE_TABLE,
    CI_RUNNER_NODE_TABLE,
    CI_RUNNER_MACHINE_NODE_TABLE,
    VULNERABILITY_NODE_TABLE,
    VULNERABILITY_FINDING_NODE_TABLE,
    VULNERABILITY_SCANNER_NODE_TABLE,
    VULNERABILITY_IDENTIFIER_NODE_TABLE,
    VULNERABILITY_FEEDBACK_NODE_TABLE,
];

// Relationship: User -> Issue (AUTHORED_ISSUE)
pub static ISSUE_AUTHOR_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "AUTHORED_ISSUE",
    columns: &[],
    from_to_pairs: &[(&USER_NODE_TABLE, &ISSUE_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: User -> Issue (ASSIGNED_TO_ISSUE)
pub static ISSUE_ASSIGNEE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "ASSIGNED_TO_ISSUE",
    columns: &[],
    from_to_pairs: &[(&USER_NODE_TABLE, &ISSUE_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: User -> MergeRequest (AUTHORED_MR)
pub static MR_AUTHOR_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "AUTHORED_MR",
    columns: &[],
    from_to_pairs: &[(&USER_NODE_TABLE, &MERGE_REQUEST_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: User -> MergeRequest (ASSIGNED_TO_MR)
pub static MR_ASSIGNEE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "ASSIGNED_TO_MR",
    columns: &[],
    from_to_pairs: &[(&USER_NODE_TABLE, &MERGE_REQUEST_NODE_TABLE)],
    use_int64_ids: true,
};

pub static MR_REVIEWER_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("state")
        .string()
        .with_enum_mapping(MR_REVIEWER_STATE_VALUES, "unreviewed"),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static MR_REVIEWER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "REVIEWED_MR",
    columns: MR_REVIEWER_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&USER_NODE_TABLE, &MERGE_REQUEST_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: Issue -> Issue (LINKED_TO)
pub static ISSUE_LINK_RELATIONSHIP_COLUMNS: &[ColumnDefinition] =
    &[ColumnDefinition::new("link_type")
        .string()
        .with_enum_mapping(ISSUE_LINK_TYPE_VALUES, "unknown")];

pub static ISSUE_LINK_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "LINKED_TO",
    columns: ISSUE_LINK_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&ISSUE_NODE_TABLE, &ISSUE_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: MergeRequest -> Issue (CLOSES)
pub static MR_CLOSES_ISSUE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "CLOSES",
    columns: &[],
    from_to_pairs: &[(&MERGE_REQUEST_NODE_TABLE, &ISSUE_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: Issue -> Project (ISSUE_IN_PROJECT)
pub static ISSUE_PROJECT_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "ISSUE_IN_PROJECT",
    columns: &[],
    from_to_pairs: &[(&ISSUE_NODE_TABLE, &PROJECT_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: MergeRequest -> Project (MR_TO_PROJECT)
pub static MR_PROJECT_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "MR_TO_PROJECT",
    columns: &[],
    from_to_pairs: &[(&MERGE_REQUEST_NODE_TABLE, &PROJECT_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: Project -> Branch (HAS_BRANCH)
pub static PROJECT_BRANCH_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "HAS_BRANCH",
    columns: &[],
    from_to_pairs: &[(&PROJECT_NODE_TABLE, &BRANCH_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: MergeRequest -> Branch (SOURCE_BRANCH)
pub static MR_SOURCE_BRANCH_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "SOURCE_BRANCH",
    columns: &[],
    from_to_pairs: &[(&MERGE_REQUEST_NODE_TABLE, &BRANCH_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: MergeRequest -> Branch (TARGET_BRANCH)
pub static MR_TARGET_BRANCH_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "TARGET_BRANCH",
    columns: &[],
    from_to_pairs: &[(&MERGE_REQUEST_NODE_TABLE, &BRANCH_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: User -> Branch (PUSHED_TO_BRANCH) - from push_events
pub static USER_PUSHED_BRANCH_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("push_event_id").int64(),
    ColumnDefinition::new("pushed_at").timestamp().nullable(),
    ColumnDefinition::new("commit_count").int64().nullable(),
];

pub static USER_PUSHED_BRANCH_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PUSHED_TO_BRANCH",
    columns: USER_PUSHED_BRANCH_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&USER_NODE_TABLE, &BRANCH_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: Epic -> Group (EPIC_TO_GROUP)
pub static EPIC_GROUP_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "EPIC_TO_GROUP",
    columns: &[],
    from_to_pairs: &[(&EPIC_NODE_TABLE, &GROUP_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: Epic -> Epic (PARENT_EPIC)
pub static EPIC_PARENT_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PARENT_EPIC",
    columns: &[],
    from_to_pairs: &[(&EPIC_NODE_TABLE, &EPIC_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: Epic -> Issue (EPIC_HAS_ISSUE)
pub static EPIC_ISSUE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "EPIC_HAS_ISSUE",
    columns: &[],
    from_to_pairs: &[(&EPIC_NODE_TABLE, &ISSUE_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: Epic -> Epic (RELATED_EPIC)
pub static RELATED_EPIC_RELATIONSHIP_COLUMNS: &[ColumnDefinition] =
    &[ColumnDefinition::new("link_type")
        .string()
        .with_enum_mapping(ISSUE_LINK_TYPE_VALUES, "unknown")];

pub static RELATED_EPIC_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "RELATED_EPIC",
    columns: RELATED_EPIC_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&EPIC_NODE_TABLE, &EPIC_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: Issue/MR -> Description (HAS_DESCRIPTION)
pub static DESCRIPTION_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "HAS_DESCRIPTION",
    columns: &[],
    from_to_pairs: &[
        (&ISSUE_NODE_TABLE, &ISSUE_DESCRIPTION_NODE_TABLE),
        (&MERGE_REQUEST_NODE_TABLE, &MR_DESCRIPTION_NODE_TABLE),
        (&EPIC_NODE_TABLE, &EPIC_DESCRIPTION_NODE_TABLE),
    ],
    use_int64_ids: true,
};

// Relationship: Notes -> Parent entities (NOTE_ON)
pub static NOTE_ON_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "NOTE_ON",
    columns: &[],
    from_to_pairs: &[
        (&ISSUE_NOTES_NODE_TABLE, &ISSUE_NODE_TABLE),
        (&MR_NOTES_NODE_TABLE, &MERGE_REQUEST_NODE_TABLE),
    ],
    use_int64_ids: true,
};

// Relationship: User -> Notes (AUTHORED)
pub static NOTE_AUTHOR_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "AUTHORED",
    columns: &[],
    from_to_pairs: &[
        (&USER_NODE_TABLE, &ISSUE_NOTES_NODE_TABLE),
        (&USER_NODE_TABLE, &MR_NOTES_NODE_TABLE),
    ],
    use_int64_ids: true,
};

// Relationship: User -> Epic (AUTHORED_EPIC)
pub static EPIC_AUTHOR_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "AUTHORED_EPIC",
    columns: &[],
    from_to_pairs: &[(&USER_NODE_TABLE, &EPIC_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: User -> Epic (ASSIGNED_TO_EPIC)
pub static EPIC_ASSIGNEE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "ASSIGNED_TO_EPIC",
    columns: &[],
    from_to_pairs: &[(&USER_NODE_TABLE, &EPIC_NODE_TABLE)],
    use_int64_ids: true,
};

// ===== CI Relationships =====
pub static CI_PIPELINE_TO_PROJECT_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PIPELINE_TO_PROJECT",
    columns: &[],
    from_to_pairs: &[(&CI_PIPELINE_NODE_TABLE, &PROJECT_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_PIPELINE_TRIGGERED_BY_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PIPELINE_TRIGGERED_BY",
    columns: &[],
    from_to_pairs: &[(&CI_PIPELINE_NODE_TABLE, &USER_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_PIPELINE_TO_MR_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PIPELINE_FOR_MR",
    columns: &[],
    from_to_pairs: &[(&CI_PIPELINE_NODE_TABLE, &MERGE_REQUEST_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_PIPELINE_HAS_STAGE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PIPELINE_HAS_STAGE",
    columns: &[],
    from_to_pairs: &[(&CI_PIPELINE_NODE_TABLE, &CI_STAGE_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_STAGE_HAS_JOB_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "STAGE_HAS_JOB",
    columns: &[],
    from_to_pairs: &[(&CI_STAGE_NODE_TABLE, &CI_JOB_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_JOB_TO_PIPELINE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "JOB_TO_PIPELINE",
    columns: &[],
    from_to_pairs: &[(&CI_JOB_NODE_TABLE, &CI_PIPELINE_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_JOB_TO_RUNNER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "JOB_RAN_ON_RUNNER",
    columns: &[],
    from_to_pairs: &[(&CI_JOB_NODE_TABLE, &CI_RUNNER_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_JOB_TO_RUNNER_MACHINE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "JOB_RAN_ON_MACHINE",
    columns: &[],
    from_to_pairs: &[(&CI_JOB_NODE_TABLE, &CI_RUNNER_MACHINE_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_RUNNER_MACHINE_TO_RUNNER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "MACHINE_FOR_RUNNER",
    columns: &[],
    from_to_pairs: &[(&CI_RUNNER_MACHINE_NODE_TABLE, &CI_RUNNER_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_RUNNER_TO_PROJECT_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "RUNNER_SCOPED_TO_PROJECT",
    columns: &[],
    from_to_pairs: &[(&CI_RUNNER_NODE_TABLE, &PROJECT_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_RUNNER_TO_GROUP_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "RUNNER_SCOPED_TO_GROUP",
    columns: &[],
    from_to_pairs: &[(&CI_RUNNER_NODE_TABLE, &GROUP_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_PIPELINE_HAS_VARIABLE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PIPELINE_HAS_VARIABLE",
    columns: &[],
    from_to_pairs: &[(&CI_PIPELINE_NODE_TABLE, &CI_PIPELINE_VARIABLE_NODE_TABLE)],
    use_int64_ids: true,
};

pub static CI_JOB_RUNNING_ON_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("runner_type").string().nullable(),
    ColumnDefinition::new("started_at").timestamp().nullable(),
];

pub static CI_JOB_RUNNING_ON_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "JOB_RUNNING_ON",
    columns: CI_JOB_RUNNING_ON_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&CI_JOB_NODE_TABLE, &CI_RUNNER_NODE_TABLE)],
    use_int64_ids: true,
};

// ===== Vulnerability Relationships =====
pub static VULNERABILITY_PROJECT_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "VULNERABILITY_IN_PROJECT",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_NODE_TABLE, &PROJECT_NODE_TABLE)],
    use_int64_ids: true,
};

pub static VULNERABILITY_AUTHOR_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "VULNERABILITY_AUTHORED_BY",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_NODE_TABLE, &USER_NODE_TABLE)],
    use_int64_ids: true,
};

pub static VULNERABILITY_RESOLVER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "VULNERABILITY_RESOLVED_BY",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_NODE_TABLE, &USER_NODE_TABLE)],
    use_int64_ids: true,
};

pub static VULNERABILITY_CONFIRMER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "VULNERABILITY_CONFIRMED_BY",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_NODE_TABLE, &USER_NODE_TABLE)],
    use_int64_ids: true,
};

pub static VULNERABILITY_DISMISSER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "VULNERABILITY_DISMISSED_BY",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_NODE_TABLE, &USER_NODE_TABLE)],
    use_int64_ids: true,
};

pub static VULNERABILITY_FINDING_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "VULNERABILITY_HAS_FINDING",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_NODE_TABLE, &VULNERABILITY_FINDING_NODE_TABLE)],
    use_int64_ids: true,
};

pub static FINDING_SCANNER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "FINDING_DETECTED_BY",
    columns: &[],
    from_to_pairs: &[(
        &VULNERABILITY_FINDING_NODE_TABLE,
        &VULNERABILITY_SCANNER_NODE_TABLE,
    )],
    use_int64_ids: true,
};

pub static FINDING_IDENTIFIER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "FINDING_PRIMARY_IDENTIFIER",
    columns: &[],
    from_to_pairs: &[(
        &VULNERABILITY_FINDING_NODE_TABLE,
        &VULNERABILITY_IDENTIFIER_NODE_TABLE,
    )],
    use_int64_ids: true,
};

pub static FINDING_INITIAL_PIPELINE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "FINDING_INITIAL_PIPELINE",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_FINDING_NODE_TABLE, &CI_PIPELINE_NODE_TABLE)],
    use_int64_ids: true,
};

pub static FINDING_LATEST_PIPELINE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "FINDING_LATEST_PIPELINE",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_FINDING_NODE_TABLE, &CI_PIPELINE_NODE_TABLE)],
    use_int64_ids: true,
};

pub static VULNERABILITY_FEEDBACK_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "VULNERABILITY_HAS_FEEDBACK",
    columns: &[],
    from_to_pairs: &[(
        &VULNERABILITY_NODE_TABLE,
        &VULNERABILITY_FEEDBACK_NODE_TABLE,
    )],
    use_int64_ids: true,
};

pub static FEEDBACK_AUTHOR_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "FEEDBACK_AUTHORED_BY",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_FEEDBACK_NODE_TABLE, &USER_NODE_TABLE)],
    use_int64_ids: true,
};

pub static FEEDBACK_PIPELINE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "FEEDBACK_RECORDED_IN",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_FEEDBACK_NODE_TABLE, &CI_PIPELINE_NODE_TABLE)],
    use_int64_ids: true,
};

pub static FEEDBACK_ISSUE_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "FEEDBACK_LINKS_ISSUE",
    columns: &[],
    from_to_pairs: &[(&VULNERABILITY_FEEDBACK_NODE_TABLE, &ISSUE_NODE_TABLE)],
    use_int64_ids: true,
};

pub static FEEDBACK_MR_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "FEEDBACK_LINKS_MR",
    columns: &[],
    from_to_pairs: &[(
        &VULNERABILITY_FEEDBACK_NODE_TABLE,
        &MERGE_REQUEST_NODE_TABLE,
    )],
    use_int64_ids: true,
};

pub static VULNERABILITY_MR_LINK_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static VULNERABILITY_MR_LINK_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "VULNERABILITY_LINKED_MR",
    columns: VULNERABILITY_MR_LINK_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&VULNERABILITY_NODE_TABLE, &MERGE_REQUEST_NODE_TABLE)],
    use_int64_ids: true,
};

pub static VULNERABILITY_ISSUE_LINK_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("link_type").string().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static VULNERABILITY_ISSUE_LINK_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "VULNERABILITY_LINKED_ISSUE",
    columns: VULNERABILITY_ISSUE_LINK_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&VULNERABILITY_NODE_TABLE, &ISSUE_NODE_TABLE)],
    use_int64_ids: true,
};

pub static NAMESPACE_RELATIONSHIP_TABLES: &[RelationshipTable] = &[
    PARENT_GROUP_RELATIONSHIP_TABLE,
    PROJECT_TO_GROUP_RELATIONSHIP_TABLE,
    PROJECT_MEMBER_RELATIONSHIP_TABLE,
    GROUP_MEMBER_RELATIONSHIP_TABLE,
    ISSUE_AUTHOR_RELATIONSHIP_TABLE,
    ISSUE_ASSIGNEE_RELATIONSHIP_TABLE,
    MR_AUTHOR_RELATIONSHIP_TABLE,
    MR_ASSIGNEE_RELATIONSHIP_TABLE,
    MR_REVIEWER_RELATIONSHIP_TABLE,
    ISSUE_LINK_RELATIONSHIP_TABLE,
    MR_CLOSES_ISSUE_RELATIONSHIP_TABLE,
    ISSUE_PROJECT_RELATIONSHIP_TABLE,
    MR_PROJECT_RELATIONSHIP_TABLE,
    PROJECT_BRANCH_RELATIONSHIP_TABLE,
    MR_SOURCE_BRANCH_RELATIONSHIP_TABLE,
    MR_TARGET_BRANCH_RELATIONSHIP_TABLE,
    USER_PUSHED_BRANCH_RELATIONSHIP_TABLE,
    EPIC_GROUP_RELATIONSHIP_TABLE,
    EPIC_PARENT_RELATIONSHIP_TABLE,
    EPIC_ISSUE_RELATIONSHIP_TABLE,
    RELATED_EPIC_RELATIONSHIP_TABLE,
    DESCRIPTION_RELATIONSHIP_TABLE,
    NOTE_ON_RELATIONSHIP_TABLE,
    NOTE_AUTHOR_RELATIONSHIP_TABLE,
    EPIC_AUTHOR_RELATIONSHIP_TABLE,
    EPIC_ASSIGNEE_RELATIONSHIP_TABLE,
    CI_PIPELINE_TO_PROJECT_RELATIONSHIP_TABLE,
    CI_PIPELINE_TRIGGERED_BY_RELATIONSHIP_TABLE,
    CI_PIPELINE_TO_MR_RELATIONSHIP_TABLE,
    CI_PIPELINE_HAS_STAGE_RELATIONSHIP_TABLE,
    CI_STAGE_HAS_JOB_RELATIONSHIP_TABLE,
    CI_JOB_TO_PIPELINE_RELATIONSHIP_TABLE,
    CI_JOB_TO_RUNNER_RELATIONSHIP_TABLE,
    CI_JOB_TO_RUNNER_MACHINE_RELATIONSHIP_TABLE,
    CI_RUNNER_MACHINE_TO_RUNNER_RELATIONSHIP_TABLE,
    CI_RUNNER_TO_PROJECT_RELATIONSHIP_TABLE,
    CI_RUNNER_TO_GROUP_RELATIONSHIP_TABLE,
    CI_PIPELINE_HAS_VARIABLE_RELATIONSHIP_TABLE,
    CI_JOB_RUNNING_ON_RELATIONSHIP_TABLE,
    VULNERABILITY_PROJECT_RELATIONSHIP_TABLE,
    VULNERABILITY_AUTHOR_RELATIONSHIP_TABLE,
    VULNERABILITY_RESOLVER_RELATIONSHIP_TABLE,
    VULNERABILITY_CONFIRMER_RELATIONSHIP_TABLE,
    VULNERABILITY_DISMISSER_RELATIONSHIP_TABLE,
    VULNERABILITY_FINDING_RELATIONSHIP_TABLE,
    FINDING_SCANNER_RELATIONSHIP_TABLE,
    FINDING_IDENTIFIER_RELATIONSHIP_TABLE,
    FINDING_INITIAL_PIPELINE_RELATIONSHIP_TABLE,
    FINDING_LATEST_PIPELINE_RELATIONSHIP_TABLE,
    VULNERABILITY_FEEDBACK_RELATIONSHIP_TABLE,
    FEEDBACK_AUTHOR_RELATIONSHIP_TABLE,
    FEEDBACK_PIPELINE_RELATIONSHIP_TABLE,
    FEEDBACK_ISSUE_RELATIONSHIP_TABLE,
    FEEDBACK_MR_RELATIONSHIP_TABLE,
    VULNERABILITY_MR_LINK_RELATIONSHIP_TABLE,
    VULNERABILITY_ISSUE_LINK_RELATIONSHIP_TABLE,
];

pub static USER_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("username").string().nullable(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("state").string().nullable(),
    ColumnDefinition::new("email").string().nullable(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("updated_at").timestamp().nullable(),
];

pub static USER_NODE_TABLE: NodeTable = NodeTable {
    name: "gl_user",
    parquet_filename: "users.parquet",
    columns: USER_NODE_COLUMNS,
};

// Relationship: User -> Project (PROJECT_MEMBER)
pub static PROJECT_MEMBER_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("access_level")
        .string()
        .with_enum_mapping(ACCESS_LEVEL_VALUES, "unknown"),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("expires_at").timestamp().nullable(),
    ColumnDefinition::new("state")
        .string()
        .nullable()
        .with_enum_mapping(MEMBER_STATE_VALUES, "unknown"),
];

pub static PROJECT_MEMBER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PROJECT_MEMBER",
    columns: PROJECT_MEMBER_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&USER_NODE_TABLE, &PROJECT_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: User -> Group (GROUP_MEMBER)
pub static GROUP_MEMBER_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("access_level")
        .string()
        .with_enum_mapping(ACCESS_LEVEL_VALUES, "unknown"),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("expires_at").timestamp().nullable(),
    ColumnDefinition::new("state")
        .string()
        .nullable()
        .with_enum_mapping(MEMBER_STATE_VALUES, "unknown"),
];

pub static GROUP_MEMBER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "GROUP_MEMBER",
    columns: GROUP_MEMBER_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&USER_NODE_TABLE, &GROUP_NODE_TABLE)],
    use_int64_ids: true,
};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct GroupParentRelationship {
    pub parent_group_id: i64,
    pub child_group_id: i64,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ProjectToGroupRelationship {
    pub project_id: i64,
    pub group_id: i64,
}
