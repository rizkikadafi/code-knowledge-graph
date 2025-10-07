use database::schema::types::{ColumnDefinition, NodeFieldAccess, NodeTable, RelationshipTable};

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
    name: "PARENT_GROUP",
    columns: &[],
    from_to_pairs: &[(&GROUP_NODE_TABLE, &GROUP_NODE_TABLE)],
    use_int64_ids: true,
};

#[derive(Debug, Clone)]
pub struct ProjectNode {
    pub id: i64,
    pub name: Option<String>,
    pub path: Option<String>,
    pub full_path: Option<String>,
    pub description: Option<String>,
    pub namespace_id: i64,
    pub visibility_level: Option<i32>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

pub static PROJECT_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("path").string().nullable(),
    ColumnDefinition::new("full_path").string().nullable(),
    ColumnDefinition::new("description").string().nullable(),
    ColumnDefinition::new("namespace_id").int64(),
    ColumnDefinition::new("visibility_level").int32().nullable(),
    ColumnDefinition::new("created_at").string().nullable(),
    ColumnDefinition::new("updated_at").string().nullable(),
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

#[derive(Debug, Clone)]
pub struct GroupParentRelationship {
    pub parent_group_id: i64,
    pub child_group_id: i64,
}

#[derive(Debug, Clone)]
pub struct ProjectToGroupRelationship {
    pub project_id: i64,
    pub group_id: i64,
}

impl NodeFieldAccess for GroupNode {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "full_path" => self.full_path.clone(),
            "name" => self.name.clone(),
            "description" => self.description.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_i32_field(&self, field_name: &str) -> Option<i32> {
        match field_name {
            "visibility_level" => self.visibility_level,
            _ => None,
        }
    }

    fn get_i64_field(&self, field_name: &str) -> Option<i64> {
        match field_name {
            "group_id" => Some(self.group_id),
            "parent_id" => self.parent_id,
            "root_namespace_id" => Some(self.root_namespace_id),
            _ => None,
        }
    }
}

impl NodeFieldAccess for ProjectNode {
    fn get_string_field(&self, field_name: &str) -> Option<String> {
        match field_name {
            "name" => self.name.clone(),
            "path" => self.path.clone(),
            "full_path" => self.full_path.clone(),
            "description" => self.description.clone(),
            "created_at" => self.created_at.clone(),
            "updated_at" => self.updated_at.clone(),
            _ => None,
        }
    }

    fn get_i32_field(&self, field_name: &str) -> Option<i32> {
        match field_name {
            "visibility_level" => self.visibility_level,
            _ => None,
        }
    }

    fn get_i64_field(&self, field_name: &str) -> Option<i64> {
        match field_name {
            "id" => Some(self.id),
            "namespace_id" => Some(self.namespace_id),
            _ => None,
        }
    }
}

impl NodeFieldAccess for GroupParentRelationship {
    fn get_i64_field(&self, field_name: &str) -> Option<i64> {
        match field_name {
            "source_id" => Some(self.parent_group_id),
            "target_id" => Some(self.child_group_id),
            _ => None,
        }
    }
}

impl NodeFieldAccess for ProjectToGroupRelationship {
    fn get_i64_field(&self, field_name: &str) -> Option<i64> {
        match field_name {
            "source_id" => Some(self.project_id),
            "target_id" => Some(self.group_id),
            _ => None,
        }
    }
}
