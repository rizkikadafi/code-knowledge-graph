use database::schema::types::{ColumnDefinition, NodeTable, RelationshipTable};

/// Node representing a GitLab group. eg `gitlab-org`
#[derive(Debug, Clone)]
pub struct GroupNode {
    pub group_id: i64,
    pub full_path: Option<String>,
    pub parent_id: Option<i64>,
    pub root_namespace_id: i64,
    pub name: Option<String>,
    pub visibility_level: Option<i32>,
    pub description: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

pub static GROUP_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("group_id").int64().primary_key(),
    ColumnDefinition::new("full_path").string().nullable(),
    ColumnDefinition::new("parent_id").int64().nullable(),
    ColumnDefinition::new("root_namespace_id").int64(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("visibility_level").int32().nullable(),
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
    name: "GroupNodeRelationship",
    columns: &[],
    from_to_pairs: &[(&GROUP_NODE_TABLE, &GROUP_NODE_TABLE)],
};

#[derive(Debug, Clone)]
pub struct UserNode {
    pub id: i64,
    pub username: Option<String>,
    pub name: Option<String>,
    pub state: Option<String>,
    pub email: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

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
