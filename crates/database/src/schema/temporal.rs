//! Temporal schema extensions for the knowledge graph database
//!
//! This module provides schema extensions to add temporal support to existing
//! node and relationship tables by adding validity interval columns.

use crate::schema::types::{ColumnDefinition, NodeTable, RelationshipTable};

/// Temporal column definitions that can be added to existing tables
pub mod temporal_columns {
    use crate::schema::types::ColumnDefinition;

    /// Valid from commit index (inclusive)
    pub fn valid_from_commit_index() -> ColumnDefinition {
        ColumnDefinition::new("valid_from_commit_index").int32()
    }

    /// Valid to commit index (inclusive, NULL means still valid)
    pub fn valid_to_commit_index() -> ColumnDefinition {
        ColumnDefinition::new("valid_to_commit_index").int32().nullable()
    }
}

/// Commits table for storing commit metadata with temporal ordering
pub static COMMITS_TABLE: std::sync::LazyLock<NodeTable> = std::sync::LazyLock::new(|| NodeTable {
    name: "Commits",
    parquet_filename: "commits.parquet",
    columns: vec![
        ColumnDefinition::new("repository_name").string(),
        ColumnDefinition::new("commit_index").int32(),
        ColumnDefinition::new("sha").string().primary_key(),
        ColumnDefinition::new("committed_at").string(),
        ColumnDefinition::new("author").string(),
        ColumnDefinition::new("message").string(),
        ColumnDefinition::new("parent_shas").string(), // JSON array as string
    ],
    // Use a single-column primary key to comply with current query builder limitations
    // We still store repository_name and commit_index for querying
    primary_key: "sha",
});

/// Create a temporal version of a node table by adding validity interval columns
pub fn make_temporal_node_table(original: &NodeTable) -> NodeTable {
    let mut temporal_columns = original.columns.clone();

    // Add repository_name if missing (needed for temporal scoping)
    let has_repository_name = temporal_columns
        .iter()
        .any(|c| c.name.as_str() == "repository_name");
    if !has_repository_name {
        temporal_columns.push(ColumnDefinition::new("repository_name").string());
    }

    // Add temporal columns
    temporal_columns.push(temporal_columns::valid_from_commit_index());
    temporal_columns.push(temporal_columns::valid_to_commit_index());

    let temporal_name = format!("{}_temporal", original.name);
    let temporal_parquet = format!("{}_temporal.parquet", original.parquet_filename.trim_end_matches(".parquet"));

    // Create a static string for the name (this is a compromise - we use a leaked string)
    // In production, you'd want to use a proper string interning solution
    let name: &'static str = Box::leak(temporal_name.into_boxed_str());
    let parquet_filename: &'static str = Box::leak(temporal_parquet.into_boxed_str());

    NodeTable {
        name,
        parquet_filename,
        columns: temporal_columns,
        primary_key: original.primary_key,
    }
}

/// Create a temporal version of a relationship table by adding validity interval columns
pub fn make_temporal_relationship_table(original: &RelationshipTable) -> RelationshipTable {
    let mut temporal_columns = original.columns.clone();

    // Add temporal columns
    temporal_columns.push(temporal_columns::valid_from_commit_index());
    temporal_columns.push(temporal_columns::valid_to_commit_index());

    let temporal_name = format!("{}_temporal", original.name);
    let name: &'static str = Box::leak(temporal_name.into_boxed_str());

    RelationshipTable {
        name,
        columns: temporal_columns,
        from_to_pairs: original.from_to_pairs.clone(),
    }
}

