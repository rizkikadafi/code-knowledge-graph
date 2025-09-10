pub mod index;
pub mod querying;
pub mod types;

pub use crate::main_state::*;

use std::path::PathBuf;
use std::sync::Arc;
use database::kuzu::database::KuzuDatabase;

pub const DATABASE_PATH: &str = "database.kz";

#[derive(Clone)]
pub struct AppState {
    pub data_root: index::DataRoot,
    pub database: Arc<KuzuDatabase>,
}

mod main_state {
    pub use crate::DATABASE_PATH;
}


