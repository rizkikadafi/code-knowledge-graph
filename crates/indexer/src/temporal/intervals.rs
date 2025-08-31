use crate::temporal::diff::CommitDiff;
use crate::temporal::types::*;
use std::collections::HashMap;
use tracing::{debug, info};

/// Tracks temporal validity intervals for entities across commits
pub struct IntervalTracker {
    /// Open intervals keyed by entity identity
    definition_intervals: HashMap<DefinitionIdentity, ValidityInterval>,
    file_intervals: HashMap<FileIdentity, ValidityInterval>,
    file_definition_relationship_intervals: HashMap<FileDefinitionRelationshipIdentity, ValidityInterval>,
    definition_relationship_intervals: HashMap<DefinitionRelationshipIdentity, ValidityInterval>,
}

impl IntervalTracker {
    pub fn new() -> Self {
        Self {
            definition_intervals: HashMap::new(),
            file_intervals: HashMap::new(),
            file_definition_relationship_intervals: HashMap::new(),
            definition_relationship_intervals: HashMap::new(),
        }
    }

    /// Process a commit diff and update intervals accordingly
    pub fn process_diff(&mut self, diff: &CommitDiff) {
        debug!("Processing diff for commit {}", diff.commit_index);

        // Process definitions
        self.process_definition_diff(diff);

        // Process files
        self.process_file_diff(diff);

        // Process file-definition relationships
        self.process_file_definition_relationship_diff(diff);

        // Process definition-definition relationships
        self.process_definition_relationship_diff(diff);
    }

    /// Process definition changes from the diff
    fn process_definition_diff(&mut self, diff: &CommitDiff) {
        // Handle added definitions - start new intervals
        for definition in &diff.added_definitions {
            self.definition_intervals.insert(
                definition.clone(),
                ValidityInterval {
                    valid_from_commit_index: diff.commit_index,
                    valid_to_commit_index: None,
                },
            );
        }

        // Handle removed definitions - close intervals
        for definition in &diff.removed_definitions {
            if let Some(interval) = self.definition_intervals.get_mut(definition) {
                interval.valid_to_commit_index = Some(diff.commit_index - 1);
            }
        }

        // Present definitions continue their intervals (no action needed)
        // They were already open from previous processing
    }

    /// Process file changes from the diff
    fn process_file_diff(&mut self, diff: &CommitDiff) {
        // Handle added files
        for file in &diff.added_files {
            self.file_intervals.insert(
                file.clone(),
                ValidityInterval {
                    valid_from_commit_index: diff.commit_index,
                    valid_to_commit_index: None,
                },
            );
        }

        // Handle removed files
        for file in &diff.removed_files {
            if let Some(interval) = self.file_intervals.get_mut(file) {
                interval.valid_to_commit_index = Some(diff.commit_index - 1);
            }
        }
    }

    /// Process file-definition relationship changes
    fn process_file_definition_relationship_diff(&mut self, diff: &CommitDiff) {
        // Handle added relationships
        for rel in &diff.added_file_definition_relationships {
            self.file_definition_relationship_intervals.insert(
                rel.clone(),
                ValidityInterval {
                    valid_from_commit_index: diff.commit_index,
                    valid_to_commit_index: None,
                },
            );
        }

        // Handle removed relationships
        for rel in &diff.removed_file_definition_relationships {
            if let Some(interval) = self.file_definition_relationship_intervals.get_mut(rel) {
                interval.valid_to_commit_index = Some(diff.commit_index - 1);
            }
        }
    }

    /// Process definition-definition relationship changes
    fn process_definition_relationship_diff(&mut self, diff: &CommitDiff) {
        // Handle added relationships
        for rel in &diff.added_definition_relationships {
            self.definition_relationship_intervals.insert(
                rel.clone(),
                ValidityInterval {
                    valid_from_commit_index: diff.commit_index,
                    valid_to_commit_index: None,
                },
            );
        }

        // Handle removed relationships
        for rel in &diff.removed_definition_relationships {
            if let Some(interval) = self.definition_relationship_intervals.get_mut(rel) {
                interval.valid_to_commit_index = Some(diff.commit_index - 1);
            }
        }
    }

