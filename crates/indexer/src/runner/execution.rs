use crate::indexer::RepositoryIndexer;
use crate::project::source::GitaliskFileSource;
use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use tracing::error;
use workspace_manager::WorkspaceManager;

use super::config::IndexingConfigBuilder;
use super::progress::ProgressReporter;
use super::state::WorkspaceState;

pub struct IndexingExecution {
    state: WorkspaceState,
    threads: usize,
}

impl IndexingExecution {
    pub fn new(workspace_manager: Arc<WorkspaceManager>, threads: usize) -> Self {
        Self {
            state: WorkspaceState::new(workspace_manager),
            threads,
        }
    }

    pub fn run_workspace_indexing<F>(
        &mut self,
        workspace_path: PathBuf,
        progress: F,
        cancellation_token: Option<CancellationToken>,
    ) -> Result<()>
    where
        F: FnMut(&str),
    {
        let mut reporter = ProgressReporter::new(progress);
        
        reporter.report_startup(&workspace_path.display().to_string(), self.threads);
        
        WorkspaceState::check_cancellation(&cancellation_token, "before starting")?;

        let discovery_result = self.state.get_workspace_manager()
            .register_workspace_folder(&workspace_path)
            .map_err(|e| anyhow::anyhow!("Failed to register workspace: {}", e))?;

        reporter.report_discovery(discovery_result.project_count);

        if discovery_result.project_count == 0 {
            return Ok(());
        }

        let config = IndexingConfigBuilder::build(self.threads);
        reporter.report_config(config.worker_threads, config.max_file_size);

        let workspace_folder_path = discovery_result.workspace_folder_path;
        let projects = self.state.get_workspace_manager().list_projects_in_workspace(&workspace_folder_path);

        let mut stats = IndexingStats::with_capacity(projects.len());

        for (index, project_discovery) in projects.iter().enumerate() {
            WorkspaceState::check_cancellation(&cancellation_token, "during project iteration")?;

            reporter.report_project_progress(index, projects.len(), &project_discovery.project_path);

            match self.process_single_project(
                &workspace_folder_path,
                &project_discovery.project_path,
                &config,
                &mut reporter,
                &cancellation_token,
            ) {
                Ok(project_stats) => {
                    stats.add_successful_project(project_stats);
                    reporter.report_overall_progress(stats.repositories_processed, projects.len());
                }
                Err(e) => {
                    let error_msg = format!("Failed to index repository: {}", e);
                    self.state.mark_project_error(
                        &workspace_folder_path,
                        &project_discovery.project_path,
                        error_msg.clone(),
                    )?;

                    let repo_name = project_discovery.project_path
                        .split('/')
                        .last()
                        .unwrap_or("unknown");
                    error!("  ❌ Failed to index repository '{}': {}", repo_name, error_msg);
                    continue;
                }
            }
        }

        self.report_final_summary(&mut reporter, &workspace_folder_path, stats)?;
        Ok(())
    }

