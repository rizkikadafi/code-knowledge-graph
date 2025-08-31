//! Temporal data types and structures

use serde::{Deserialize, Serialize};

/// Temporal commit metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemporalCommit {
    pub repository_name: String,
    pub commit_index: i32,
    pub sha: String,
    pub committed_at: String,
    pub author: String,
    pub message: String,
    pub parent_shas: Vec<String>,
}

/// Validity interval for temporal entities
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidityInterval {
    pub valid_from_commit_index: i32,
    pub valid_to_commit_index: Option<i32>,
}

/// Definition interval with temporal validity
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefinitionInterval {
    pub repository_name: String,
    pub fqn: String,
    pub definition_type: String,
    pub primary_file_path_first_seen: String,
    pub interval: ValidityInterval,
}

/// File-definition relationship interval
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDefinitionRelationshipInterval {
    pub repository_name: String,
    pub file_path: String,
    pub definition_fqn: String,
    pub relationship_type: String,
    pub interval: ValidityInterval,
}

/// Definition-definition relationship interval
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefinitionRelationshipInterval {
    pub repository_name: String,
    pub from_fqn: String,
    pub to_fqn: String,
    pub relationship_type: String,
    pub interval: ValidityInterval,
}

/// Temporal intervals container
#[derive(Debug, Clone, Default)]
pub struct TemporalIntervals {
    pub commits: Vec<TemporalCommit>,
    pub definition_intervals: Vec<DefinitionInterval>,
    pub file_definition_relationship_intervals: Vec<FileDefinitionRelationshipInterval>,
    pub definition_relationship_intervals: Vec<DefinitionRelationshipInterval>,
}

/// Temporal analysis statistics
#[derive(Debug, Clone)]
pub struct TemporalStats {
    pub total_commits_processed: usize,
    pub total_definition_intervals: usize,
    pub total_file_definition_relationship_intervals: usize,
    pub total_definition_relationship_intervals: usize,
    pub analysis_duration: std::time::Duration,
}