/// Get all temporal-extended tables
pub fn get_temporal_tables() -> Vec<NodeTable> {
    use crate::schema::init::{DIRECTORY_TABLE, FILE_TABLE, DEFINITION_TABLE, IMPORTED_SYMBOL_TABLE};

    let mut temporal_tables = vec![
        // Create temporal versions of all original node tables
        make_temporal_node_table(&DIRECTORY_TABLE),
        make_temporal_node_table(&FILE_TABLE),
        make_temporal_node_table(&DEFINITION_TABLE),
        make_temporal_node_table(&IMPORTED_SYMBOL_TABLE),
    ];

    // Add specialized minimal temporal table for definitions aligned with interval parquet
    let mut def_temporal_columns = Vec::new();
    // Surrogate id column; PK will be declared at table-level
    def_temporal_columns.push(ColumnDefinition::new("id").uint32());
    def_temporal_columns.push(ColumnDefinition::new("fqn").string());
    def_temporal_columns.push(ColumnDefinition::new("definition_type").string());
    // map primary_file_path_first_seen -> primary_file_path
    def_temporal_columns.push(ColumnDefinition::new("primary_file_path").string());
    def_temporal_columns.push(ColumnDefinition::new("repository_name").string());
    def_temporal_columns.push(temporal_columns::valid_from_commit_index());
    def_temporal_columns.push(temporal_columns::valid_to_commit_index());

    let definition_temporal = NodeTable {
        name: "DefinitionNode_temporal",
        parquet_filename: "definition_intervals.parquet",
        columns: def_temporal_columns,
        // Use surrogate id PK (uint32) declared at table-level
        primary_key: "id",
    };

    // Add the specialized definition intervals table and commits table
    temporal_tables.push(definition_temporal);
    temporal_tables.push(COMMITS_TABLE.clone());

    temporal_tables
}

/// Get all temporal-extended relationship tables
pub fn get_temporal_relationship_tables() -> Vec<RelationshipTable> {
    use crate::schema::init::{DIRECTORY_RELATIONSHIPS, FILE_RELATIONSHIPS, DEFINITION_RELATIONSHIPS};

    vec![
        make_temporal_relationship_table(&DIRECTORY_RELATIONSHIPS),
        make_temporal_relationship_table(&FILE_RELATIONSHIPS),
        make_temporal_relationship_table(&DEFINITION_RELATIONSHIPS),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::init::{DEFINITION_TABLE, DEFINITION_RELATIONSHIPS};

    #[test]
    fn test_make_temporal_node_table() {
        let original_columns = DEFINITION_TABLE.columns.len();
        let original_has_repo = DEFINITION_TABLE
            .columns
            .iter()
            .any(|c| c.name.as_str() == "repository_name");
        let temporal_table = make_temporal_node_table(&DEFINITION_TABLE);

        // Should have 2 additional temporal columns, plus repository_name if missing on original
        let expected_increment = 2 + if original_has_repo { 0 } else { 1 };
        assert_eq!(temporal_table.columns.len(), original_columns + expected_increment);

        // Should have temporal columns
        let temporal_column_names: Vec<&str> = temporal_table.columns.iter()
            .map(|c| c.name.as_str())
            .collect();

        assert!(temporal_column_names.contains(&"valid_from_commit_index"));
        assert!(temporal_column_names.contains(&"valid_to_commit_index"));
        assert!(temporal_column_names.contains(&"repository_name"));
    }

    #[test]
    fn test_make_temporal_relationship_table() {
        let original_columns = DEFINITION_RELATIONSHIPS.columns.len();
        let temporal_table = make_temporal_relationship_table(&DEFINITION_RELATIONSHIPS);

        // Should have 2 additional temporal columns
        assert_eq!(temporal_table.columns.len(), original_columns + 2);

        // Should have temporal columns
        let temporal_column_names: Vec<&str> = temporal_table.columns.iter()
            .map(|c| c.name.as_str())
            .collect();

        assert!(temporal_column_names.contains(&"valid_from_commit_index"));
        assert!(temporal_column_names.contains(&"valid_to_commit_index"));
    }

    #[test]
    fn test_commits_table_structure() {
        let columns: Vec<&str> = COMMITS_TABLE.columns.iter()
            .map(|c| c.name.as_str())
            .collect();

        assert!(columns.contains(&"repository_name"));
        assert!(columns.contains(&"commit_index"));
        assert!(columns.contains(&"sha"));
        assert!(columns.contains(&"committed_at"));
        assert!(columns.contains(&"author"));
        assert!(columns.contains(&"message"));
        assert!(columns.contains(&"parent_shas"));
    }
}