    pub fn run_project_indexing<F>(
        &mut self,
        workspace_folder_path: String,
        project_path: String,
        progress: F,
        cancellation_token: Option<CancellationToken>,
    ) -> Result<()>
    where
        F: FnMut(&str),
    {
        let mut reporter = ProgressReporter::new(progress);
        
        reporter.report_project_start(&project_path);
        
        WorkspaceState::check_cancellation(&cancellation_token, "before starting")?;

        self.state.mark_project_indexing(&workspace_folder_path, &project_path)?;

        WorkspaceState::check_cancellation(&cancellation_token, "after marking as indexing")?;

        let project_info = self.state.get_workspace_manager()
            .get_project_info(&workspace_folder_path, &project_path)
            .ok_or_else(|| anyhow::anyhow!("Project not found after registration"))?;

        let config = IndexingConfigBuilder::build(self.threads);
        
        let parquet_directory = project_info.parquet_directory.to_string_lossy();
        let database_path = project_info.database_path.to_string_lossy();

        reporter.report_paths(&parquet_directory, &database_path);

        WorkspaceState::check_cancellation(&cancellation_token, "before indexing")?;

        let repo_name = project_info.project_path
            .split('/')
            .last()
            .unwrap_or("unknown")
            .to_string();

        let indexer = RepositoryIndexer::new(repo_name, project_info.project_path.clone());
        let file_source = GitaliskFileSource::new(project_info.repository);

        reporter.report_processing_start();

        match indexer.process_files_full_with_database(
            file_source,
            &config,
            &parquet_directory,
            Some(&database_path),
        ).map_err(|e| anyhow::anyhow!("Indexing failed: {}", e)) {
            Ok(result) => {
                WorkspaceState::check_cancellation(&cancellation_token, "after indexing completed")?;

                self.state.mark_project_indexed(&workspace_folder_path, &project_path)?;

                reporter.report_single_project_completion(
                    result.total_files_processed,
                    result.total_files_skipped,
                    result.total_files_errored,
                );

                if let Some(ref graph_data) = result.graph_data {
                    reporter.report_single_project_graph_data(
                        graph_data.file_nodes.len(),
                        graph_data.definition_nodes.len(),
                        graph_data.file_definition_relationships.len(),
                    );
                }

                reporter.report_single_project_database_result(result.database_loaded, &database_path);

                Ok(())
            }
            Err(e) => {
                let error_msg = format!("Failed to index project: {}", e);
                self.state.mark_project_error(&workspace_folder_path, &project_path, error_msg.clone())?;
                Err(anyhow::anyhow!("Project indexing failed: {}", error_msg))
            }
        }
    }

    fn process_single_project(
        &self,
        workspace_folder_path: &str,
        project_path: &str,
        config: &crate::indexer::IndexingConfig,
        reporter: &mut ProgressReporter<impl FnMut(&str)>,
        cancellation_token: &Option<CancellationToken>,
    ) -> Result<ProjectStats> {
        self.state.mark_project_indexing(workspace_folder_path, project_path)?;

        let project_info = self.state.get_workspace_manager()
            .get_project_info(workspace_folder_path, project_path)
            .ok_or_else(|| anyhow::anyhow!("Project not found after registration"))?;

        let repo_name = project_info.project_path
            .split('/')
            .last()
            .unwrap_or("unknown")
            .to_string();

        let parquet_directory = project_info.parquet_directory.to_string_lossy();
        let database_path = project_info.database_path.to_string_lossy();

        reporter.report_paths(&parquet_directory, &database_path);

        let indexer = RepositoryIndexer::new(repo_name, project_info.project_path.clone());
        let file_source = GitaliskFileSource::new(project_info.repository);

        reporter.report_processing_start();

        WorkspaceState::check_cancellation(cancellation_token, "before processing")?;

        let result = indexer.process_files_full_with_database(
            file_source,
            config,
            &parquet_directory,
            Some(&database_path),
        ).map_err(|e| anyhow::anyhow!("Indexing failed: {}", e))?;

        self.state.mark_project_indexed(workspace_folder_path, project_path)?;

        reporter.report_project_completion(
            1, // This is a single project, so it's always 1/1
            1,
            result.total_files_processed,
            result.total_files_skipped,
            result.total_files_errored,
            result.total_processing_time,
        );

        if let Some(ref graph_data) = result.graph_data {
            reporter.report_graph_data(
                graph_data.file_nodes.len(),
                graph_data.definition_nodes.len(),
                graph_data.file_definition_relationships.len(),
            );
        }

        if let Some(ref writer_result) = result.writer_result {
            reporter.report_parquet_files(writer_result.files_written.len(), &parquet_directory);
        }

        if let Some(ref db_path) = result.database_path {
            reporter.report_database_result(result.database_loaded, db_path);
        }

        reporter.report_errors(&result.errors);

        Ok(ProjectStats {
            files_processed: result.total_files_processed,
            files_skipped: result.total_files_skipped,
            files_errored: result.total_files_errored,
            errors: result.errors,
        })
    }

