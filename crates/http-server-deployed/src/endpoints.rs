pub mod graph;
pub mod health;
pub mod indexer;
pub mod metrics;
pub mod namespace_dashboards;
pub mod namespace_graph;
pub mod namespace_graph_neighbors;
pub mod namespace_graph_search;
pub mod shared;
pub mod workspace_list;

/// List of endpoints that are explicitly allowed without authentication.
/// All other endpoints require JWT authentication by default (secure by default).
pub const PUBLIC_ENDPOINTS: &[&str] = &["/health", "/metrics"];

/// Check if a path is a public endpoint (computed at compile time via constant lookup).
pub fn is_public_endpoint(path: &str) -> bool {
    PUBLIC_ENDPOINTS.contains(&path)
}
