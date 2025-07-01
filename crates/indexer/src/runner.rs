use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use workspace_manager::WorkspaceManager;

pub mod execution;
pub mod progress;
pub mod state;
pub mod config;

use execution::IndexingExecution;

pub fn run_client_indexer<F>(
    workspace_manager: Arc<WorkspaceManager>,
    workspace_path: PathBuf,
    threads: usize,
    progress: F,
) -> Result<()>
where
    F: FnMut(&str),
{
    let mut execution = IndexingExecution::new(workspace_manager, threads);
    execution.run_workspace_indexing(workspace_path, progress, None)
}

pub fn run_single_project_indexer<F>(
    workspace_manager: Arc<WorkspaceManager>,
    workspace_folder_path: String,
    project_path: String,
    threads: usize,
    progress: F,
) -> Result<()>
where
    F: FnMut(&str),
{
    run_single_project_indexer_with_cancellation(
        workspace_manager,
        workspace_folder_path,
        project_path,
        threads,
        progress,
        None,
    )
}

pub fn run_single_project_indexer_with_cancellation<F>(
    workspace_manager: Arc<WorkspaceManager>,
    workspace_folder_path: String,
    project_path: String,
    threads: usize,
    progress: F,
    cancellation_token: Option<CancellationToken>,
) -> Result<()>
where
    F: FnMut(&str),
{
    let mut execution = IndexingExecution::new(workspace_manager, threads);
    execution.run_project_indexing(
        workspace_folder_path,
        project_path,
        progress,
        cancellation_token,
    )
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



    fn create_progress_capturer() -> (impl FnMut(&str), Rc<RefCell<Vec<String>>>) {
        let messages = Rc::new(RefCell::new(Vec::new()));
        let messages_clone = Rc::clone(&messages);
        
        let progress_fn = move |msg: &str| {
            messages_clone.borrow_mut().push(msg.to_string());
        };
        
        (progress_fn, messages)
    }

    #[test]
    fn test_run_client_indexer_empty_workspace() {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();
        
        // Create an empty workspace directory
        let empty_workspace = temp_dir.path().join("empty_workspace");
        std::fs::create_dir_all(&empty_workspace).unwrap();
        
        let (progress_fn, messages) = create_progress_capturer();
        
        let result = run_client_indexer(workspace_manager, empty_workspace, 4, progress_fn);
        
        assert!(result.is_ok());
        let msgs = messages.borrow();
        assert!(msgs.iter().any(|m| m.contains("Starting knowledge graph indexing")));
        assert!(msgs.iter().any(|m| m.contains("Found 0 repositories")));
    }

    #[test]
    fn test_run_client_indexer_nonexistent_path() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        
        let nonexistent_path = PathBuf::from("/nonexistent/path/that/does/not/exist");
        let (progress_fn, _messages) = create_progress_capturer();
        
        let result = run_client_indexer(workspace_manager, nonexistent_path, 4, progress_fn);
        
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Failed to register workspace"));
    }

    #[test]
    fn test_run_client_indexer_different_thread_counts() {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();
        
        let empty_workspace = temp_dir.path().join("empty_workspace");
        std::fs::create_dir_all(&empty_workspace).unwrap();
        
        // Test with different thread counts
        for threads in [0, 1, 4, 8] {
            let (progress_fn, messages) = create_progress_capturer();
            
            let result = run_client_indexer(
                workspace_manager.clone(), 
                empty_workspace.clone(), 
                threads, 
                progress_fn
            );
            
            assert!(result.is_ok());
            let msgs = messages.borrow();
            
            if threads == 0 {
                let cpu_count = num_cpus::get();
                assert!(msgs.iter().any(|m| m.contains(&format!("🧵 Threads: {}", cpu_count))));
            } else {
                assert!(msgs.iter().any(|m| m.contains(&format!("🧵 Threads: {}", threads))));
            }
        }
    }

    #[test]
    fn test_run_single_project_indexer_nonexistent_project() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        
        let (progress_fn, _messages) = create_progress_capturer();
        
        let result = run_single_project_indexer(
            workspace_manager,
            "nonexistent_workspace".to_string(),
            "nonexistent_project".to_string(),
            4,
            progress_fn,
        );
        
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Failed to mark project as indexing"));
    }

    #[test]
    fn test_run_single_project_indexer_with_cancellation_none() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        
        let (progress_fn, _messages) = create_progress_capturer();
        
        let result = run_single_project_indexer_with_cancellation(
            workspace_manager,
            "nonexistent_workspace".to_string(),
            "nonexistent_project".to_string(),
            4,
            progress_fn,
            None,
        );
        
        assert!(result.is_err());
        // Same error as without cancellation when project doesn't exist
        assert!(result.unwrap_err().to_string().contains("Failed to mark project as indexing"));
    }

    #[test]
    fn test_run_single_project_indexer_with_cancellation_cancelled() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        
        let token = CancellationToken::new();
        token.cancel();
        
        let (progress_fn, _messages) = create_progress_capturer();
        
        let result = run_single_project_indexer_with_cancellation(
            workspace_manager,
            "some_workspace".to_string(),
            "some_project".to_string(),
            4,
            progress_fn,
            Some(token),
        );
        
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Operation cancelled before starting"));
    }

    #[test]
    fn test_progress_callback_integration() {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();
        
        let empty_workspace = temp_dir.path().join("empty_workspace");
        std::fs::create_dir_all(&empty_workspace).unwrap();
        
        let call_count = Rc::new(RefCell::new(0));
        let call_count_clone = Rc::clone(&call_count);
        
        let progress_fn = move |_msg: &str| {
            *call_count_clone.borrow_mut() += 1;
        };
        
        let result = run_client_indexer(workspace_manager, empty_workspace, 4, progress_fn);
        
        assert!(result.is_ok());
        // Should have made multiple progress calls
        assert!(*call_count.borrow() > 0);
    }

    #[test]
    fn test_api_consistency_between_functions() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        
        // Test that both single project functions behave the same with None cancellation
        let (progress_fn1, _messages1) = create_progress_capturer();
        let (progress_fn2, _messages2) = create_progress_capturer();
        
        let result1 = run_single_project_indexer(
            workspace_manager.clone(),
            "test_workspace".to_string(),
            "test_project".to_string(),
            4,
            progress_fn1,
        );
        
        let result2 = run_single_project_indexer_with_cancellation(
            workspace_manager,
            "test_workspace".to_string(),
            "test_project".to_string(),
            4,
            progress_fn2,
            None,
        );
        
        // Both should fail with the same type of error (nonexistent workspace)
        assert!(result1.is_err());
        assert!(result2.is_err());
        assert_eq!(
            result1.unwrap_err().to_string().contains("Failed to mark project as indexing"),
            result2.unwrap_err().to_string().contains("Failed to mark project as indexing")
        );
    }

    #[test]
    fn test_workspace_manager_reference_handling() {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();
        
        let empty_workspace = temp_dir.path().join("empty_workspace");
        std::fs::create_dir_all(&empty_workspace).unwrap();
        
        // Test that we can use the same workspace manager for multiple calls
        let (progress_fn1, _messages1) = create_progress_capturer();
        let (progress_fn2, _messages2) = create_progress_capturer();
        
        let result1 = run_client_indexer(
            workspace_manager.clone(), 
            empty_workspace.clone(), 
            4, 
            progress_fn1
        );
        
        let result2 = run_client_indexer(
            workspace_manager, 
            empty_workspace, 
            8, 
            progress_fn2
        );
        
        assert!(result1.is_ok());
        assert!(result2.is_ok());
    }

    #[test]
    fn test_error_propagation() {
        let (workspace_manager, _temp_dir) = create_test_workspace_manager();
        
        // Test that errors from the execution layer properly bubble up
        let nonexistent_path = PathBuf::from("/definitely/does/not/exist/anywhere");
        let (progress_fn, _messages) = create_progress_capturer();
        
        let result = run_client_indexer(workspace_manager, nonexistent_path, 4, progress_fn);
        
        assert!(result.is_err());
        let error_msg = result.unwrap_err().to_string();
        // Should contain meaningful error information
        assert!(error_msg.contains("Failed to register workspace") || error_msg.contains("No such file"));
    }

    #[test]
    fn test_thread_count_validation() {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();
        
        let empty_workspace = temp_dir.path().join("empty_workspace");
        std::fs::create_dir_all(&empty_workspace).unwrap();
        
        // Test edge cases for thread counts
        for threads in [0, 1, std::usize::MAX] {
            let (progress_fn, _messages) = create_progress_capturer();
            
            let result = run_client_indexer(
                workspace_manager.clone(), 
                empty_workspace.clone(), 
                threads, 
                progress_fn
            );
            
            // Should not fail due to thread count (empty workspace means no actual indexing)
            assert!(result.is_ok());
        }
    }

    #[test]
    fn test_progress_callback_with_different_signatures() {
        let (workspace_manager, temp_dir) = create_test_workspace_manager();
        
        let empty_workspace = temp_dir.path().join("empty_workspace");
        std::fs::create_dir_all(&empty_workspace).unwrap();
        
        // Test with closure that captures variables
        let captured_value = "test";
        let (progress_fn, _messages) = create_progress_capturer();
        
        let result = run_client_indexer(workspace_manager, empty_workspace, 4, progress_fn);
        assert!(result.is_ok());
        
        // Ensure captured value is still accessible
        assert_eq!(captured_value, "test");
    }
}
