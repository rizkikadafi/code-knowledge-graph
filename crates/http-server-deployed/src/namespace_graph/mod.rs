mod builder;
mod data_model;
mod indexer;
mod path_builder;
mod scheduler;
mod transformations;

// New querying modules
pub mod querying;
pub mod tools;
pub mod mcp_adapter;
pub mod mcp_service;
pub mod reload;

pub use builder::build_namespace_graph;
pub use data_model::{
    GroupParentRelationship, ProjectToGroupRelationship,
    GROUP_NODE_COLUMNS, GROUP_NODE_TABLE, GROUP_MEMBER_RELATIONSHIP_TABLE,
    NAMESPACE_NODE_TABLES, NAMESPACE_RELATIONSHIP_TABLES,
    PARENT_GROUP_RELATIONSHIP_TABLE, PROJECT_MEMBER_RELATIONSHIP_TABLE,
    PROJECT_NODE_COLUMNS, PROJECT_NODE_TABLE,
    PROJECT_TO_GROUP_RELATIONSHIP_TABLE, USER_NODE_COLUMNS, USER_NODE_TABLE,
};
pub use indexer::{GroupIndexData, NamespaceIndexer};
pub use mcp_adapter::NamespaceGraphMcpAdapter;
pub use mcp_service::NamespaceGraphMcpService;
pub use querying::QueryingService;
pub use reload::{get_latest_database_path, ReloadEvent, ReloadService};
pub use scheduler::{spawn_namespace_indexer_scheduler, NamespaceIndexerConfig};
pub use tools::{GraphToolCall, ToolRegistry, ToolTranslator};
