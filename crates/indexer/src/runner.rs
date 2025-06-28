use crate::indexer::{IndexingConfig, RepositoryIndexer};
use crate::project::source::GitaliskFileSource;
use anyhow::Result;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use workspace_manager::{ProjectInfo, WorkspaceManager};

#[derive(Debug, Clone)]
pub struct IndexingStats {
    pub total_files_processed: usize,
    pub total_files_skipped: usize,
    pub total_files_errored: usize,
    pub total_errors: Vec<(String, String)>,
    pub repositories_processed: usize,
    pub total_processing_time: Duration,
}

impl IndexingStats {
    pub fn new() -> Self {
        Self {
            total_files_processed: 0,
            total_files_skipped: 0,
            total_files_errored: 0,
            total_errors: Vec::new(),
            repositories_processed: 0,
            total_processing_time: Duration::from_secs(0),
        }
    }

    pub fn add_project_result(&mut self, result: &crate::indexer::RepositoryIndexingResult) {
        self.total_files_processed += result.total_files_processed;
        self.total_files_skipped += result.total_files_skipped;
        self.total_files_errored += result.total_files_errored;
        self.total_errors.extend(result.errors.clone());
        self.repositories_processed += 1;
    }

    pub fn files_per_second(&self) -> f64 {
        if self.total_processing_time.as_secs_f64() > 0.0 {
            self.total_files_processed as f64 / self.total_processing_time.as_secs_f64()
        } else {
            0.0
        }
    }
}

impl Default for IndexingStats {
    fn default() -> Self {
        Self::new()
    }
}

pub fn run_workspace_indexer<F>(
    workspace_manager: &WorkspaceManager,
    workspace_path: PathBuf,
    config: &IndexingConfig,
    mut progress: F,
) -> Result<IndexingStats>
where
    F: FnMut(&str),
{
    let start_time = Instant::now();
    progress("🚀 Starting workspace indexing...");
    progress(&format!("📂 Workspace: {}", workspace_path.display()));

    let discovery_result = discover_workspace(workspace_manager, &workspace_path, &mut progress)?;

    if discovery_result.projects_found.is_empty() {
        progress("ℹ️ No repositories found in workspace");
        return Ok(IndexingStats::new());
    }

    report_indexing_config(config, &mut progress);
    let mut stats = IndexingStats::new();

    let workspace_folder_path = discovery_result.workspace_folder_path;
    let projects = discovery_result.projects_found;

    for (index, project_info) in projects.iter().enumerate() {
        let repo_progress = (index + 1) as f64 / projects.len() as f64 * 100.0;
        progress(&format!(
            "\n📖 Processing repository {}/{} ({:.1}%): {}",
            index + 1,
            projects.len(),
            repo_progress,
            project_info.project_path
        ));

        match index_single_project(
            workspace_manager,
            &workspace_folder_path,
            project_info,
            config,
            &mut progress,
        ) {
            Ok(result) => {
                stats.add_project_result(&result);
                report_project_success(&result, &mut progress, stats.repositories_processed, projects.len());
            }
            Err(e) => {
                if let Err(handle_err) = handle_project_error(workspace_manager, &workspace_folder_path, &project_info.project_path, e, &mut progress) {
                    progress(&format!("  ⚠️ Failed to handle project error: {}", handle_err));
                }
            }
        }
    }

    stats.total_processing_time = start_time.elapsed();
    report_final_stats(&stats, workspace_manager, &workspace_folder_path, &mut progress)?;

    Ok(stats)
}

pub fn run_project_indexer<F>(
    workspace_manager: &WorkspaceManager,
    workspace_folder_path: String,
    project_path: String,
    config: &IndexingConfig,
    mut progress: F,
) -> Result<crate::indexer::RepositoryIndexingResult>
where
    F: FnMut(&str),
{
    progress("🚀 Starting project indexing...");
    progress(&format!("📂 Workspace: {}", workspace_folder_path));
    progress(&format!("📁 Project: {}", project_path));

    let project_info = workspace_manager
        .get_project_info(&workspace_folder_path, &project_path)
        .ok_or_else(|| anyhow::anyhow!("Project not found: {}", project_path))?;

    report_indexing_config(config, &mut progress);
    index_single_project(workspace_manager, &workspace_folder_path, &project_info, config, &mut progress)
}

fn discover_workspace<F>(
    workspace_manager: &WorkspaceManager,
    workspace_path: &PathBuf,
    progress: &mut F,
) -> Result<workspace_manager::DiscoveryResult>
where
    F: FnMut(&str),
{
    progress("📚 Discovering and registering workspace...");
    let discovery_result = workspace_manager
        .register_workspace_folder(workspace_path)
        .map_err(|e| anyhow::anyhow!("Failed to register workspace: {}", e))?;

    progress(&format!(
        "📚 Found {} repositories in workspace",
        discovery_result.projects_found.len()
    ));

    Ok(discovery_result)
}

