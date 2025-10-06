#[macro_use]
mod macros;

pub mod authentication;
pub mod endpoints;
pub mod gitlab_client;
pub mod gitlab_lake;
pub mod gitlab_siphon;
pub mod index;
pub mod metrics;
pub mod namespace_graph;
pub mod querying;
pub mod siphon_proto;
pub mod types;

use database::kuzu::database::KuzuDatabase;
use std::sync::Arc;

pub const DATABASE_PATH: &str = "database.kz";

#[derive(Clone)]
pub struct AppState {
    pub data_root: index::DataRoot,
    pub database: Arc<KuzuDatabase>,
}
