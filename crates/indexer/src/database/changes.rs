use crate::database::connection::KuzuConnection;
use crate::parsing::changes::{FileChanges, FileChangesPathType};
use crate::database::types::{DefinitionNodeFromKuzu, FileNodeFromKuzu, DirectoryNodeFromKuzu};
use crate::analysis::{GraphData, DefinitionNode, FileNode, DirectoryNode, DefinitionRelationship, FileDefinitionRelationship, DirectoryRelationship};
use crate::database::utils::{ConsolidatedRelationships, ConsolidatedRelationship, GraphMapper, NodeIdGenerator, RelationshipTypeMapping};
use crate::database::types::KuzuNodeType;

#[derive(Debug, Clone)]
pub struct KuzuNodeChanges<T, K> {
    pub modified_nodes: Vec<T>,
    pub deleted_nodes: Vec<K>,
    pub added_nodes: Vec<T>,
}

pub struct KuzuChanges<'a> {
    pub connection: KuzuConnection<'a>,
    pub file_changes: FileChanges,
    pub graph_data: GraphData,
    pub node_id_generator: NodeIdGenerator,
    pub relationship_mapping: RelationshipTypeMapping,
    pub relationships: ConsolidatedRelationships,
}

impl<'a> KuzuChanges<'a> {
    pub fn new(connection: KuzuConnection<'a>, file_changes: FileChanges, graph_data: GraphData) -> Self {
        let mut node_id_generator = NodeIdGenerator::new();
        let mut relationship_mapping = RelationshipTypeMapping::new();
        let mut graph_mapper = GraphMapper::new(&graph_data, &mut node_id_generator, &mut relationship_mapping);
        let relationships = graph_mapper.map_graph_data();
        
        Self {
            connection,
            file_changes,
            graph_data,
            node_id_generator,
            relationship_mapping,
            relationships,
        }
    }

    fn assign_node_ids(&mut self) {
        // Compute the max id of each node type
        let max_definition_id = self.connection.node_agg(KuzuNodeType::DefinitionNode, "id", "max");
        if let Ok(max_definition_id) = max_definition_id {
            self.node_id_generator.next_definition_id = max_definition_id as u32;
        }

        let max_file_id = self.connection.node_agg(KuzuNodeType::FileNode, "id", "max");
        if let Ok(max_file_id) = max_file_id {
            self.node_id_generator.next_file_id = max_file_id as u32;
        }        
    }

    pub fn derive_definition_changes(&self, repo_path: &str) -> KuzuNodeChanges<DefinitionNode, DefinitionNodeFromKuzu> {
        // Get definition nodes from modified files
        let changed_files = self.file_changes.get_rel_paths(FileChangesPathType::ChangedFiles, repo_path);
        let changed_def_nodes = self.connection.get_definition_nodes_by_paths(&changed_files).unwrap();

        // DIFF DEFINITIONS
        let mut flattened_definitions: Vec<DefinitionNode> = Vec::new();
        for def in &self.graph_data.definition_nodes {
            for file_location in &def.file_locations {
                let flattened_definition = DefinitionNode {
                    fqn: def.fqn.clone(),
                    definition_type: def.definition_type.clone(),
                    name: def.name.clone(),
                    file_locations: vec![file_location.clone()],
                };
                flattened_definitions.push(flattened_definition);
            }
        }

        // Find changed definitions (existing in both but with different byte ranges)
        let changed_definitions = flattened_definitions
            .iter()
            .filter(|def| {
                if let Some(kuzu_def) = changed_def_nodes.iter().find(|kuzu_def| {
                    kuzu_def.fqn == def.fqn
                        && kuzu_def.primary_file_path == def.file_locations[0].file_path
                }) {
                    // Only keep if the byte range is different
                    let file_location = &def.file_locations[0];
                    kuzu_def.primary_start_byte != file_location.start_byte as i64
                        || kuzu_def.primary_end_byte != file_location.end_byte as i64
                } else {
                    false
                }
            })
            .cloned()
            .collect::<Vec<_>>();

        // Find added definitions (exist in new but not in kuzu)
        let added_definitions = flattened_definitions
            .iter()
            .filter(|def| {
                !changed_def_nodes.iter().any(|kuzu_def| {
                    kuzu_def.fqn == def.fqn
                        && kuzu_def.primary_file_path == def.file_locations[0].file_path
                })
            })
            .cloned()
            .collect::<Vec<_>>();

        // Find removed definitions (exist in kuzu but not in new)
        let deleted_definitions = changed_def_nodes
            .iter()
            .filter(|kuzu_def| {
                !flattened_definitions.iter().any(|def| {
                    def.fqn == kuzu_def.fqn
                        && def.file_locations[0].file_path == kuzu_def.primary_file_path
                })
            })
            .cloned()
            .collect::<Vec<_>>();

        // Return the changes
        KuzuNodeChanges {
            modified_nodes: changed_definitions,
            deleted_nodes: deleted_definitions,
            added_nodes: added_definitions,
        }
    }

    fn apply_definition_changes(&mut self, definition_changes: KuzuNodeChanges<DefinitionNode, DefinitionNodeFromKuzu>) {
        // get the max id of the definition nodes
        let max_id = self.connection.node_agg(KuzuNodeType::DefinitionNode, "id", "max");
        if let Ok(max_id) = max_id {
            self.node_id_generator.next_definition_id = max_id as u32;
        }

        // Remove deleted definitions (and their relationships)
        let deleted_def_ids = definition_changes.deleted_nodes.iter().map(|def| def.id).collect::<Vec<_>>();
        let _ = self.connection.delete_by(KuzuNodeType::DefinitionNode, "id", &deleted_def_ids);

        // Upsert definition nodes
    
    }
}