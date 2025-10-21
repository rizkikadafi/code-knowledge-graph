pub mod file_provider;
pub mod local_project_resolver;
pub mod project_resolution_trait;
pub mod project_resolver;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GitalyConnectionInfo {
    pub address: String,
    pub token: Option<String>,
    pub storage: String,
    pub path: String,
}
