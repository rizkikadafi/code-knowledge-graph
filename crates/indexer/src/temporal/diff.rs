use crate::temporal::types::*;
use std::collections::HashSet;
use tracing::info;

/// Computes differences between commit snapshots
pub struct SnapshotDiffer;

impl SnapshotDiffer {
    /// Compute differences between two commit analysis results
    pub fn compute_diff(
        current: &CommitAnalysisResult,
        previous: Option<&CommitAnalysisResult>,
    ) -> CommitDiff {
        let current_commit_index = current.commit.commit_index;

        // If no previous commit, all entities are newly added
        if previous.is_none() {
            return CommitDiff {
                commit_index: current_commit_index,
                added_definitions: current.present_definitions.clone(),
                removed_definitions: HashSet::new(),
                present_definitions: HashSet::new(),
                added_files: current.present_files.clone(),
                removed_files: HashSet::new(),
                present_files: HashSet::new(),
                added_file_definition_relationships: current.present_file_definition_relationships.clone(),
                removed_file_definition_relationships: HashSet::new(),
                present_file_definition_relationships: HashSet::new(),
                added_definition_relationships: current.present_definition_relationships.clone(),
                removed_definition_relationships: HashSet::new(),
                present_definition_relationships: HashSet::new(),
            };
        }

        let previous = previous.unwrap();

        // Compute differences for each entity type
        let added_definitions = &current.present_definitions - &previous.present_definitions;
        let removed_definitions = &previous.present_definitions - &current.present_definitions;
        let present_definitions = &current.present_definitions & &previous.present_definitions;

        let added_files = &current.present_files - &previous.present_files;
        let removed_files = &previous.present_files - &current.present_files;
        let present_files = &current.present_files & &previous.present_files;

        let added_file_definition_relationships = &current.present_file_definition_relationships - &previous.present_file_definition_relationships;
        let removed_file_definition_relationships = &previous.present_file_definition_relationships - &current.present_file_definition_relationships;
        let present_file_definition_relationships = &current.present_file_definition_relationships & &previous.present_file_definition_relationships;

        let added_definition_relationships = &current.present_definition_relationships - &previous.present_definition_relationships;
        let removed_definition_relationships = &previous.present_definition_relationships - &current.present_definition_relationships;
        let present_definition_relationships = &current.present_definition_relationships & &previous.present_definition_relationships;

        info!(
            "Commit {} diff: +{} -{} defns, +{} -{} files, +{} -{} file-def rels, +{} -{} def-def rels",
            current_commit_index,
            added_definitions.len(),
            removed_definitions.len(),
            added_files.len(),
            removed_files.len(),
            added_file_definition_relationships.len(),
            removed_file_definition_relationships.len(),
            added_definition_relationships.len(),
            removed_definition_relationships.len()
        );

        CommitDiff {
            commit_index: current_commit_index,
            added_definitions,
            removed_definitions,
            present_definitions,
            added_files,
            removed_files,
            present_files,
            added_file_definition_relationships,
            removed_file_definition_relationships,
            present_file_definition_relationships,
            added_definition_relationships,
            removed_definition_relationships,
            present_definition_relationships,
        }
    }

    /// Compute diffs for a sequence of commits
    pub fn compute_sequence_diffs(
        commit_results: &[CommitAnalysisResult],
    ) -> Vec<CommitDiff> {
        let mut diffs = Vec::new();
        let mut previous_result: Option<&CommitAnalysisResult> = None;

        for result in commit_results {
            let diff = Self::compute_diff(result, previous_result);
            diffs.push(diff);
            previous_result = Some(result);
        }

        info!("Computed {} commit diffs", diffs.len());
        diffs
    }
}

/// Represents the differences between two commit snapshots
#[derive(Debug, Clone)]
pub struct CommitDiff {
    pub commit_index: i32,
    pub added_definitions: HashSet<DefinitionIdentity>,
    pub removed_definitions: HashSet<DefinitionIdentity>,
    pub present_definitions: HashSet<DefinitionIdentity>,
    pub added_files: HashSet<FileIdentity>,
    pub removed_files: HashSet<FileIdentity>,
    pub present_files: HashSet<FileIdentity>,
    pub added_file_definition_relationships: HashSet<FileDefinitionRelationshipIdentity>,
    pub removed_file_definition_relationships: HashSet<FileDefinitionRelationshipIdentity>,
    pub present_file_definition_relationships: HashSet<FileDefinitionRelationshipIdentity>,
    pub added_definition_relationships: HashSet<DefinitionRelationshipIdentity>,
    pub removed_definition_relationships: HashSet<DefinitionRelationshipIdentity>,
    pub present_definition_relationships: HashSet<DefinitionRelationshipIdentity>,
}

