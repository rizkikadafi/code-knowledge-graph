use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct ServerInfoResponse {
    pub port: u16,
}

#[derive(Serialize)]
pub struct StatusResponse {
    pub status: String,
}

#[derive(Serialize)]
pub struct IndexingProgressResponse {
    pub message: String,
}

#[derive(Deserialize)]
pub struct IndexRequest {
    pub workspace_folder: String,
}