fn report_indexing_config<F>(config: &IndexingConfig, progress: &mut F)
where
    F: FnMut(&str),
{
    progress("⚙️ Indexing configuration:");
    progress(&format!(
        "  • Worker threads: {}",
        if config.worker_threads == 0 {
            num_cpus::get()
        } else {
            config.worker_threads
        }
    ));
    progress(&format!(
        "  • Max file size: {} MB",
        config.max_file_size / 1_000_000
    ));
    progress(&format!(
        "  • Respect .gitignore: {}",
        config.respect_gitignore
    ));
}

fn index_single_project<F>(
    workspace_manager: &WorkspaceManager,
    workspace_folder_path: &str,
    project_info: &ProjectInfo,
    config: &IndexingConfig,
    progress: &mut F,
) -> Result<crate::indexer::RepositoryIndexingResult>
where
    F: FnMut(&str),
{
    workspace_manager
        .mark_project_indexing(workspace_folder_path, &project_info.project_path)
        .map_err(|e| anyhow::anyhow!("Failed to mark project as indexing: {}", e))?;

    let repo_name = extract_repo_name(&project_info.project_path);
    let parquet_directory = project_info.parquet_directory.to_string_lossy().to_string();
    let database_path = project_info.database_path.to_string_lossy().to_string();

    progress(&format!(
        "  📁 Parquet directory: {parquet_directory}"
    ));
    progress(&format!(
        "  🗄️ Database path: {database_path}"
    ));

    let indexer = RepositoryIndexer::new(repo_name, project_info.project_path.clone());
    let file_source = GitaliskFileSource::new(project_info.repository.clone());

    progress("  🚀 Starting full processing (index → analyze → write → database)...");

    let result = indexer.process_files_full_with_database(
        file_source,
        config,
        &parquet_directory,
        Some(&database_path),
    ).map_err(|e| anyhow::anyhow!("Indexing failed: {}", e))?;

    workspace_manager
        .mark_project_indexed(workspace_folder_path, &project_info.project_path)
        .map_err(|e| anyhow::anyhow!("Failed to mark project as indexed: {}", e))?;

    Ok(result)
}

fn handle_project_error<F>(
    workspace_manager: &WorkspaceManager,
    workspace_folder_path: &str,
    project_path: &str,
    error: anyhow::Error,
    progress: &mut F,
) -> Result<()>
where
    F: FnMut(&str),
{
    let error_msg = format!("Failed to index repository: {error}");
    let repo_name = extract_repo_name(project_path);

    workspace_manager
        .mark_project_error(workspace_folder_path, project_path, error_msg.clone())
        .map_err(|e| anyhow::anyhow!("Failed to mark project error: {}", e))?;

    progress(&format!("  ❌ Failed to index repository '{repo_name}': {error_msg}"));
    Ok(())
}

fn report_project_success<F>(
    result: &crate::indexer::RepositoryIndexingResult,
    progress: &mut F,
    repositories_processed: usize,
    total_repositories: usize,
) where
    F: FnMut(&str),
{
    progress(&format!(
        "  ✅ Completed repository {}/{}: {} processed, {} skipped, {} errors in {:?}",
        repositories_processed,
        total_repositories,
        result.total_files_processed,
        result.total_files_skipped,
        result.total_files_errored,
        result.total_processing_time
    ));

    if let Some(ref graph_data) = result.graph_data {
        progress(&format!(
            "  📊 Graph data: {} files, {} definitions, {} relationships",
            graph_data.file_nodes.len(),
            graph_data.definition_nodes.len(),
            graph_data.file_definition_relationships.len()
        ));
    }

    if let Some(ref writer_result) = result.writer_result {
        progress(&format!(
            "  📁 Parquet files: {} files written",
            writer_result.files_written.len()
        ));
    }

    if let Some(ref db_path) = result.database_path {
        if result.database_loaded {
            progress(&format!(
                "  🗄️ Database: Successfully loaded graph data into {db_path}"
            ));
        } else {
            progress(&format!(
                "  ⚠️ Database: Failed to load graph data into {db_path}"
            ));
        }
    }

    if !result.errors.is_empty() {
        progress(&format!(
            "  ⚠️ Errors encountered ({} total):",
            result.errors.len()
        ));
        for (file_path, error_msg) in result.errors.iter().take(5) {
            progress(&format!("    • {file_path}: {error_msg}"));
        }
        if result.errors.len() > 5 {
            progress(&format!(
                "    • ... and {} more errors",
                result.errors.len() - 5
            ));
        }
    }

    let overall_progress = repositories_processed as f64 / total_repositories as f64 * 100.0;
    progress(&format!(
        "  📊 Overall progress: {:.1}% ({}/{} repositories completed)",
        overall_progress,
        repositories_processed,
        total_repositories
    ));
}

