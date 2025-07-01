use crate::analysis::{
    DefinitionNode, DefinitionRelationship, DirectoryNode, DirectoryRelationship,
    FileDefinitionRelationship, FileNode, GraphData,
};
use crate::database::connection::KuzuConnection;
use crate::database::types::KuzuNodeType;
use crate::database::types::{DefinitionNodeFromKuzu, DirectoryNodeFromKuzu, FileNodeFromKuzu};
use crate::database::utils::{
    ConsolidatedRelationship, ConsolidatedRelationships, GraphMapper, NodeIdGenerator,
    RelationshipTypeMapping,
};
use crate::parsing::changes::{FileChanges, FileChangesPathType};

// HELPERS
fn flatten_definitions(graph_data: &GraphData) -> Vec<DefinitionNode> {
    let mut flattened_definitions: Vec<DefinitionNode> = Vec::new();
    for def in &graph_data.definition_nodes {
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
    flattened_definitions
}

#[derive(Debug, Clone)]
pub struct KuzuNodeChanges<T> {
    pub modified_nodes: Vec<T>,
    pub added_nodes: Vec<T>,
}

pub struct KuzuChanges<'a> {
    pub connection: KuzuConnection<'a>,
    pub file_changes: FileChanges,
    pub graph_data: GraphData,
    pub repo_path: String,
}

impl<'a> KuzuChanges<'a> {
    pub fn new(
        connection: KuzuConnection<'a>,
        file_changes: FileChanges,
        graph_data: GraphData,
        repo_path: &str,
    ) -> Self {
        Self {
            connection,
            file_changes,
            graph_data,
            repo_path: repo_path.to_string(),
        }
    }

    pub fn sync_changes(&mut self) {
        self.apply_destructive_changes();
        let (max_definition_id, max_file_id, max_dir_id) = self.new_node_id_heads();

        let mut node_id_generator = NodeIdGenerator::new();
        node_id_generator.next_definition_id = max_definition_id as u32;
        node_id_generator.next_file_id = max_file_id as u32;
        node_id_generator.next_directory_id = max_dir_id as u32;

        let mut relationship_mapping = RelationshipTypeMapping::new();
        let mut graph_mapper = GraphMapper::new(
            &self.graph_data,
            &mut node_id_generator,
            &mut relationship_mapping,
        );
        let relationships = graph_mapper.map_graph_data();
    }

    fn apply_destructive_changes(&mut self) {
        // Find removed definitions (exist in kuzu but not in new)
        let changed_files = self
            .file_changes
            .get_rel_paths(FileChangesPathType::ChangedFiles, &self.repo_path);
        let changed_def_nodes = self
            .connection
            .get_definition_nodes_by_paths(&changed_files)
            .unwrap();
        let flattened_definitions = flatten_definitions(&self.graph_data);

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

        // Remove deleted definitions (and their relationships)
        let deleted_def_ids = deleted_definitions
            .iter()
            .map(|def| def.id)
            .collect::<Vec<_>>();
        let _ = self
            .connection
            .delete_by(KuzuNodeType::DefinitionNode, "id", &deleted_def_ids);

        // Find removed files (exist in kuzu but not in new)
        let deleted_files = self
            .file_changes
            .get_rel_paths(FileChangesPathType::DeletedFiles, &self.repo_path);
        let deleted_files_nodes = self
            .connection
            .get_file_nodes_by_paths(&deleted_files)
            .unwrap();

        // Remove deleted files (and their relationships)
        let deleted_file_ids = deleted_files_nodes
            .iter()
            .map(|file| file.id)
            .collect::<Vec<_>>();
        let _ = self
            .connection
            .delete_by(KuzuNodeType::FileNode, "id", &deleted_file_ids);

        // Find removed directories (exist in kuzu but not in new)
        let deleted_dirs = self
            .file_changes
            .get_rel_paths(FileChangesPathType::DeletedFiles, &self.repo_path);
        let deleted_dirs_nodes = self
            .connection
            .get_directory_nodes_by_paths(&deleted_dirs)
            .unwrap();

        // Remove deleted directories (and their relationships)
        let deleted_dir_ids = deleted_dirs_nodes
            .iter()
            .map(|dir| dir.id)
            .collect::<Vec<_>>();
        let _ = self
            .connection
            .delete_by(KuzuNodeType::DirectoryNode, "id", &deleted_dir_ids);
    }

    fn new_node_id_heads(&mut self) -> (i64, i64, i64) {
        // Compute the max id of each node type
        let max_definition_id = self
            .connection
            .agg_node_by(KuzuNodeType::DefinitionNode, "max", "id")
            .unwrap();
        let max_file_id = self
            .connection
            .agg_node_by(KuzuNodeType::FileNode, "max", "id")
            .unwrap();
        let max_dir_id = self
            .connection
            .agg_node_by(KuzuNodeType::DirectoryNode, "max", "id")
            .unwrap();

        (max_definition_id, max_file_id, max_dir_id)
    }

    pub fn derive_additive_definition_changes(
        &self,
        repo_path: &str,
    ) -> KuzuNodeChanges<DefinitionNode> {
        // Get definition nodes from modified files
        let changed_files = self
            .file_changes
            .get_rel_paths(FileChangesPathType::ChangedFiles, repo_path);
        let changed_def_nodes = self
            .connection
            .get_definition_nodes_by_paths(&changed_files)
            .unwrap();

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

        // Return the changes
        KuzuNodeChanges {
            modified_nodes: changed_definitions,
            added_nodes: added_definitions,
        }
    }
}
