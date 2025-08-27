use std::path::PathBuf;
use axum::{extract::Json, http::StatusCode, response::Json as ResponseJson, routing::post, Router};
use serde::{Deserialize, Serialize};
use indexer::deployed::executor::DeployedIndexingExecutor;
use indexer::execution::config::IndexingConfigBuilder;

#[derive(Deserialize)]
struct IndexProjectRequest {
    #[serde(rename = "repositoryPath")]
    repository_path: String,
    #[serde(rename = "graphDatabasePath")]
    database_path: String,
    #[serde(rename = "parquetDir")]
    parquet_path: String,
    #[serde(rename = "changedFiles")]
    changed_files: Vec<String>,
    #[serde(rename = "deletedFiles")]
    deleted_files: Vec<String>,
    #[serde(rename = "threads")]
    threads: usize,
}

#[derive(Serialize)]
struct IndexProjectResponse {
    message: String,
    result: u8,
}

async fn handle_json(Json(payload): Json<IndexProjectRequest>) -> Result<ResponseJson<IndexProjectResponse>, StatusCode> {
    let threads: usize = payload.threads;
    let config = IndexingConfigBuilder::build(threads); // Number of CPU Cores will be used instead

    let repository_path = PathBuf::from(&payload.repository_path);
    let database_path = PathBuf::from(&payload.database_path);
    let parquet_path = PathBuf::from(&payload.parquet_path);

    let server_indexer =
        DeployedIndexingExecutor::new(
            repository_path, database_path, parquet_path, config
        );

    let result = server_indexer.execute_reindexing(payload.changed_files, payload.deleted_files).await;
    let status = result.map_or(1, |_| 0);

    eprintln!("{}", status);

    Ok(ResponseJson(IndexProjectResponse {
        result: status,
        message: format!("Received repository path: {}", payload.repository_path),
    }))
}

#[tokio::main]
async fn main() {
    let app = Router::new().route("/api/projects/index", post(handle_json));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:2995").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}