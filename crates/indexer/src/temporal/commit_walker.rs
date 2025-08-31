use crate::temporal::types::{TemporalCommit, TemporalConfig, TemporalStats};
use gitalisk_core::repository::gitalisk_repository::CoreGitaliskRepository;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};
use tracing::{info, warn};

/// Walks git commits in topological order for temporal analysis
pub struct CommitWalker {
    config: TemporalConfig,
    repository: CoreGitaliskRepository,
}

impl CommitWalker {
    pub fn new(config: TemporalConfig, repository: CoreGitaliskRepository) -> Self {
        Self {
            config,
            repository,
        }
    }

    /// Get all commits in topological order (oldest to newest)
    pub fn get_commits_topological(&self) -> Result<Vec<TemporalCommit>, String> {
        let start_time = Instant::now();
        info!(
            "Walking commits for repository '{}' at '{}'",
            self.config.repository_name, self.config.repository_path
        );

        // Get current HEAD commit
        let head_sha = match self.repository.get_current_commit_hash() {
            Ok(sha) => sha,
            Err(e) => return Err(format!("Failed to get HEAD commit: {}", e)),
        };

        // Get commit history using git log
        let commits = self.get_commit_history(&head_sha)?;
        let mut commits = self.assign_topological_order(commits);

        // Apply limit if specified
        if let Some(max_commits) = self.config.max_commits {
            if commits.len() > max_commits {
                warn!(
                    "Limiting to {} commits (found {})",
                    max_commits,
                    commits.len()
                );
                commits.truncate(max_commits);
            }
        }

        let duration = start_time.elapsed();
        info!(
            "Found {} commits in {:?} for repository '{}'",
            commits.len(),
            duration,
            self.config.repository_name
        );

        Ok(commits)
    }

    /// Get commit history using git log command
    fn get_commit_history(&self, _head_sha: &str) -> Result<Vec<TemporalCommit>, String> {
        use std::process::Command;

        let output = Command::new("git")
            .arg("-C")
            .arg(&self.config.repository_path)
            .arg("log")
            .arg("--pretty=format:%H|%an|%ae|%ai|%s|%P")
            .arg("--topo-order") // Ensure topological ordering
            .arg("--reverse")    // Oldest first
            .arg("--all")        // Include all branches
            .arg("--full-history")
            .output()
            .map_err(|e| format!("Failed to execute git log: {}", e))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Git log failed: {}", stderr));
        }

        let stdout = String::from_utf8(output.stdout)
            .map_err(|e| format!("Invalid UTF-8 in git output: {}", e))?;

        let mut commits = Vec::new();
        for (index, line) in stdout.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }

            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() < 6 {
                warn!("Skipping malformed commit line: {}", line);
                continue;
            }

            let sha = parts[0].trim().to_string();
            let author = parts[1].trim().to_string();
            let _author_email = parts[2].trim().to_string(); // Not storing for now
            let committed_at = parts[3].trim().to_string();
            let message = parts[4].trim().to_string();
            let parent_shas: Vec<String> = parts[5]
                .split_whitespace()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();

            commits.push(TemporalCommit {
                repository_name: self.config.repository_name.clone(),
                commit_index: index as i32,
                sha,
                committed_at,
                author,
                message,
                parent_shas,
            });
        }

        // Reverse to get oldest first (git log --reverse gives oldest first)
        commits.reverse();

        Ok(commits)
    }

    /// Assign topological order (commit_index) to commits
    fn assign_topological_order(&self, commits: Vec<TemporalCommit>) -> Vec<TemporalCommit> {
        // Create SHA to commit mapping
        let mut sha_to_commit: HashMap<String, TemporalCommit> = commits
            .into_iter()
            .map(|commit| (commit.sha.clone(), commit))
            .collect();

        // Build adjacency list for topological sort
        let mut adj_list: HashMap<String, Vec<String>> = HashMap::new();
        let mut in_degree: HashMap<String, usize> = HashMap::new();
        let mut all_shas: HashSet<String> = HashSet::new();

        // Initialize all commits
        for (sha, _commit) in &sha_to_commit {
            all_shas.insert(sha.clone());
            in_degree.insert(sha.clone(), 0);
            adj_list.insert(sha.clone(), Vec::new());
        }

        // Build graph (parent -> child relationships)
        for (sha, commit) in &sha_to_commit {
            for parent_sha in &commit.parent_shas {
                if sha_to_commit.contains_key(parent_sha) {
                    adj_list
                        .entry(parent_sha.clone())
                        .or_insert_with(Vec::new)
                        .push(sha.clone());
                    *in_degree.entry(sha.clone()).or_insert(0) += 1;
                }
            }
        }

        // Topological sort using Kahn's algorithm
        let mut queue: VecDeque<String> = VecDeque::new();
        let mut result = Vec::new();
        let mut order = 0;

        // Start with commits that have no parents (roots)
        for sha in &all_shas {
            if *in_degree.get(sha).unwrap_or(&0) == 0 {
                queue.push_back(sha.clone());
            }
        }

        while let Some(sha) = queue.pop_front() {
            if let Some(mut commit) = sha_to_commit.remove(&sha) {
                commit.commit_index = order;
                result.push(commit);
                order += 1;

                // Decrease in-degree of neighbors
                if let Some(neighbors) = adj_list.get(&sha) {
                    for neighbor in neighbors {
                        if let Some(degree) = in_degree.get_mut(neighbor) {
                            *degree = degree.saturating_sub(1);
                            if *degree == 0 {
                                queue.push_back(neighbor.clone());
                            }
                        }
                    }
                }
            }
        }

        // Handle any remaining commits (cycles, etc.)
        for (_, commit) in sha_to_commit {
            let mut commit = commit;
            commit.commit_index = order;
            result.push(commit);
            order += 1;
        }

        // Sort by commit_index to ensure proper order
        result.sort_by_key(|c| c.commit_index);

        result
    }

    /// Get statistics about the commit walk
    pub fn get_stats(&self, commits: &[TemporalCommit]) -> TemporalStats {
        TemporalStats {
            total_commits_processed: commits.len(),
            total_definition_intervals: 0, // Will be filled by analysis
            total_file_relationship_intervals: 0,
            total_definition_relationship_intervals: 0,
            analysis_duration: Duration::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gitalisk_core::repository::testing::local::LocalGitRepository;

    #[test]
    fn test_commit_walker_basic() {
        let mut repo = LocalGitRepository::new(None);

        // Create some commits
        repo.fs.create_file("file1.txt", Some("content 1"));
        repo.add_all();
        repo.commit("First commit");

        repo.fs.create_file("file2.txt", Some("content 2"));
        repo.add_all();
        repo.commit("Second commit");

        let repository = CoreGitaliskRepository::new(
            repo.path.to_string_lossy().to_string(),
            repo.path.to_string_lossy().to_string(),
        );

        let config = TemporalConfig {
            repository_name: "test-repo".to_string(),
            repository_path: repo.path.to_string_lossy().to_string(),
            max_commits: Some(10),
            output_directory: "/tmp".to_string(),
            database_path: None,
        };

        let walker = CommitWalker::new(config, repository);
        let commits = walker.get_commits_topological().unwrap();

        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].commit_index, 0);
        assert_eq!(commits[1].commit_index, 1);
        assert_eq!(commits[0].message, "First commit");
        assert_eq!(commits[1].message, "Second commit");
    }
}
