use crate::temporal::commit_walker::CommitWalker;
use crate::temporal::diff::SnapshotDiffer;
use crate::temporal::intervals::IntervalTracker;
use crate::temporal::parquet_writer::TemporalParquetWriter;
use crate::temporal::snapshot::SnapshotCreator;
use crate::temporal::types::*;
use gitalisk_core::repository::gitalisk_repository::CoreGitaliskRepository;
use std::time::{Duration, Instant};
use tracing::{info, warn};

/// Main orchestrator for temporal analysis
pub struct TemporalRunner {
    pub(crate) config: TemporalConfig,
    commit_walker: CommitWalker,
    snapshot_creator: SnapshotCreator,
    parquet_writer: TemporalParquetWriter,
    use_database: bool,
    use_bulk_import: bool,
}

impl TemporalRunner {
    pub fn new(
        config: TemporalConfig,
        repository: CoreGitaliskRepository,
    ) -> Result<Self, String> {
        let commit_walker = CommitWalker::new(config.clone(), repository.clone());
        let snapshot_creator = SnapshotCreator::new(config.clone());
        let parquet_writer = TemporalParquetWriter::new(&config.output_directory)
            .map_err(|e| format!("Failed to create Parquet writer: {}", e))?;

        Ok(Self {
            config,
            commit_walker,
            snapshot_creator,
            parquet_writer,
            use_database: false,
            use_bulk_import: false,
        })
    }

    /// Enable writing temporal data to database
    pub fn with_database(mut self, _database: std::sync::Arc<database::kuzu::database::KuzuDatabase>) -> Self {
        self.use_database = true;
        self
    }

    /// Enable bulk import for efficient database loading
    pub fn with_bulk_import(mut self) -> Self {
        self.parquet_writer = self.parquet_writer.with_bulk_import();
        self.use_bulk_import = true;
        self
    }