    /// Finalize all open intervals (call at the end of analysis)
    pub fn finalize_intervals(&mut self, final_commit_index: i32) {
        info!("Finalizing intervals at commit {}", final_commit_index);

        // Close all remaining open definition intervals
        for interval in self.definition_intervals.values_mut() {
            if interval.valid_to_commit_index.is_none() {
                interval.valid_to_commit_index = Some(final_commit_index);
            }
        }

        // Close all remaining open file intervals
        for interval in self.file_intervals.values_mut() {
            if interval.valid_to_commit_index.is_none() {
                interval.valid_to_commit_index = Some(final_commit_index);
            }
        }

        // Close all remaining open file-definition relationship intervals
        for interval in self.file_definition_relationship_intervals.values_mut() {
            if interval.valid_to_commit_index.is_none() {
                interval.valid_to_commit_index = Some(final_commit_index);
            }
        }

        // Close all remaining open definition-definition relationship intervals
        for interval in self.definition_relationship_intervals.values_mut() {
            if interval.valid_to_commit_index.is_none() {
                interval.valid_to_commit_index = Some(final_commit_index);
            }
        }
    }

    /// Convert tracked intervals to final data structures
    pub fn to_temporal_intervals(
        &self,
        commits: &[TemporalCommit],
    ) -> TemporalIntervals {
        let mut result = TemporalIntervals::default();

        // Add commits
        result.commits = commits.to_vec();

        // Convert definition intervals
        for (identity, interval) in &self.definition_intervals {
            result.definition_intervals.push(DefinitionInterval {
                repository_name: identity.repository_name.clone(),
                fqn: identity.fqn.clone(),
                definition_type: identity.definition_type.clone(),
                primary_file_path_first_seen: String::new(), // TODO: Track this
                interval: interval.clone(),
            });
        }

        // Convert file-definition relationship intervals
        for (identity, interval) in &self.file_definition_relationship_intervals {
            result.file_definition_relationship_intervals.push(FileDefinitionRelationshipInterval {
                repository_name: identity.repository_name.clone(),
                file_path: identity.file_path.clone(),
                definition_fqn: identity.definition_fqn.clone(),
                relationship_type: identity.relationship_type.clone(),
                interval: interval.clone(),
            });
        }

        // Convert definition-definition relationship intervals
        for (identity, interval) in &self.definition_relationship_intervals {
            result.definition_relationship_intervals.push(DefinitionRelationshipInterval {
                repository_name: identity.repository_name.clone(),
                from_fqn: identity.from_fqn.clone(),
                to_fqn: identity.to_fqn.clone(),
                relationship_type: identity.relationship_type.clone(),
                interval: interval.clone(),
            });
        }

        result
    }

    /// Get statistics about the tracked intervals
    pub fn get_stats(&self) -> IntervalStats {
        IntervalStats {
            total_definition_intervals: self.definition_intervals.len(),
            total_file_intervals: self.file_intervals.len(),
            total_file_definition_relationship_intervals: self.file_definition_relationship_intervals.len(),
            total_definition_relationship_intervals: self.definition_relationship_intervals.len(),
            open_definition_intervals: self.definition_intervals.values()
                .filter(|i| i.valid_to_commit_index.is_none())
                .count(),
            open_file_intervals: self.file_intervals.values()
                .filter(|i| i.valid_to_commit_index.is_none())
                .count(),
        }
    }
}

/// Statistics about tracked intervals
#[derive(Debug, Clone)]
pub struct IntervalStats {
    pub total_definition_intervals: usize,
    pub total_file_intervals: usize,
    pub total_file_definition_relationship_intervals: usize,
    pub total_definition_relationship_intervals: usize,
    pub open_definition_intervals: usize,
    pub open_file_intervals: usize,
}

