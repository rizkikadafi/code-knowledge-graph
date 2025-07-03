use std::os::raw::{c_char, c_int};
use std::sync::Arc;
use std::ffi::CStr;
use std::path::PathBuf;
use libc::{c_uchar, c_ushort};
use indexer::execution::config::IndexingConfigBuilder;
use indexer::execution::executor::IndexingExecutor;
use workspace_manager::WorkspaceManager;
use database::kuzu::database::KuzuDatabase;
use event_bus::EventBus;

fn safe_c_char_to_pathbuf(c_string: *const c_char) -> Option<PathBuf> {
    if c_string.is_null() {
        return None;
    }

    unsafe {
        let c_str = CStr::from_ptr(c_string);
        c_str.to_str().ok().map(PathBuf::from)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn run_project_initial_indexing(project_source_path: *const c_char, data_path: *const c_char) -> c_ushort {
    let data_path = safe_c_char_to_pathbuf(data_path).expect("Invalid data path");

    let workspace_path = safe_c_char_to_pathbuf(project_source_path).expect("Invalid project path");
    let workspace_manager_result = Arc::new(WorkspaceManager::new_with_directory(data_path));
    let workspace_manager = match workspace_manager_result.as_ref() {
        Ok(manager) => Arc::new(manager.clone()),
        Err(e) => {
            eprintln!("Error: {}", e);
            return 1;
        }
    };
    let event_bus = Arc::new(EventBus::new());
    let config = IndexingConfigBuilder::build(0); // Number of CPU Cores will be used instead
    let database = Arc::new(KuzuDatabase::new());
    let mut executor = IndexingExecutor::new(database, workspace_manager, event_bus, config);
    let result = executor.execute_workspace_indexing(workspace_path, None);
    let r = match result {
        Ok(()) => 0,
        Err(_) => 1,
    };
    r
}
