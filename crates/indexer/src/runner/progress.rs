use tracing::{Level, error, info, warn};
use std::time::Instant;

pub struct ProgressReporter<F> 
where
    F: FnMut(&str),
{
    reporter: F,
    start_time: Instant,
}

impl<F> ProgressReporter<F>
where
    F: FnMut(&str),
{
    pub fn new(reporter: F) -> Self {
        Self {
            reporter,
            start_time: Instant::now(),
        }
    }

    pub fn report(&mut self, message: &str, level: Level) {
        (self.reporter)(message);
        match level {
            Level::INFO => info!("{message}"),
            Level::WARN => warn!("{message}"),
            Level::ERROR => error!("{message}"),
            _ => info!("{message}"),
        }
    }

    pub fn report_startup(&mut self, workspace_display: &str, threads: usize) {
        self.report("🚀 Starting knowledge graph indexing...", Level::INFO);
        let workspace_msg = format!("📂 Workspace: {}", workspace_display);
        self.report(&workspace_msg, Level::INFO);
        
        let actual_threads = if threads == 0 { num_cpus::get() } else { threads };
        let threads_msg = format!("🧵 Threads: {}", actual_threads);
        self.report(&threads_msg, Level::INFO);
    }

    pub fn report_project_start(&mut self, project_path: &str) {
        let msg = format!("🚀 Starting project indexing for: {}", project_path);
        self.report(&msg, Level::INFO);
    }

    pub fn report_discovery(&mut self, project_count: usize) {
        self.report("🔍 Initializing workspace manager...", Level::INFO);
        self.report("📚 Discovering and registering workspace...", Level::INFO);
        
        let msg = format!("📚 Found {} repositories in workspace", project_count);
        self.report(&msg, Level::INFO);
        
        if project_count == 0 {
            self.report("ℹ️ No repositories found in workspace", Level::INFO);
        }
    }

    pub fn report_config(&mut self, threads: usize, max_file_size: usize) {
        self.report("⚙️ Indexing configuration:", Level::INFO);
        
        let actual_threads = if threads == 0 { num_cpus::get() } else { threads };
        let threads_msg = format!("  • Worker threads: {}", actual_threads);
        self.report(&threads_msg, Level::INFO);
        
        let size_msg = format!("  • Max file size: {} MB", max_file_size / 1_000_000);
        self.report(&size_msg, Level::INFO);
        
        self.report("  • Respect .gitignore: true", Level::INFO);
    }

    pub fn report_project_progress(&mut self, index: usize, total: usize, project_path: &str) {
        let repo_progress = (index + 1) as f64 / total as f64 * 100.0;
        let msg = format!(
            "\n📖 Processing repository {}/{} ({:.1}%): {}",
            index + 1, total, repo_progress, project_path
        );
        self.report(&msg, Level::INFO);
    }

    pub fn report_paths(&mut self, parquet_directory: &str, database_path: &str) {
        let parquet_msg = format!("  📁 Parquet directory (workspace-managed): {}", parquet_directory);
        self.report(&parquet_msg, Level::INFO);
        
        let db_msg = format!("  🗄️ Database path (workspace-managed): {}", database_path);
        self.report(&db_msg, Level::INFO);
    }

    pub fn report_processing_start(&mut self) {
        self.report("  🚀 Starting full processing (index → analyze → write → database)...", Level::INFO);
    }

    pub fn report_project_completion(&mut self, 
        repo_index: usize, 
        total_repos: usize,
        files_processed: usize, 
        files_skipped: usize, 
        files_errored: usize,
        processing_time: std::time::Duration
    ) {
        let msg = format!(
            "  ✅ Completed repository {}/{}: {} processed, {} skipped, {} errors in {:?}",
            repo_index, total_repos, files_processed, files_skipped, files_errored, processing_time
        );
        self.report(&msg, Level::INFO);
    }

    pub fn report_single_project_completion(&mut self,
        files_processed: usize,
        files_skipped: usize, 
        files_errored: usize
    ) {
        let total_time = self.start_time.elapsed();
        let msg = format!(
            "✅ Completed project: {} processed, {} skipped, {} errors in {:?}",
            files_processed, files_skipped, files_errored, total_time
        );
        self.report(&msg, Level::INFO);
    }

    pub fn report_graph_data(&mut self, files: usize, definitions: usize, relationships: usize) {
        let msg = format!(
            "  📊 Graph data: {} files, {} definitions, {} relationships",
            files, definitions, relationships
        );
        self.report(&msg, Level::INFO);
    }

    pub fn report_single_project_graph_data(&mut self, files: usize, definitions: usize, relationships: usize) {
        let msg = format!(
            "📊 Graph data: {} files, {} definitions, {} relationships",
            files, definitions, relationships
        );
        self.report(&msg, Level::INFO);
    }

    pub fn report_parquet_files(&mut self, files_written: usize, directory: &str) {
        let msg = format!(
            "  📁 Parquet files: {} files written to {}",
            files_written, directory
        );
        self.report(&msg, Level::INFO);
    }

    pub fn report_database_result(&mut self, database_loaded: bool, db_path: &str) {
        if database_loaded {
            let msg = format!("  🗄️ Database: Successfully loaded graph data into {}", db_path);
            self.report(&msg, Level::INFO);
        } else {
            let msg = format!("  ⚠️ Database: Failed to load graph data into {}", db_path);
            self.report(&msg, Level::WARN);
        }
    }

    pub fn report_single_project_database_result(&mut self, database_loaded: bool, db_path: &str) {
        if database_loaded {
            let msg = format!("🗄️ Database: Successfully loaded graph data into {}", db_path);
            self.report(&msg, Level::INFO);
        } else {
            let msg = format!("⚠️ Database: Failed to load graph data into {}", db_path);
            self.report(&msg, Level::WARN);
        }
    }

    pub fn report_errors(&mut self, errors: &[(String, String)]) {
        if errors.is_empty() {
            return;
        }

        let msg = format!("  ⚠️ Errors encountered ({} total):", errors.len());
        self.report(&msg, Level::WARN);
        
        for (file_path, error_msg) in errors.iter().take(5) {
            let error_detail = format!("    • {}: {}", file_path, error_msg);
            self.report(&error_detail, Level::WARN);
        }
        
        if errors.len() > 5 {
            let remaining_msg = format!("    • ... and {} more errors", errors.len() - 5);
            self.report(&remaining_msg, Level::WARN);
        }
    }

    pub fn report_overall_progress(&mut self, completed: usize, total: usize) {
        let overall_progress = completed as f64 / total as f64 * 100.0;
        let msg = format!(
            "  📊 Overall progress: {:.1}% ({}/{} repositories completed)",
            overall_progress, completed, total
        );
        self.report(&msg, Level::INFO);
    }

    pub fn report_final_summary(&mut self, 
        repositories_processed: usize,
        total_files_processed: usize,
        total_files_skipped: usize,
        total_files_errored: usize,
        total_errors: &[(String, String)]
    ) {
        let total_time = self.start_time.elapsed();
        
        let completion_msg = format!("\n🎉 Indexing completed in {:?}", total_time);
        self.report(&completion_msg, Level::INFO);
        
        self.report("📊 Summary:", Level::INFO);
        
        let repos_msg = format!("  • Repositories processed: {}", repositories_processed);
        self.report(&repos_msg, Level::INFO);
        
        let files_msg = format!("  • Files processed: {}", total_files_processed);
        self.report(&files_msg, Level::INFO);
        
        let skipped_msg = format!("  • Files skipped: {}", total_files_skipped);
        self.report(&skipped_msg, Level::INFO);
        
        let errored_msg = format!("  • Files with errors: {}", total_files_errored);
        self.report(&errored_msg, Level::INFO);

        if total_files_processed > 0 {
            let files_per_sec = total_files_processed as f64 / total_time.as_secs_f64();
            let rate_msg = format!("  • Processing rate: {:.1} files/second", files_per_sec);
            self.report(&rate_msg, Level::INFO);
        }

        if !total_errors.is_empty() && total_errors.len() <= 10 {
            self.report("  • Recent errors:", Level::WARN);
            for (file_path, error_msg) in total_errors.iter().take(10) {
                let error_detail = format!("    • {}: {}", file_path, error_msg);
                self.report(&error_detail, Level::WARN);
            }
            if total_errors.len() > 10 {
                let remaining_msg = format!("    • ... and {} more errors", total_errors.len() - 10);
                self.report(&remaining_msg, Level::WARN);
            }
        }
    }

    pub fn report_workspace_status(&mut self, workspace_path: &str, project_count: usize, status: &str) {
        self.report("\n📈 Workspace status:", Level::INFO);
        
        let workspace_msg = format!("  • Workspace: {}", workspace_path);
        self.report(&workspace_msg, Level::INFO);
        
        let projects_msg = format!("  • Total projects: {}", project_count);
        self.report(&projects_msg, Level::INFO);
        
        let status_msg = format!("  • Status: {}", status);
        self.report(&status_msg, Level::INFO);
    }

    pub fn report_data_directory(&mut self, root_path: &str, total_size: &str, workspace_folder_count: usize) {
        let dir_msg = format!("\n📁 Data directory: {}", root_path);
        self.report(&dir_msg, Level::INFO);
        
        let size_msg = format!("  • Total size: {}", total_size);
        self.report(&size_msg, Level::INFO);
        
        let folders_msg = format!("  • Workspace folders: {}", workspace_folder_count);
        self.report(&folders_msg, Level::INFO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    fn create_test_reporter() -> (ProgressReporter<impl FnMut(&str)>, Rc<RefCell<Vec<String>>>) {
        let messages = Rc::new(RefCell::new(Vec::new()));
        let messages_clone = Rc::clone(&messages);
        
        let reporter = ProgressReporter::new(move |msg: &str| {
            messages_clone.borrow_mut().push(msg.to_string());
        });
        
        (reporter, messages)
    }

    #[test]
    fn test_report_startup() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_startup("/test/workspace", 4);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0], "🚀 Starting knowledge graph indexing...");
        assert_eq!(msgs[1], "📂 Workspace: /test/workspace");
        assert_eq!(msgs[2], "🧵 Threads: 4");
    }

    #[test]
    fn test_report_startup_zero_threads() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_startup("/test/workspace", 0);
        
        let msgs = messages.borrow();
        let expected_threads = num_cpus::get();
        assert!(msgs[2].contains(&format!("🧵 Threads: {}", expected_threads)));
    }

    #[test]
    fn test_report_project_start() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_project_start("test-project");
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0], "🚀 Starting project indexing for: test-project");
    }

    #[test]
    fn test_report_discovery_with_projects() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_discovery(3);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0], "🔍 Initializing workspace manager...");
        assert_eq!(msgs[1], "📚 Discovering and registering workspace...");
        assert_eq!(msgs[2], "📚 Found 3 repositories in workspace");
    }

    #[test]
    fn test_report_discovery_no_projects() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_discovery(0);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 4);
        assert_eq!(msgs[3], "ℹ️ No repositories found in workspace");
    }

    #[test]
    fn test_report_config() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_config(8, 5_000_000);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 4);
        assert_eq!(msgs[0], "⚙️ Indexing configuration:");
        assert_eq!(msgs[1], "  • Worker threads: 8");
        assert_eq!(msgs[2], "  • Max file size: 5 MB");
        assert_eq!(msgs[3], "  • Respect .gitignore: true");
    }

    #[test]
    fn test_report_project_progress() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_project_progress(0, 5, "project1");
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].contains("📖 Processing repository 1/5 (20.0%): project1"));
    }

    #[test]
    fn test_report_paths() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_paths("/path/to/parquet", "/path/to/db");
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0], "  📁 Parquet directory (workspace-managed): /path/to/parquet");
        assert_eq!(msgs[1], "  🗄️ Database path (workspace-managed): /path/to/db");
    }

    #[test]
    fn test_report_project_completion() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_project_completion(1, 3, 100, 5, 2, Duration::from_secs(30));
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].contains("✅ Completed repository 1/3: 100 processed, 5 skipped, 2 errors"));
        assert!(msgs[0].contains("30s"));
    }

    #[test]
    fn test_report_graph_data() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_graph_data(50, 200, 150);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0], "  📊 Graph data: 50 files, 200 definitions, 150 relationships");
    }

    #[test]
    fn test_report_single_project_graph_data() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_single_project_graph_data(25, 100, 75);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0], "📊 Graph data: 25 files, 100 definitions, 75 relationships");
    }

    #[test]
    fn test_report_database_result_success() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_database_result(true, "/path/to/db");
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0], "  🗄️ Database: Successfully loaded graph data into /path/to/db");
    }

    #[test]
    fn test_report_database_result_failure() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_database_result(false, "/path/to/db");
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0], "  ⚠️ Database: Failed to load graph data into /path/to/db");
    }

    #[test]
    fn test_report_errors_empty() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_errors(&[]);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 0);
    }

    #[test]
    fn test_report_errors_few() {
        let (mut reporter, messages) = create_test_reporter();
        
        let errors = vec![
            ("file1.rs".to_string(), "error1".to_string()),
            ("file2.rs".to_string(), "error2".to_string()),
        ];
        
        reporter.report_errors(&errors);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0], "  ⚠️ Errors encountered (2 total):");
        assert_eq!(msgs[1], "    • file1.rs: error1");
        assert_eq!(msgs[2], "    • file2.rs: error2");
    }

    #[test]
    fn test_report_errors_many() {
        let (mut reporter, messages) = create_test_reporter();
        
        let errors: Vec<(String, String)> = (0..10)
            .map(|i| (format!("file{}.rs", i), format!("error{}", i)))
            .collect();
        
        reporter.report_errors(&errors);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 7); // header + 5 errors + "... and more"
        assert_eq!(msgs[0], "  ⚠️ Errors encountered (10 total):");
        assert_eq!(msgs[6], "    • ... and 5 more errors");
    }

    #[test]
    fn test_report_overall_progress() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_overall_progress(3, 5);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0], "  📊 Overall progress: 60.0% (3/5 repositories completed)");
    }

    #[test]
    fn test_report_workspace_status() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_workspace_status("/workspace/path", 5, "Indexed");
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 4);
        assert_eq!(msgs[0], "\n📈 Workspace status:");
        assert_eq!(msgs[1], "  • Workspace: /workspace/path");
        assert_eq!(msgs[2], "  • Total projects: 5");
        assert_eq!(msgs[3], "  • Status: Indexed");
    }

    #[test]
    fn test_report_data_directory() {
        let (mut reporter, messages) = create_test_reporter();
        
        reporter.report_data_directory("/data/path", "100 MB", 3);
        
        let msgs = messages.borrow();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0], "\n📁 Data directory: /data/path");
        assert_eq!(msgs[1], "  • Total size: 100 MB");
        assert_eq!(msgs[2], "  • Workspace folders: 3");
    }

    #[test]
    fn test_report_final_summary() {
        let (mut reporter, messages) = create_test_reporter();
        
        let errors = vec![
            ("file1.rs".to_string(), "error1".to_string()),
        ];
        
        reporter.report_final_summary(2, 100, 10, 5, &errors);
        
        let msgs = messages.borrow();
        assert!(msgs.len() >= 6);
        assert!(msgs[0].contains("🎉 Indexing completed in"));
        assert_eq!(msgs[1], "📊 Summary:");
        assert_eq!(msgs[2], "  • Repositories processed: 2");
        assert_eq!(msgs[3], "  • Files processed: 100");
        assert_eq!(msgs[4], "  • Files skipped: 10");
        assert_eq!(msgs[5], "  • Files with errors: 5");
        
        if msgs.len() > 6 {
            assert!(msgs[6].contains("Processing rate:"));
        }
    }
} 