use crate::contract::EmptyRequest;
use crate::define_endpoint;
use axum::response::Json;
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS, Default)]
#[ts(export, export_to = "bindings/api.ts")]
pub struct ServerInfoResponse {
    pub port: u16,
}

#[derive(Serialize, TS, Default)]
#[ts(export, export_to = "bindings/api.ts")]
pub struct RootResponses {
    #[serde(rename = "200")]
    pub ok: ServerInfoResponse,
}

define_endpoint! {
    RootEndpoint,
    RootEndpointDef,
    Get,
    "/",
    ts_path_type = "\"/\"",
    PathRequest = EmptyRequest,
    BodyRequest = EmptyRequest,
    QueryRequest = EmptyRequest,
    Response = RootResponses
}

/// Handler for the root endpoint
/// Returns basic server information including the port number
pub async fn root_handler(port: u16) -> Json<ServerInfoResponse> {
    Json(ServerInfoResponse { port })
} 