impl std::fmt::Display for IntervalStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Interval Stats: {} defns ({} open), {} files ({} open), {} file-def rels, {} def-def rels",
            self.total_definition_intervals,
            self.open_definition_intervals,
            self.total_file_intervals,
            self.open_file_intervals,
            self.total_file_definition_relationship_intervals,
            self.total_definition_relationship_intervals
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporal::diff::CommitDiff;
    use std::collections::HashSet;

    fn create_test_definition_identity(fqn: &str) -> DefinitionIdentity {
        DefinitionIdentity {
            repository_name: "test-repo".to_string(),
            fqn: fqn.to_string(),
            definition_type: "method".to_string(),
        }
    }

    #[test]
    fn test_interval_tracker_basic() {
        let mut tracker = IntervalTracker::new();

        // Create a simple diff for commit 0
        let diff = CommitDiff {
            commit_index: 0,
            added_definitions: vec![create_test_definition_identity("Math::add")].into_iter().collect(),
            removed_definitions: HashSet::new(),
            present_definitions: HashSet::new(),
            added_files: HashSet::new(),
            removed_files: HashSet::new(),
            present_files: HashSet::new(),
            added_file_definition_relationships: HashSet::new(),
            removed_file_definition_relationships: HashSet::new(),
            present_file_definition_relationships: HashSet::new(),
            added_definition_relationships: HashSet::new(),
            removed_definition_relationships: HashSet::new(),
            present_definition_relationships: HashSet::new(),
        };

        tracker.process_diff(&diff);

        // Check that interval was opened
        let identity = create_test_definition_identity("Math::add");
        assert!(tracker.definition_intervals.contains_key(&identity));
        assert_eq!(tracker.definition_intervals[&identity].valid_from_commit_index, 0);
        assert!(tracker.definition_intervals[&identity].valid_to_commit_index.is_none());

        // Create a diff for commit 1 with the same definition present
        let diff2 = CommitDiff {
            commit_index: 1,
            added_definitions: HashSet::new(),
            removed_definitions: HashSet::new(),
            present_definitions: vec![create_test_definition_identity("Math::add")].into_iter().collect(),
            added_files: HashSet::new(),
            removed_files: HashSet::new(),
            present_files: HashSet::new(),
            added_file_definition_relationships: HashSet::new(),
            removed_file_definition_relationships: HashSet::new(),
            present_file_definition_relationships: HashSet::new(),
            added_definition_relationships: HashSet::new(),
            removed_definition_relationships: HashSet::new(),
            present_definition_relationships: HashSet::new(),
        };

        tracker.process_diff(&diff2);

        // Interval should still be open
        assert!(tracker.definition_intervals[&identity].valid_to_commit_index.is_none());

        // Create a diff for commit 2 where the definition is removed
        let diff3 = CommitDiff {
            commit_index: 2,
            added_definitions: HashSet::new(),
            removed_definitions: vec![create_test_definition_identity("Math::add")].into_iter().collect(),
            present_definitions: HashSet::new(),
            added_files: HashSet::new(),
            removed_files: HashSet::new(),
            present_files: HashSet::new(),
            added_file_definition_relationships: HashSet::new(),
            removed_file_definition_relationships: HashSet::new(),
            present_file_definition_relationships: HashSet::new(),
            added_definition_relationships: HashSet::new(),
            removed_definition_relationships: HashSet::new(),
            present_definition_relationships: HashSet::new(),
        };

        tracker.process_diff(&diff3);

        // Interval should be closed at commit 1
        assert_eq!(tracker.definition_intervals[&identity].valid_to_commit_index, Some(1));

        let stats = tracker.get_stats();
        assert_eq!(stats.total_definition_intervals, 1);
        assert_eq!(stats.open_definition_intervals, 0);
    }

    #[test]
    fn test_finalize_intervals() {
        let mut tracker = IntervalTracker::new();

        let diff = CommitDiff {
            commit_index: 0,
            added_definitions: vec![create_test_definition_identity("Math::add")].into_iter().collect(),
            removed_definitions: HashSet::new(),
            present_definitions: HashSet::new(),
            added_files: HashSet::new(),
            removed_files: HashSet::new(),
            present_files: HashSet::new(),
            added_file_definition_relationships: HashSet::new(),
            removed_file_definition_relationships: HashSet::new(),
            present_file_definition_relationships: HashSet::new(),
            added_definition_relationships: HashSet::new(),
            removed_definition_relationships: HashSet::new(),
            present_definition_relationships: HashSet::new(),
        };

        tracker.process_diff(&diff);
        tracker.finalize_intervals(5);

        let identity = create_test_definition_identity("Math::add");
        assert_eq!(tracker.definition_intervals[&identity].valid_to_commit_index, Some(5));
    }
}
