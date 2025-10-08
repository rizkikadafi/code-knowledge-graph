use database::schema::types::{ColumnDefinition, NodeTable, RelationshipTable};

// ====== Group Node (renamed to gl_group) ======
pub static GROUP_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("group_id").int64().primary_key(),
    ColumnDefinition::new("full_path").string().nullable(),
    ColumnDefinition::new("parent_id").int64().nullable(),
    ColumnDefinition::new("root_namespace_id").int64(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("visibility_level")
        .string()
        .nullable(),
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
        .nullable(),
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
    ColumnDefinition::new("state_id").int64(),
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
    ColumnDefinition::new("state_id").int64(),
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
    ColumnDefinition::new("state_id").int64(),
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

// Relationship: Issue -> Issue (LINKED_TO)
pub static ISSUE_LINK_RELATIONSHIP_COLUMNS: &[ColumnDefinition] =
    &[ColumnDefinition::new("link_type").int64()];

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
    &[ColumnDefinition::new("link_type").int64()];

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

pub static NAMESPACE_RELATIONSHIP_TABLES: &[RelationshipTable] = &[
    PARENT_GROUP_RELATIONSHIP_TABLE,
    PROJECT_TO_GROUP_RELATIONSHIP_TABLE,
    PROJECT_MEMBER_RELATIONSHIP_TABLE,
    GROUP_MEMBER_RELATIONSHIP_TABLE,
    ISSUE_AUTHOR_RELATIONSHIP_TABLE,
    ISSUE_ASSIGNEE_RELATIONSHIP_TABLE,
    MR_AUTHOR_RELATIONSHIP_TABLE,
    MR_ASSIGNEE_RELATIONSHIP_TABLE,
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
    ColumnDefinition::new("access_level").int64(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("expires_at").timestamp().nullable(),
];

pub static PROJECT_MEMBER_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PROJECT_MEMBER",
    columns: PROJECT_MEMBER_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&USER_NODE_TABLE, &PROJECT_NODE_TABLE)],
    use_int64_ids: true,
};

// Relationship: User -> Group (GROUP_MEMBER)
pub static GROUP_MEMBER_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("access_level").int64(),
    ColumnDefinition::new("created_at").timestamp().nullable(),
    ColumnDefinition::new("expires_at").timestamp().nullable(),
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