    fn report_final_summary(
        &self,
        reporter: &mut ProgressReporter<impl FnMut(&str)>,
        workspace_folder_path: &str,
        stats: IndexingStats,
    ) -> Result<()> {
        reporter.report_final_summary(
            stats.repositories_processed,
            stats.total_files_processed,
            stats.total_files_skipped,
            stats.total_files_errored,
            &stats.total_errors,
        );

        let workspace_info = self.state.get_workspace_manager()
            .get_workspace_folder_info(workspace_folder_path)
            .ok_or_else(|| anyhow::anyhow!("Failed to get workspace info"))?;

        reporter.report_workspace_status(
            &workspace_info.workspace_folder_path,
            workspace_info.project_count,
            &format!("{:?}", workspace_info.status),
        );

        if let Ok(data_info) = self.state.get_workspace_manager().get_data_directory_info() {
            reporter.report_data_directory(
                &data_info.root_path.display().to_string(),
                &data_info.format_total_size(),
                data_info.workspace_folder_count,
            );
        }

        Ok(())
    }
}

struct ProjectStats {
    files_processed: usize,
    files_skipped: usize,
    files_errored: usize,
    errors: Vec<(String, String)>,
}

struct IndexingStats {
    repositories_processed: usize,
    total_files_processed: usize,
    total_files_skipped: usize,
    total_files_errored: usize,
    total_errors: Vec<(String, String)>,
}

