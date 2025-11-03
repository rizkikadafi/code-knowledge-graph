pub mod brahmand_query_engine;
mod builder;
mod data_model;
mod indexer;
pub mod path_builder;
mod scheduler;
mod transformations;

// New querying modules
pub mod mcp_adapter;
pub mod mcp_service;
pub mod querying;
pub mod reload;
pub mod tools;

pub use builder::build_namespace_graph;
pub use data_model::{
    GroupParentRelationship, ProjectToGroupRelationship, DESCRIPTION_RELATIONSHIP_TABLE,
    GROUP_MEMBER_RELATIONSHIP_TABLE, GROUP_NODE_COLUMNS, GROUP_NODE_TABLE,
    ISSUE_ASSIGNEE_RELATIONSHIP_TABLE, ISSUE_AUTHOR_RELATIONSHIP_TABLE,
    ISSUE_DESCRIPTION_NODE_COLUMNS, ISSUE_DESCRIPTION_NODE_TABLE, ISSUE_LINK_RELATIONSHIP_TABLE,
    ISSUE_NODE_COLUMNS, ISSUE_NODE_TABLE, ISSUE_NOTES_NODE_COLUMNS, ISSUE_NOTES_NODE_TABLE,
    ISSUE_PROJECT_RELATIONSHIP_TABLE, MERGE_REQUEST_NODE_COLUMNS, MERGE_REQUEST_NODE_TABLE,
    MR_ASSIGNEE_RELATIONSHIP_TABLE, MR_AUTHOR_RELATIONSHIP_TABLE,
    MR_CLOSES_ISSUE_RELATIONSHIP_TABLE, MR_DESCRIPTION_NODE_COLUMNS, MR_DESCRIPTION_NODE_TABLE,
    MR_NOTES_NODE_COLUMNS, MR_NOTES_NODE_TABLE, MR_PROJECT_RELATIONSHIP_TABLE,
    NAMESPACE_NODE_TABLES, NAMESPACE_RELATIONSHIP_TABLES, NOTE_AUTHOR_RELATIONSHIP_TABLE,
    NOTE_ON_RELATIONSHIP_TABLE, PARENT_GROUP_RELATIONSHIP_TABLE, PROJECT_MEMBER_RELATIONSHIP_TABLE,
    PROJECT_NODE_COLUMNS, PROJECT_NODE_TABLE, PROJECT_TO_GROUP_RELATIONSHIP_TABLE,
    USER_NODE_COLUMNS, USER_NODE_TABLE,
};
pub use indexer::{GroupIndexData, NamespaceIndexer};
pub use mcp_adapter::NamespaceGraphMcpAdapter;
pub use mcp_service::NamespaceGraphMcpService;
pub use querying::QueryingService;
pub use reload::{get_latest_database_path, ReloadService};
pub use scheduler::{spawn_namespace_indexer_scheduler, NamespaceIndexerConfig};
pub use tools::{GraphToolCall, ToolRegistry, ToolTranslator};

// Re-export ProjectToolsService from mcp for convenience
pub use mcp::ProjectToolsService;
