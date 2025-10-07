use database::schema::types::{ColumnDefinition, NodeTable, RelationshipTable};

pub static GROUP_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("group_id").int64().primary_key(),
    ColumnDefinition::new("full_path").string().nullable(),
    ColumnDefinition::new("parent_id").int64().nullable(),
    ColumnDefinition::new("root_namespace_id").int64(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("visibility_level").string().nullable(),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("created_at").string().nullable(),
    ColumnDefinition::new("updated_at").string().nullable(),
];

pub static GROUP_NODE_TABLE: NodeTable = NodeTable {
    name: "Group",
    parquet_filename: "groups.parquet",
    columns: GROUP_NODE_COLUMNS,
};

pub static PARENT_GROUP_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PARENT_GROUP",
    columns: &[],
    from_to_pairs: &[(&GROUP_NODE_TABLE, &GROUP_NODE_TABLE)],
    use_int64_ids: true,
};

pub static PROJECT_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("full_path").string().nullable(),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("visibility_level").string().nullable(),
    ColumnDefinition::new("created_at").string().nullable(),
    ColumnDefinition::new("updated_at").string().nullable(),
    ColumnDefinition::new("namespace_id").int64(),
];

pub static PROJECT_NODE_TABLE: NodeTable = NodeTable {
    name: "Project",
    parquet_filename: "projects.parquet",
    columns: PROJECT_NODE_COLUMNS,
};

pub static PROJECT_TO_GROUP_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "PROJECT_TO_GROUP",
    columns: &[],
    from_to_pairs: &[(&PROJECT_NODE_TABLE, &GROUP_NODE_TABLE)],
    use_int64_ids: true,
};

pub static NAMESPACE_NODE_TABLES: &[NodeTable] = &[GROUP_NODE_TABLE, PROJECT_NODE_TABLE, USER_NODE_TABLE];

pub static NAMESPACE_RELATIONSHIP_TABLES: &[RelationshipTable] = &[
    PARENT_GROUP_RELATIONSHIP_TABLE,
    PROJECT_TO_GROUP_RELATIONSHIP_TABLE,
    PROJECT_MEMBER_RELATIONSHIP_TABLE,
    GROUP_MEMBER_RELATIONSHIP_TABLE,
];

pub static USER_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("username").string().nullable(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("state").string().nullable(),
    ColumnDefinition::new("email").string().nullable(),
    ColumnDefinition::new("created_at").string().nullable(),
    ColumnDefinition::new("updated_at").string().nullable(),
];

pub static USER_NODE_TABLE: NodeTable = NodeTable {
    name: "User",
    parquet_filename: "users.parquet",
    columns: USER_NODE_COLUMNS,
};

// Relationship: User -> Project (PROJECT_MEMBER)
pub static PROJECT_MEMBER_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("access_level").int64(),
    ColumnDefinition::new("created_at").string().nullable(),
    ColumnDefinition::new("expires_at").string().nullable(),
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
    ColumnDefinition::new("created_at").string().nullable(),
    ColumnDefinition::new("expires_at").string().nullable(),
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

