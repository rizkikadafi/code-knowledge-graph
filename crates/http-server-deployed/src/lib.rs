pub mod api;
pub mod authentication;
pub mod config;
pub mod contract;
pub mod endpoints;
pub mod gitlab_client;
pub mod gitlab_lake;
pub mod gitlab_siphon;
pub mod metrics;
pub mod namespace_graph;
pub mod nats_kv;
pub mod project_code_index;
pub mod querying;
pub mod server_project_resolver;
pub mod siphon_proto;

// Re-export from server-common
pub mod file_provider {
    pub use server_common::file_provider::*;
}

pub mod local_project_resolver {
    pub use server_common::local_project_resolver::*;
}

pub mod project_resolution_trait {
    pub use server_common::project_resolution_trait::*;
}

pub mod project_resolver {
    pub use server_common::project_resolver::*;
}

pub use server_common::GitalyConnectionInfo;

use crate::endpoints::workspace_list::WorkspaceListCache;
use crate::namespace_graph::reload::ReloadService;
use crate::nats_kv::CodeIndexKv;
use database::kuzu::database::KuzuDatabase;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

pub const DATABASE_PATH: &str = "database.kz";

#[derive(Clone)]
pub struct AppState {
    pub data_root: project_code_index::DataRoot,
    pub database: Arc<KuzuDatabase>,
    pub reload_service: Option<Arc<ReloadService>>,
    pub namespace_graph_path: Arc<RwLock<PathBuf>>,
    pub code_index_kv: Option<Arc<CodeIndexKv>>,
    pub workspace_cache: Option<WorkspaceListCache>,
}
