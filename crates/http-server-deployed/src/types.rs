use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
pub struct GitalyConnectionInfo {
    pub address: String,
    pub token: Option<String>,
    pub storage: String,
    pub path: String,
}


