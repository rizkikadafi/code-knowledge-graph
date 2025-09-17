use std::sync::LazyLock;

use crate::schema::types::{ColumnDefinition, NodeTable, RelationshipTable};

// MR-level nodes
pub static MERGE_REQUEST_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "MergeRequestNode",
    parquet_filename: "mr.parquet",
    columns: vec![
        ColumnDefinition::new("id").int64().primary_key(),
        ColumnDefinition::new("repo_id").int64(),
        ColumnDefinition::new("iid").int64(),
        ColumnDefinition::new("title"),
        ColumnDefinition::new("source_branch"),
        ColumnDefinition::new("target_branch"),
        ColumnDefinition::new("author"),
        ColumnDefinition::new("created_at"),
        ColumnDefinition::new("updated_at"),
        ColumnDefinition::new("state"),
    ],
    primary_key: "id",
});

// Changed file nodes (MR-local)
pub static MR_FILE_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "FileNode",
    parquet_filename: "mr_files.parquet",
    columns: vec![
        ColumnDefinition::new("id").int64().primary_key(),
        ColumnDefinition::new("path"),
        ColumnDefinition::new("old_path"),
        ColumnDefinition::new("status"),
        ColumnDefinition::new("change_type"),
        ColumnDefinition::new("additions").int32(),
        ColumnDefinition::new("deletions").int32(),
    ],
    primary_key: "id",
});

// Changed definition nodes (MR-local)
pub static CHANGED_DEFINITION_TABLE: LazyLock<NodeTable> = LazyLock::new(|| NodeTable {
    name: "ChangedDefinitionNode",
    parquet_filename: "mr_changed_definitions.parquet",
    columns: vec![
        ColumnDefinition::new("id").int64().primary_key(),
        ColumnDefinition::new("file_path"),
        ColumnDefinition::new("name"),
        ColumnDefinition::new("fqn"),
        ColumnDefinition::new("definition_type"),
        ColumnDefinition::new("change_type"),
        ColumnDefinition::new("old_fqn"),
        ColumnDefinition::new("start_line").int32(),
        ColumnDefinition::new("end_line").int32(),
        ColumnDefinition::new("old_start_line").int32(),
        ColumnDefinition::new("old_end_line").int32(),
    ],
    primary_key: "id",
});

// Relationships for SDLC/MR graph
pub static MR_FILE_RELATIONSHIPS: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "MR_FILE_RELATIONSHIPS",
    columns: vec![],
    from_to_pairs: vec![(&MERGE_REQUEST_TABLE, &MR_FILE_TABLE)],
});

pub static FILE_CHANGED_DEFINITION_RELATIONSHIPS: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "FILE_CHANGED_DEFINITION_RELATIONSHIPS",
    columns: vec![],
    from_to_pairs: vec![(&MR_FILE_TABLE, &CHANGED_DEFINITION_TABLE)],
});

pub static MR_DEFINITION_RELATIONSHIPS: LazyLock<RelationshipTable> = LazyLock::new(|| RelationshipTable {
    name: "MR_DEFINITION_RELATIONSHIPS",
    columns: vec![],
    from_to_pairs: vec![(&MERGE_REQUEST_TABLE, &CHANGED_DEFINITION_TABLE)],
});

pub static SDLC_NODE_TABLES: LazyLock<Vec<NodeTable>> = LazyLock::new(|| {
    vec![
        MERGE_REQUEST_TABLE.clone(),
        MR_FILE_TABLE.clone(),
        CHANGED_DEFINITION_TABLE.clone(),
    ]
});

pub static SDLC_RELATIONSHIP_TABLES: LazyLock<Vec<RelationshipTable>> = LazyLock::new(|| {
    vec![
        MR_FILE_RELATIONSHIPS.clone(),
        FILE_CHANGED_DEFINITION_RELATIONSHIPS.clone(),
        MR_DEFINITION_RELATIONSHIPS.clone(),
    ]
});


