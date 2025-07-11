use std::os::raw::{c_char, c_ushort};
use std::ffi::CStr;
use std::path::PathBuf;
use indexer::execution::config::IndexingConfigBuilder;
use indexer::server::ServerIndexingExecutor;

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
pub extern "C" fn run_project_initial_indexing(repository_path: *const c_char, database_path: *const c_char, parquet_path: *const c_char) -> c_ushort {
    let repository_path = safe_c_char_to_pathbuf(repository_path).expect("Invalid project path");
    let database_path = safe_c_char_to_pathbuf(database_path).expect("Invalid data path");
    let parquet_path = safe_c_char_to_pathbuf(parquet_path).expect("Invalid project path");

    let config = IndexingConfigBuilder::build(0); // Number of CPU Cores will be used instead

    let server_indexer = ServerIndexingExecutor::new(repository_path, database_path, parquet_path, config);
    let result = server_indexer.execute();
    result.map_or(1, |_| 0)
}