    /// Run complete temporal analysis for the repository
    pub async fn run_temporal_analysis(&mut self) -> Result<TemporalAnalysisResult, String> {
        let start_time = Instant::now();
        info!("Starting temporal analysis for repository '{}'", self.config.repository_name);

        // Step 1: Get commits in topological order
        let commits = self.commit_walker.get_commits_topological()?;
        if commits.is_empty() {
            return Err("No commits found in repository".to_string());
        }

        info!("Found {} commits to analyze", commits.len());

        // Step 2: Analyze each commit
        let mut commit_results = Vec::new();
        for (i, commit) in commits.iter().enumerate() {
            info!("Analyzing commit {}/{}: {} ({})",
                  i + 1, commits.len(), commit.sha, commit.message);

            match self.snapshot_creator.create_snapshot(commit).await {
                Ok(result) => {
                    commit_results.push(result);
                }
                Err(e) => {
                    warn!("Failed to analyze commit {}: {}", commit.sha, e);
                    // Continue with other commits
                    continue;
                }
            }

            // Optional: Add progress logging
            if (i + 1) % 10 == 0 {
                info!("Processed {}/{} commits", i + 1, commits.len());
            }
        }

        if commit_results.is_empty() {
            return Err("Failed to analyze any commits".to_string());
        }

        info!("Successfully analyzed {} commits", commit_results.len());

        // Step 3: Compute diffs between consecutive commits
        let diffs = SnapshotDiffer::compute_sequence_diffs(&commit_results);

        // Step 4: Track intervals across all diffs
        let mut interval_tracker = IntervalTracker::new();
        for diff in &diffs {
            interval_tracker.process_diff(diff);
        }

        // Step 5: Finalize intervals for the last commit
        let final_commit_index = commit_results.last()
            .map(|r| r.commit.commit_index)
            .unwrap_or(0);
        interval_tracker.finalize_intervals(final_commit_index);

        // Step 6: Convert to final data structures
        let temporal_intervals = interval_tracker.to_temporal_intervals(&commits);
        let interval_stats = interval_tracker.get_stats();
        
        // Debug: Check commits in temporal intervals
        info!("Temporal intervals contains {} commits", temporal_intervals.commits.len());
        for (i, commit) in temporal_intervals.commits.iter().enumerate().take(3) {
            info!("  Commit {}: {} ({})", i, commit.sha, commit.message);
        }

        // Step 7: Write results to Parquet files
        info!("Writing temporal intervals to Parquet files...");
        let write_result = self.parquet_writer.write_temporal_intervals(&temporal_intervals)
            .map_err(|e| format!("Failed to write temporal intervals: {}", e))?;

        // Step 8: Write complete graph data from latest commit for temporal database
        if let Some(latest_commit_result) = commit_results.last() {
            info!("Writing complete graph data from latest commit to Parquet for temporal database...");
            let writer_service = crate::writer::WriterService::new(&self.config.output_directory)
                .map_err(|e| format!("Failed to create writer service: {}", e))?;
            
            let mut node_id_generator = crate::mutation::utils::NodeIdGenerator::new();
            let latest_graph_data = &latest_commit_result.graph_data;
            
            let _graph_write_result = writer_service.write_graph_data(latest_graph_data, &mut node_id_generator)
                .map_err(|e| format!("Failed to write complete graph data: {}", e))?;
            
            info!("✅ Complete graph data written to Parquet from latest commit");
        }

        // Always bulk import complete graph data (main + temporal) into Kuzu
        let kuzu_db = database::kuzu::database::KuzuDatabase::new();
        let dbpath = self
            .config
            .database_path
            .clone()
            .unwrap_or_else(|| format!("{}/temporal_db.kz", self.config.output_directory));
        // Mirror regular indexer behavior: force a fresh database for deterministic tests/imports
        let config = database::kuzu::config::DatabaseConfig::new(&dbpath)
            .with_buffer_size(512 * 1024 * 1024)
            .with_compression(true);
        if let Some(db) = kuzu_db.force_new_database(&dbpath, Some(config)) {
            let schema_manager = database::schema::manager::SchemaManager::new(&db);
            if let Err(e) = schema_manager.initialize_complete_schema() {
                warn!("Failed to initialize complete schema: {}", e);
            }
            if let Ok(mut conn) = database::kuzu::connection::KuzuConnection::new(&db) {
                // Import complete graph data (main + temporal) in a single transaction
                let _ = conn.transaction(|transaction_conn| {
                    schema_manager.import_complete_graph_data_from_parquet(&self.config.output_directory, transaction_conn)
                }).map_err(|e| {
                    warn!("Bulk import of complete graph data encountered an error: {}", e);
                    e
                });
            } else {
                warn!("Failed to connect to database for temporal import");
            }
        } else {
            warn!("Failed to create Kuzu database at path: {}", dbpath);
        }

        let analysis_duration = start_time.elapsed();

        info!("Temporal analysis completed in {:?}", analysis_duration);
        info!("Interval stats: {}", interval_stats);
        info!("Parquet write results: {}", write_result.summary());

        Ok(TemporalAnalysisResult {
            config: self.config.clone(),
            temporal_intervals,
            analysis_duration,
            commits_processed: commit_results.len(),
            interval_stats,
            write_result: Some(write_result),
            use_database: self.use_database,
        })
    }

    /// Get current analysis statistics without running full analysis
    pub fn get_analysis_stats(&self) -> Result<TemporalStats, String> {
        let commits = self.commit_walker.get_commits_topological()?;
        let mut stats = self.commit_walker.get_stats(&commits);
        stats.analysis_duration = Duration::default(); // Not yet analyzed
        Ok(stats)
    }
}

/// Result of temporal analysis
#[derive(Debug, Clone)]
pub struct TemporalAnalysisResult {
    pub config: TemporalConfig,
    pub temporal_intervals: TemporalIntervals,
    pub analysis_duration: Duration,
    pub commits_processed: usize,
    pub interval_stats: crate::temporal::intervals::IntervalStats,
    pub write_result: Option<crate::temporal::parquet_writer::TemporalWriteResult>,
    pub use_database: bool,
}