fn report_final_stats<F>(
    stats: &IndexingStats,
    workspace_manager: &WorkspaceManager,
    workspace_folder_path: &str,
    progress: &mut F,
) -> Result<()>
where
    F: FnMut(&str),
{
    progress(&format!("\n🎉 Indexing completed in {:?}", stats.total_processing_time));
    progress("📊 Summary:");
    progress(&format!(
        "  • Repositories processed: {}",
        stats.repositories_processed
    ));
    progress(&format!("  • Files processed: {}", stats.total_files_processed));
    progress(&format!("  • Files skipped: {}", stats.total_files_skipped));
    progress(&format!("  • Files with errors: {}", stats.total_files_errored));

    if stats.total_files_processed > 0 {
        progress(&format!(
            "  • Processing rate: {:.1} files/second",
            stats.files_per_second()
        ));
    }

    if !stats.total_errors.is_empty() && stats.total_errors.len() <= 10 {
        progress("  • Recent errors:");
        for (file_path, error_msg) in stats.total_errors.iter().take(10) {
            progress(&format!("    • {file_path}: {error_msg}"));
        }
        if stats.total_errors.len() > 10 {
            progress(&format!(
                "    • ... and {} more errors",
                stats.total_errors.len() - 10
            ));
        }
    }

    progress("\n📈 Workspace status:");
    let workspace_info = workspace_manager
        .get_workspace_folder_info(workspace_folder_path)
        .ok_or_else(|| anyhow::anyhow!("Failed to get workspace info"))?;

    progress(&format!(
        "  • Workspace: {}",
        workspace_info.workspace_folder_path
    ));
    progress(&format!(
        "  • Total projects: {}",
        workspace_info.project_count
    ));
    progress(&format!("  • Status: {:?}", workspace_info.status));

    if let Ok(data_info) = workspace_manager.get_data_directory_info() {
        progress(&format!(
            "\n📁 Data directory: {}",
            data_info.root_path.display()
        ));
        progress(&format!(
            "  • Total size: {}",
            data_info.format_total_size()
        ));
        progress(&format!(
            "  • Workspace folders: {}",
            data_info.workspace_folder_count
        ));
    }

    Ok(())
}

fn extract_repo_name(project_path: &str) -> String {
    project_path
        .split('/')
        .last()
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn test_indexing_stats() {
        let mut stats = IndexingStats::new();
        assert_eq!(stats.total_files_processed, 0);
        assert_eq!(stats.repositories_processed, 0);

        let mock_result = crate::indexer::RepositoryIndexingResult {
            repository_name: "test".to_string(),
            repository_path: "/test".to_string(),
            file_results: vec![],
            total_files_processed: 10,
            total_files_skipped: 2,
            total_files_errored: 1,
            total_processing_time: Duration::from_secs(5),
            errors: vec![("file.rb".to_string(), "test error".to_string())],
            graph_data: None,
            writer_result: None,
            database_path: None,
            database_loaded: false,
        };

        stats.add_project_result(&mock_result);
        assert_eq!(stats.total_files_processed, 10);
        assert_eq!(stats.total_files_skipped, 2);
        assert_eq!(stats.total_files_errored, 1);
        assert_eq!(stats.repositories_processed, 1);
        assert_eq!(stats.total_errors.len(), 1);
    }

    #[test]
    fn test_extract_repo_name() {
        assert_eq!(extract_repo_name("/path/to/repo"), "repo");
        assert_eq!(extract_repo_name("repo"), "repo");
        assert_eq!(extract_repo_name(""), "unknown");
        assert_eq!(extract_repo_name("/"), "unknown");
    }

    #[test]
    fn test_report_indexing_config() {
        let messages = Arc::new(Mutex::new(Vec::new()));
        let messages_clone = Arc::clone(&messages);
        
        let mut progress = |msg: &str| {
            messages_clone.lock().unwrap().push(msg.to_string());
        };

        let config = IndexingConfig {
            worker_threads: 4,
            max_file_size: 5_000_000,
            respect_gitignore: true,
        };

        report_indexing_config(&config, &mut progress);
        
        let messages = messages.lock().unwrap();
        assert!(messages.iter().any(|msg| msg.contains("Worker threads: 4")));
        assert!(messages.iter().any(|msg| msg.contains("Max file size: 5 MB")));
    }
}