#[cfg(test)]
mod tests {
    use super::*;


    fn create_test_commit(commit_index: i32) -> TemporalCommit {
        TemporalCommit {
            repository_name: "test-repo".to_string(),
            commit_index,
            sha: format!("sha{}", commit_index),
            committed_at: format!("2024-01-0{}", commit_index),
            author: "Test Author".to_string(),
            message: format!("Commit {}", commit_index),
            parent_shas: vec![],
        }
    }

    fn create_test_definition_identity(fqn: &str) -> DefinitionIdentity {
        DefinitionIdentity {
            repository_name: "test-repo".to_string(),
            fqn: fqn.to_string(),
            definition_type: "method".to_string(),
        }
    }

    #[test]
    fn test_compute_diff_first_commit() {
        let commit = create_test_commit(0);
        let current_result = CommitAnalysisResult {
            commit: commit.clone(),
            graph_data: crate::analysis::types::GraphData::default(),
            present_definitions: vec![
                create_test_definition_identity("Math::add"),
                create_test_definition_identity("Math::sum"),
            ].into_iter().collect(),
            present_files: HashSet::new(),
            present_file_definition_relationships: HashSet::new(),
            present_definition_relationships: HashSet::new(),
        };

        let diff = SnapshotDiffer::compute_diff(&current_result, None);

        assert_eq!(diff.commit_index, 0);
        assert_eq!(diff.added_definitions.len(), 2);
        assert_eq!(diff.removed_definitions.len(), 0);
        assert_eq!(diff.present_definitions.len(), 0);
    }

    #[test]
    fn test_compute_diff_with_changes() {
        let commit1 = create_test_commit(0);
        let result1 = CommitAnalysisResult {
            commit: commit1,
            graph_data: crate::analysis::types::GraphData::default(),
            present_definitions: vec![
                create_test_definition_identity("Math::add"),
                create_test_definition_identity("Math::sum"),
            ].into_iter().collect(),
            present_files: HashSet::new(),
            present_file_definition_relationships: HashSet::new(),
            present_definition_relationships: HashSet::new(),
        };

        let commit2 = create_test_commit(1);
        let result2 = CommitAnalysisResult {
            commit: commit2,
            graph_data: crate::analysis::types::GraphData::default(),
            present_definitions: vec![
                create_test_definition_identity("Math::add"), // still present
                create_test_definition_identity("Math::multiply"), // new
            ].into_iter().collect(),
            present_files: HashSet::new(),
            present_file_definition_relationships: HashSet::new(),
            present_definition_relationships: HashSet::new(),
        };

        let diff = SnapshotDiffer::compute_diff(&result2, Some(&result1));

        assert_eq!(diff.commit_index, 1);
        assert_eq!(diff.added_definitions.len(), 1); // multiply added
        assert_eq!(diff.removed_definitions.len(), 1); // sum removed
        assert_eq!(diff.present_definitions.len(), 1); // add still present
    }

    #[test]
    fn test_compute_sequence_diffs() {
        let commits = vec![
            create_test_commit(0),
            create_test_commit(1),
            create_test_commit(2),
        ];

        let results: Vec<CommitAnalysisResult> = commits
            .into_iter()
            .enumerate()
            .map(|(i, commit)| CommitAnalysisResult {
                commit,
                graph_data: crate::analysis::types::GraphData::default(),
                present_definitions: vec![create_test_definition_identity(&format!("Def{}", i))].into_iter().collect(),
                present_files: HashSet::new(),
                present_file_definition_relationships: HashSet::new(),
                present_definition_relationships: HashSet::new(),
            })
            .collect();

        let diffs = SnapshotDiffer::compute_sequence_diffs(&results);

        assert_eq!(diffs.len(), 3);
        assert_eq!(diffs[0].added_definitions.len(), 1); // First commit: 1 added
        assert_eq!(diffs[0].removed_definitions.len(), 0);
        assert_eq!(diffs[1].added_definitions.len(), 1); // Second commit: 1 added, 1 removed
        assert_eq!(diffs[1].removed_definitions.len(), 1);
        assert_eq!(diffs[2].added_definitions.len(), 1); // Third commit: 1 added, 1 removed
        assert_eq!(diffs[2].removed_definitions.len(), 1);
    }
}
