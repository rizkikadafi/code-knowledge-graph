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

/// No-op helpers preserved for compatibility; temporal columns now live on base tables.
/// Only Commits is a separate sidecar node table.

pub fn get_temporal_tables() -> Vec<NodeTable> {
    vec![COMMITS_TABLE.clone()]
}

pub fn get_temporal_relationship_tables() -> Vec<RelationshipTable> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::init::DEFINITION_TABLE;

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