impl IndexingStats {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            repositories_processed: 0,
            total_files_processed: 0,
            total_files_skipped: 0,
            total_files_errored: 0,
            total_errors: Vec::with_capacity(capacity * 2),
        }
    }

    fn add_successful_project(&mut self, stats: ProjectStats) {
        self.repositories_processed += 1;
        self.total_files_processed += stats.files_processed;
        self.total_files_skipped += stats.files_skipped;
        self.total_files_errored += stats.files_errored;
        self.total_errors.extend(stats.errors);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use tempfile::TempDir;

    fn create_test_workspace_manager() -> (Arc<WorkspaceManager>, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let workspace_manager = Arc::new(
            WorkspaceManager::new_with_directory(temp_dir.path().to_path_buf()).unwrap()
        );
        (workspace_manager, temp_dir)
    }

    fn create_test_git_repo(path: &std::path::Path) {
        std::fs::create_dir_all(path).unwrap();

        std::process::Command::new("git")
            .args(["init"])
            .current_dir(path)
            .output()
            .unwrap();

        std::fs::write(path.join("README.md"), "# Test Repo").unwrap();
        std::fs::write(path.join("main.rb"), "puts 'Hello, World!'").unwrap();

        std::process::Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(path)
            .output()
            .unwrap();

        std::process::Command::new("git")
            .args(["config", "user.name", "Test User"])
            .current_dir(path)
            .output()
            .unwrap();

        std::process::Command::new("git")
            .args(["add", "."])
            .current_dir(path)
            .output()
            .unwrap();

        std::process::Command::new("git")
            .args(["commit", "-m", "Initial commit"])
            .current_dir(path)
            .output()
            .unwrap();
    }

    fn create_test_workspace() -> (Arc<WorkspaceManager>, TempDir, PathBuf) {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();
        
        // Create a mock workspace with projects
        let workspace_path = temp_dir.path().join("test_workspace");
        std::fs::create_dir_all(&workspace_path).unwrap();
        
        // Create real git repositories
        for i in 1..=2 {
            let project_path = workspace_path.join(format!("test_project{}", i));
            create_test_git_repo(&project_path);
        }
        
        (workspace_manager, temp_dir, workspace_path)
    }

    fn create_progress_capturer() -> (impl FnMut(&str), Rc<RefCell<Vec<String>>>) {
        let messages = Rc::new(RefCell::new(Vec::new()));
        let messages_clone = Rc::clone(&messages);
        
        let progress_fn = move |msg: &str| {
            messages_clone.borrow_mut().push(msg.to_string());
        };
        
        (progress_fn, messages)
    }

    #[test]
    fn test_new_indexing_execution() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let execution = IndexingExecution::new(workspace_manager.clone(), 4);
        
        assert_eq!(execution.threads, 4);
        assert!(Arc::ptr_eq(execution.state.get_workspace_manager(), &workspace_manager));
    }

    #[test]
    fn test_new_indexing_execution_zero_threads() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let execution = IndexingExecution::new(workspace_manager, 0);
        
        assert_eq!(execution.threads, 0);
    }

    #[test]
    fn test_run_workspace_indexing_empty_workspace() {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();
        let mut execution = IndexingExecution::new(workspace_manager, 4);
        
        // Create an empty workspace directory
        let empty_workspace = temp_dir.path().join("empty_workspace");
        std::fs::create_dir_all(&empty_workspace).unwrap();
        
        let (progress_fn, messages) = create_progress_capturer();
        
        let result = execution.run_workspace_indexing(empty_workspace, progress_fn, None);
        
        assert!(result.is_ok());
        let msgs = messages.borrow();
        // Should report startup, discovery, and find 0 projects
        assert!(msgs.iter().any(|m| m.contains("Starting knowledge graph indexing")));
        assert!(msgs.iter().any(|m| m.contains("Found 0 repositories")));
        assert!(msgs.iter().any(|m| m.contains("No repositories found")));
    }

    #[test]
    fn test_run_workspace_indexing_nonexistent_path() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let mut execution = IndexingExecution::new(workspace_manager, 4);
        
        let nonexistent_path = PathBuf::from("/nonexistent/path/that/does/not/exist");
        let (progress_fn, _messages) = create_progress_capturer();
        
        let result = execution.run_workspace_indexing(nonexistent_path, progress_fn, None);
        
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Failed to register workspace"));
    }

    #[test]
    fn test_run_workspace_indexing_cancellation_early() {
        let (workspace_manager, _temp_dir, workspace_path) = create_test_workspace();
        let mut execution = IndexingExecution::new(workspace_manager, 4);
        
        let token = CancellationToken::new();
        token.cancel(); // Cancel before starting
        
        let (progress_fn, _messages) = create_progress_capturer();
        
        let result = execution.run_workspace_indexing(workspace_path, progress_fn, Some(token));
        
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Operation cancelled before starting"));
    }

    #[test]
    fn test_run_project_indexing_cancellation_early() {
        let (workspace_manager, _temp_dir, workspace_path) = create_test_workspace();
        let mut execution = IndexingExecution::new(workspace_manager, 4);
        
        // Register workspace first
        let (progress_fn, _messages) = create_progress_capturer();
        execution.run_workspace_indexing(workspace_path, progress_fn, None).unwrap();
        
        let token = CancellationToken::new();
        token.cancel(); // Cancel before starting
        
        let (progress_fn2, _messages2) = create_progress_capturer();
        
        let result = execution.run_project_indexing(
            "some_workspace".to_string(),
            "some_project".to_string(),
            progress_fn2,
            Some(token),
        );
        
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Operation cancelled before starting"));
    }

    #[test]
    fn test_indexing_stats_with_capacity() {
        let stats = IndexingStats::with_capacity(5);
        
        assert_eq!(stats.repositories_processed, 0);
        assert_eq!(stats.total_files_processed, 0);
        assert_eq!(stats.total_files_skipped, 0);
        assert_eq!(stats.total_files_errored, 0);
        assert_eq!(stats.total_errors.capacity(), 10); // capacity * 2
    }

    #[test]
    fn test_indexing_stats_add_successful_project() {
        let mut stats = IndexingStats::with_capacity(2);
        
        let project_stats = ProjectStats {
            files_processed: 10,
            files_skipped: 2,
            files_errored: 1,
            errors: vec![("file1.rs".to_string(), "error1".to_string())],
        };
        
        stats.add_successful_project(project_stats);
        
        assert_eq!(stats.repositories_processed, 1);
        assert_eq!(stats.total_files_processed, 10);
        assert_eq!(stats.total_files_skipped, 2);
        assert_eq!(stats.total_files_errored, 1);
        assert_eq!(stats.total_errors.len(), 1);
        assert_eq!(stats.total_errors[0].0, "file1.rs");
    }

    #[test]
    fn test_indexing_stats_add_multiple_projects() {
        let mut stats = IndexingStats::with_capacity(3);
        
        let project1 = ProjectStats {
            files_processed: 10,
            files_skipped: 2,
            files_errored: 1,
            errors: vec![("file1.rs".to_string(), "error1".to_string())],
        };
        
        let project2 = ProjectStats {
            files_processed: 5,
            files_skipped: 1,
            files_errored: 0,
            errors: vec![],
        };
        
        let project3 = ProjectStats {
            files_processed: 20,
            files_skipped: 0,
            files_errored: 3,
            errors: vec![
                ("file2.rs".to_string(), "error2".to_string()),
                ("file3.rs".to_string(), "error3".to_string()),
            ],
        };
        
        stats.add_successful_project(project1);
        stats.add_successful_project(project2);
        stats.add_successful_project(project3);
        
        assert_eq!(stats.repositories_processed, 3);
        assert_eq!(stats.total_files_processed, 35); // 10 + 5 + 20
        assert_eq!(stats.total_files_skipped, 3); // 2 + 1 + 0
        assert_eq!(stats.total_files_errored, 4); // 1 + 0 + 3
        assert_eq!(stats.total_errors.len(), 3); // 1 + 0 + 2
    }

    #[test]
    fn test_project_stats_creation() {
        let errors = vec![
            ("file1.rs".to_string(), "Parse error".to_string()),
            ("file2.py".to_string(), "Syntax error".to_string()),
        ];
        
        let stats = ProjectStats {
            files_processed: 100,
            files_skipped: 10,
            files_errored: 2,
            errors: errors.clone(),
        };
        
        assert_eq!(stats.files_processed, 100);
        assert_eq!(stats.files_skipped, 10);
        assert_eq!(stats.files_errored, 2);
        assert_eq!(stats.errors, errors);
    }

    #[test]
    fn test_workspace_state_access() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let execution = IndexingExecution::new(workspace_manager.clone(), 4);
        
        let retrieved_manager = execution.state.get_workspace_manager();
        assert!(Arc::ptr_eq(retrieved_manager, &workspace_manager));
    }

    #[test]
    fn test_progress_reporting_during_startup() {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();
        let mut execution = IndexingExecution::new(workspace_manager, 8);
        
        // Create an empty workspace to avoid actual indexing
        let empty_workspace = temp_dir.path().join("empty_workspace");
        std::fs::create_dir_all(&empty_workspace).unwrap();
        
        let (progress_fn, messages) = create_progress_capturer();
        
        let result = execution.run_workspace_indexing(empty_workspace.clone(), progress_fn, None);
        
        assert!(result.is_ok());
        let msgs = messages.borrow();
        
        // Verify startup messages
        assert!(msgs.iter().any(|m| m.contains("🚀 Starting knowledge graph indexing")));
        assert!(msgs.iter().any(|m| m.contains(&format!("📂 Workspace: {}", empty_workspace.display()))));
        assert!(msgs.iter().any(|m| m.contains("🧵 Threads: 8")));
        assert!(msgs.iter().any(|m| m.contains("🔍 Initializing workspace manager")));
        assert!(msgs.iter().any(|m| m.contains("📚 Discovering and registering workspace")));
    }

    #[test]
    fn test_error_handling_invalid_project_path() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        let mut execution = IndexingExecution::new(workspace_manager, 4);
        
        let (progress_fn, _messages) = create_progress_capturer();
        
        let result = execution.run_project_indexing(
            "nonexistent_workspace".to_string(),
            "nonexistent_project".to_string(),
            progress_fn,
            None,
        );
        
        assert!(result.is_err());
        // Should fail when trying to mark project as indexing
        assert!(result.unwrap_err().to_string().contains("Failed to mark project as indexing"));
    }

    #[test]
    fn test_threads_configuration() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        
        let execution1 = IndexingExecution::new(workspace_manager.clone(), 1);
        let execution2 = IndexingExecution::new(workspace_manager.clone(), 16);
        let execution3 = IndexingExecution::new(workspace_manager, 0);
        
        assert_eq!(execution1.threads, 1);
        assert_eq!(execution2.threads, 16);
        assert_eq!(execution3.threads, 0);
    }
} 