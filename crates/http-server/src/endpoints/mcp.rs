use std::sync::Arc;

use axum::{Json, extract::State};
use serde_json::Value;

use mcp::{
    McpService,
    http_handlers::{handle_mcp_batch, handle_mcp_request},
};

pub async fn mcp_handler(
    State(mcp_service): State<Arc<McpService>>,
    Json(payload): Json<Value>,
) -> Json<Value> {
    Json(handle_mcp_request(&mcp_service, payload))
}

pub async fn mcp_batch_handler(
    State(mcp_service): State<Arc<McpService>>,
    Json(requests): Json<Vec<Value>>,
) -> Json<Vec<Value>> {
    Json(handle_mcp_batch(requests, &mcp_service))
}
