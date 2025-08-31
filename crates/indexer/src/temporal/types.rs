// Re-export database temporal types for consistency
pub use database::temporal::types::*;

use std::collections::HashSet;

/// Stable identity for definition nodes (used for diffing across commits)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DefinitionIdentity {
    pub repository_name: String,
    pub fqn: String,
    pub definition_type: String,
}

/// Stable identity for file nodes (used for diffing across commits)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub repository_name: String,
    pub path: String,
    pub language: String,
}

/// Stable identity for file-to-definition relationships
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileDefinitionRelationshipIdentity {
    pub repository_name: String,
    pub file_path: String,
    pub definition_fqn: String,
    pub relationship_type: String,
}

/// Stable identity for definition-to-definition relationships (calls, hierarchy)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DefinitionRelationshipIdentity {
    pub repository_name: String,
    pub from_fqn: String,
    pub to_fqn: String,
    pub relationship_type: String,
}

// Interval types (ValidityInterval, DefinitionInterval, etc.) are re-exported from database::temporal::types
// TemporalIntervals is re-exported from database::temporal::types

/// Statistics about temporal analysis
#[derive(Debug, Clone)]
pub struct TemporalStats {
    pub total_commits_processed: usize,
    pub total_definition_intervals: usize,
    pub total_file_relationship_intervals: usize,
    pub total_definition_relationship_intervals: usize,
    pub analysis_duration: std::time::Duration,
}

/// Configuration for temporal analysis
#[derive(Debug, Clone)]
pub struct TemporalConfig {
    pub max_commits: Option<usize>,
    pub repository_name: String,
    pub repository_path: String,
    pub output_directory: String,
    pub database_path: Option<String>,
}

impl Default for TemporalConfig {
    fn default() -> Self {
        Self {
            max_commits: Some(100), // Default limit for safety
            repository_name: String::new(),
            repository_path: String::new(),
            output_directory: String::new(),
            database_path: None,
        }
    }
}

/// Result of temporal analysis for a single commit
#[derive(Debug)]
pub struct CommitAnalysisResult {
    pub commit: TemporalCommit,
    pub graph_data: crate::analysis::types::GraphData,
    pub present_definitions: HashSet<DefinitionIdentity>,
    pub present_files: HashSet<FileIdentity>,
    pub present_file_definition_relationships: HashSet<FileDefinitionRelationshipIdentity>,
    pub present_definition_relationships: HashSet<DefinitionRelationshipIdentity>,
}
