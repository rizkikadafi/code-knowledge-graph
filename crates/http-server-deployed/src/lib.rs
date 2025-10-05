pub mod index;
pub mod querying;
pub mod types;
pub mod siphon_listener;
pub mod siphon_proto;
pub mod gitlab_client;
pub mod gitlab_lake;
pub mod endpoints;
pub mod authentication;
pub mod metrics;

use std::sync::Arc;
use database::kuzu::database::KuzuDatabase;

pub const DATABASE_PATH: &str = "database.kz";

#[derive(Clone)]
pub struct AppState {
    pub data_root: index::DataRoot,
    pub database: Arc<KuzuDatabase>,
}