impl TemporalAnalysisResult {
    /// Get summary of the analysis
    pub fn summary(&self) -> String {
        let mut summary = format!(
            "Temporal Analysis Summary:\n\
             Repository: {}\n\
             Commits processed: {}\n\
             Analysis duration: {:?}\n\
             Definition intervals: {}\n\
             File intervals: {}\n\
             File-definition relationships: {}\n\
             Definition-definition relationships: {}",
            self.config.repository_name,
            self.commits_processed,
            self.analysis_duration,
            self.interval_stats.total_definition_intervals,
            self.interval_stats.total_file_intervals,
            self.interval_stats.total_file_definition_relationship_intervals,
            self.interval_stats.total_definition_relationship_intervals
        );

        if let Some(write_result) = &self.write_result {
            summary.push_str(&format!("\n\nParquet Files Written: {}\nTotal records: {}",
                write_result.files_written.len(),
                write_result.total_commits +
                write_result.total_definition_intervals +
                write_result.total_file_definition_relationship_intervals +
                write_result.total_definition_relationship_intervals
            ));
        }

        if self.use_database {
            summary.push_str("\n\n📊 Database Integration: Enabled");
            summary.push_str("\n   Temporal data written to Kuzu database tables");
        }

        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use tempfile::TempDir;

    fn create_test_repository() -> Result<(TempDir, CoreGitaliskRepository), String> {
        let temp_dir = TempDir::new().map_err(|e| format!("Failed to create temp dir: {}", e))?;
        let repo_path = temp_dir.path();

        // Initialize git repo
        std::process::Command::new("git")
            .arg("init")
            .arg(repo_path)
            .output()
            .map_err(|e| format!("Failed to init git repo: {}", e))?;

        std::process::Command::new("git")
            .arg("-C")
            .arg(repo_path)
            .arg("config")
            .arg("user.name")
            .arg("Test User")
            .output()
            .map_err(|e| format!("Failed to configure git: {}", e))?;

        std::process::Command::new("git")
            .arg("-C")
            .arg(repo_path)
            .arg("config")
            .arg("user.email")
            .arg("test@example.com")
            .output()
            .map_err(|e| format!("Failed to configure git: {}", e))?;

        // Create some files and commits
        std::fs::write(repo_path.join("math.rb"), "def add(a, b); a + b; end").unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(repo_path)
            .arg("add")
            .arg(".")
            .output()
            .map_err(|e| format!("Failed to git add: {}", e))?;

        std::process::Command::new("git")
            .arg("-C")
            .arg(repo_path)
            .arg("commit")
            .arg("-m")
            .arg("Add math.rb")
            .output()
            .map_err(|e| format!("Failed to git commit: {}", e))?;

        std::fs::write(repo_path.join("math.rb"), "def add(a, b); a + b; end\ndef multiply(a, b); a * b; end").unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(repo_path)
            .arg("add")
            .arg("math.rb")
            .output()
            .map_err(|e| format!("Failed to git add: {}", e))?;

        std::process::Command::new("git")
            .arg("-C")
            .arg(repo_path)
            .arg("commit")
            .arg("-m")
            .arg("Add multiply method")
            .output()
            .map_err(|e| format!("Failed to git commit: {}", e))?;

        let repository = CoreGitaliskRepository::new(
            repo_path.to_string_lossy().to_string(),
            repo_path.to_string_lossy().to_string(),
        );

        Ok((temp_dir, repository))
    }

    #[test]
    fn test_temporal_runner_basic() {
        let (temp_dir, repository) = create_test_repository().unwrap();

        let config = TemporalConfig {
            repository_name: "test-repo".to_string(),
            repository_path: temp_dir.path().to_string_lossy().to_string(),
            max_commits: Some(5),
            output_directory: "/tmp".to_string(),
            database_path: None,
        };

        let runner = TemporalRunner::new(config, repository).unwrap();

        // Test getting stats
        let stats = runner.get_analysis_stats().unwrap();
        assert!(stats.total_commits_processed > 0);

        // Note: Full analysis test would require implementing the snapshot creation
        // which depends on the full analysis pipeline
    }
}
