mod builder;
mod data_model;
mod indexer;
mod scheduler;

pub use builder::build_namespace_graph;
pub use data_model::{
    GroupNode, GroupParentRelationship, ProjectNode, ProjectToGroupRelationship,
    GROUP_NODE_COLUMNS, GROUP_NODE_TABLE, NAMESPACE_NODE_TABLES, NAMESPACE_RELATIONSHIP_TABLES,
    PARENT_GROUP_RELATIONSHIP_TABLE, PROJECT_NODE_COLUMNS, PROJECT_NODE_TABLE,
    PROJECT_TO_GROUP_RELATIONSHIP_TABLE, USER_NODE_COLUMNS, USER_NODE_TABLE,
};
pub use indexer::{GroupIndexData, NamespaceIndexer};
pub use scheduler::{spawn_namespace_indexer_scheduler, NamespaceIndexerConfig};
