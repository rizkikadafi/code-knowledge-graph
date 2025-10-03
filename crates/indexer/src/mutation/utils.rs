use std::collections::{HashMap, HashSet};
use tracing::{debug, info, warn};

use crate::analysis::types::{GraphData, ImportedSymbolLocation, RelationshipKind};
use database::graph::RelationshipType;
use parser_core::utils::Range;

/// Node ID generator for assigning integer IDs to nodes
#[derive(Debug, Clone)]
pub struct NodeIdGenerator {
    /// Directory path to ID mapping
    directory_ids: HashMap<String, u32>,
    /// File path to ID mapping
    file_ids: HashMap<String, u32>,
    /// Definition byte range to ID mapping
    definition_ids: HashMap<(String, usize, usize), u32>,
    /// Imported symbol byte range to ID mapping
    imported_symbol_ids: HashMap<(String, usize, usize), u32>,
    /// Next available IDs for each type
    pub next_directory_id: u32,
    pub next_file_id: u32,
    pub next_definition_id: u32,
    pub next_imported_symbol_id: u32,
}

impl Default for NodeIdGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl NodeIdGenerator {
    pub fn new() -> Self {
        Self {
            directory_ids: HashMap::new(),
            file_ids: HashMap::new(),
            definition_ids: HashMap::new(),
            imported_symbol_ids: HashMap::new(),
            next_directory_id: 1,
            next_file_id: 1,
            next_definition_id: 1,
            next_imported_symbol_id: 1,
        }
    }

    /// Clear all ID mappings while preserving the next ID counters
    pub fn clear(&mut self) {
        self.directory_ids.clear();
        self.file_ids.clear();
        self.definition_ids.clear();
        self.imported_symbol_ids.clear();
    }

    pub fn get_or_assign_directory_id(&mut self, path: &str) -> u32 {
        if let Some(&id) = self.directory_ids.get(path) {
            return id;
        }

        let id = self.next_directory_id;
        self.directory_ids.insert(path.to_string(), id);
        self.next_directory_id += 1;
        id
    }

    pub fn get_or_assign_file_id(&mut self, path: &str) -> u32 {
        if let Some(&id) = self.file_ids.get(path) {
            return id;
        }

        let id = self.next_file_id;
        self.file_ids.insert(path.to_string(), id);
        self.next_file_id += 1;
        id
    }

    pub fn get_or_assign_definition_id(&mut self, file_path: &str, range: &Range) -> u32 {
        if let Some(&id) = self.definition_ids.get(&(
            file_path.to_string(),
            range.byte_offset.0,
            range.byte_offset.1,
        )) {
            return id;
        }

        let id = self.next_definition_id;
        self.definition_ids.insert(
            (
                file_path.to_string(),
                range.byte_offset.0,
                range.byte_offset.1,
            ),
            id,
        );
        self.next_definition_id += 1;
        id
    }

    pub fn get_or_assign_imported_symbol_id(&mut self, location: &ImportedSymbolLocation) -> u32 {
        if let Some(&id) = self.imported_symbol_ids.get(&(
            location.file_path.to_string(),
            location.start_byte as usize,
            location.end_byte as usize,
        )) {
            return id;
        }

        let id = self.next_imported_symbol_id;
        self.imported_symbol_ids.insert(
            (
                location.file_path.to_string(),
                location.start_byte as usize,
                location.end_byte as usize,
            ),
            id,
        );
        self.next_imported_symbol_id += 1;

        id
    }

    pub fn get_directory_id(&self, path: &str) -> Option<u32> {
        self.directory_ids.get(path).copied()
    }

    pub fn get_file_id(&self, path: &str) -> Option<u32> {
        self.file_ids.get(path).copied()
    }

    pub fn get_definition_id(&self, file_path: &str, start_byte: usize, end_byte: usize) -> Option<u32> {
        self.definition_ids
            .get(&(
                file_path.to_string(),
                start_byte,
                end_byte,
            ))
            .copied()
    }

    pub fn get_imported_symbol_id(&self, file_path: &str, start_byte: usize, end_byte: usize) -> Option<u32> {
        self.imported_symbol_ids
            .get(&(
                file_path.to_string(),
                start_byte,
                end_byte,
            ))
            .copied()
    }
}

pub struct GraphMapper<'a> {
    pub graph_data: &'a mut GraphData,
    pub node_id_generator: &'a mut NodeIdGenerator,
}

impl<'a> GraphMapper<'a> {
    /// Create a new writer service
    pub fn new(graph_data: &'a mut GraphData, node_id_generator: &'a mut NodeIdGenerator) -> Self {
        Self {
            graph_data,
            node_id_generator,
        }
    }

    /// Pre-assign integer IDs to all nodes
    pub fn assign_node_ids(&mut self) {
        // Assign directory IDs
        for dir_node in &self.graph_data.directory_nodes {
            self.node_id_generator
                .get_or_assign_directory_id(&dir_node.path);
        }

        // Assign file IDs
        for file_node in &self.graph_data.file_nodes {
            self.node_id_generator
                .get_or_assign_file_id(&file_node.path);
        }

        // Assign definition IDs
        for def_node in &self.graph_data.definition_nodes {
            self.node_id_generator.get_or_assign_definition_id(
                &def_node.location.file_path,
                &def_node.location.to_range(),
            );
        }

        // Assign imported symbol IDs
        for imported_symbol_node in &self.graph_data.imported_symbol_nodes {
            self.node_id_generator
                .get_or_assign_imported_symbol_id(&imported_symbol_node.location);
        }
    }

    /// Consolidate all relationships into four categories with integer IDs and types
    pub fn consolidate_relationships(&mut self) -> Result<(), anyhow::Error> {
        let mut dir_not_found = 0;
        let mut file_not_found = 0;
        let mut def_not_found = 0;
        let mut import_not_found = 0;
        let mut calls_count = 0;
        // let mut missing_source_fqns = HashSet::new();
        // let mut missing_target_fqns = HashSet::new();

        // // Process directory-to-directory relationships
        // for dir_rel in &mut self.graph_data.relationships {
        //     if dir_rel.kind != RelationshipKind::DirectoryToDirectory {
        //         continue;
        //     }
        //     let Some(from_path) = dir_rel.source_path.as_ref() else {
        //         continue;
        //     };
        //     let Some(to_path) = dir_rel.target_path.as_ref() else {
        //         continue;
        //     };

        //     let Some(source_id) = self.node_id_generator.get_directory_id(&from_path)
        //     else {
        //         dir_not_found += 1;
        //         warn!(
        //             "(DIR_CONTAINS_DIR) Source directory ID not found: Directory({})",
        //             from_path
        //         );
        //         continue;
        //     };

        //     if dir_rel.relationship_type == RelationshipType::DirContainsDir.as_string() {
        //         let Some(target_id) = self.node_id_generator.get_directory_id(&to_path)
        //         else {
        //             dir_not_found += 1;
        //             warn!(
        //                 "(DIR_CONTAINS_DIR) Target directory ID not found: Directory({})",
        //                 to_path
        //             );
        //             continue;
        //         };
        //         dir_rel.target_id = Some(target_id);
        //     }
        //     dir_rel.source_id = Some(source_id);
        //     warn!("dir_to_dir_rel(source_id: {:?}, target_id: {:?})", dir_rel.source_id, dir_rel.target_id);
        // }

        // // Process directory-to-file relationships
        // for dir_rel in &mut self.graph_data.relationships {
        //     if dir_rel.kind != RelationshipKind::DirectoryToFile {
        //         continue;
        //     }
        //     let Some(from_path) = dir_rel.source_path.as_ref() else {
        //         continue;
        //     };
        //     let Some(to_path) = dir_rel.target_path.as_ref() else {
        //         continue;
        //     };

        //     let Some(source_id) = self.node_id_generator.get_directory_id(&from_path)
        //     else {
        //         dir_not_found += 1;
        //         warn!(
        //             "(DIR_CONTAINS_DIR) Source directory ID not found: Directory({})",
        //             from_path
        //         );
        //         continue;
        //     };

        //     if dir_rel.relationship_type == RelationshipType::DirContainsFile.as_string() {
        //         let Some(target_id) = self.node_id_generator.get_file_id(&to_path) else {
        //             file_not_found += 1;
        //             warn!(
        //                 "(DIR_CONTAINS_FILE) Target file ID not found: File({})",
        //                 to_path
        //             );
        //             continue;
        //         };
        //         dir_rel.target_id = Some(target_id);
        //     }
        //     dir_rel.source_id = Some(source_id);
        //     warn!("dir_to_file_rel(source_id: {:?}, target_id: {:?})", dir_rel.source_id, dir_rel.target_id);
        // }

        // Process file-to-definition relationships
        for file_rel in &mut self.graph_data.relationships {
            if file_rel.kind != RelationshipKind::FileToDefinition {
                continue;
            }
            let Some(from_path) = file_rel.source_path.as_ref() else {
                continue;
            };
            let Some(to_path) = file_rel.target_path.as_ref() else {
                continue;
            };
            if file_rel.relationship_type == RelationshipType::Calls.as_str()
                || file_rel.relationship_type == RelationshipType::AmbiguouslyCalls.as_str()
            {
                calls_count += 1;
            }

            let Some(source_id) = self.node_id_generator.get_file_id(&from_path) else {
                file_not_found += 1;
                // warn!(
                //     "(FILE_DEFINITION_RELATIONSHIPS) Source file ID not found: File({})",
                //     from_path
                // );
                continue;
            };

            let Some(target_id) = self.node_id_generator.get_definition_id(
                &to_path,
                file_rel.target_range.byte_offset.0 as usize,
                file_rel.target_range.byte_offset.1 as usize,
            ) else {
                def_not_found += 1;
                warn!(
                    "(FILE_DEFINITION_RELATIONSHIPS) Target definition ID not found: byte_offset({},{}) File({})",
                    file_rel.target_range.byte_offset.0 as usize,
                    file_rel.target_range.byte_offset.1 as usize,
                    to_path,
                );
                continue;
            };
            
            file_rel.target_id = Some(target_id);
            file_rel.source_id = Some(source_id);
        }

        // // Process file-to-imported-symbol relationships
        // for file_rel in &mut self.graph_data.relationships {
        //     if file_rel.kind != RelationshipKind::FileToImportedSymbol {
        //         continue;
        //     }
        //     let Some(from_path) = file_rel.source_path.as_ref() else {
        //         continue;
        //     };
        //     let Some(to_path) = file_rel.target_path.as_ref() else {
        //         continue;
        //     };
        //     if file_rel.relationship_type == RelationshipType::Calls.as_string()
        //         || file_rel.relationship_type == RelationshipType::AmbiguouslyCalls.as_string()
        //     {
        //         calls_count += 1;
        //     }

        //     let Some(source_id) = self.node_id_generator.get_file_id(&from_path) else {
        //         file_not_found += 1;
        //         warn!(
        //             "(FILE_IMPORT_RELATIONSHIPS) Source file ID not found: File({})",
        //             from_path
        //         );
        //         continue;
        //     };

        //     let Some(target_id) = self
        //         .node_id_generator
        //         .get_imported_symbol_id(&to_path, file_rel.target_range.byte_offset.0 as usize, file_rel.target_range.byte_offset.1 as usize)
        //     else {
        //         import_not_found += 1;
        //         warn!(
        //             "(FILE_IMPORT_RELATIONSHIPS) Target imported symbol ID not found: byte_offset({},{}) File({})",
        //             file_rel.target_range.byte_offset.0 as usize,
        //             file_rel.target_range.byte_offset.1 as usize,
        //             to_path,
        //         );
        //         continue;
        //     };

        //     file_rel.target_id = Some(target_id);
        //     file_rel.source_id = Some(source_id);
        // }

        // // Process definition-to-definition relationships
        // for def_rel in &mut self.graph_data.relationships {
        //     if def_rel.kind != RelationshipKind::DefinitionToDefinition {
        //         continue;
        //     }
        //     let Some(from_path) = def_rel.source_path.as_ref() else {
        //         continue;
        //     };
        //     let Some(to_path) = def_rel.target_path.as_ref() else {
        //         continue;
        //     };

        //     if def_rel.relationship_type == RelationshipType::Calls.as_string()
        //         || def_rel.relationship_type == RelationshipType::AmbiguouslyCalls.as_string()
        //     {
        //         calls_count += 1;
        //     }

        //     let Some(source_id) = self
        //         .node_id_generator
        //         .get_definition_id(&from_path, def_rel.source_range.byte_offset.0 as usize, def_rel.source_range.byte_offset.1 as usize)
        //     else {
        //         def_not_found += 1;
        //         // missing_source_fqns.insert((
        //         //     def_rel.from_definition_fqn.clone(),
        //         //     from_path.clone(),
        //         // ));
        //         debug!(
        //             "(DEFINITION_RELATIONSHIPS) Source definition ID not found: byte_offset({},{}) File({})",
        //             def_rel.source_range.byte_offset.0 as usize,
        //             def_rel.source_range.byte_offset.1 as usize,
        //             from_path,
        //         );
        //         continue;
        //     };

        //     let Some(target_id) = self
        //         .node_id_generator
        //         .get_definition_id(&to_path, def_rel.target_range.byte_offset.0 as usize, def_rel.target_range.byte_offset.1 as usize)
        //     else {
        //         def_not_found += 1;
        //         // missing_target_fqns.insert((
        //         //     def_rel.to_definition_fqn.clone(),
        //         //     to_path.clone(),
        //         // ));
        //         debug!(
        //             "(DEFINITION_RELATIONSHIPS) Target definition ID not found: byte_offset({},{}) File({})",
        //             def_rel.target_range.byte_offset.0 as usize,
        //             def_rel.target_range.byte_offset.1 as usize,
        //             to_path,
        //         );
        //         continue;
        //     };

        //     def_rel.target_id = Some(target_id);
        //     def_rel.source_id = Some(source_id);
        // }

        // // Process definition-to-imported-symbol relationships
        // for def_rel in &mut self.graph_data.relationships {
        //     if def_rel.kind != RelationshipKind::DefinitionToImportedSymbol {
        //         continue;
        //     }
        //     let Some(from_path) = def_rel.source_path.as_ref() else {
        //         continue;
        //     };
        //     let Some(to_path) = def_rel.target_path.as_ref() else {
        //         continue;
        //     };
        //     if def_rel.relationship_type == RelationshipType::Calls.as_string()
        //         || def_rel.relationship_type == RelationshipType::AmbiguouslyCalls.as_string()
        //     {
        //         calls_count += 1;
        //     }

        //     let Some(source_id) = self
        //         .node_id_generator
        //         .get_definition_id(&from_path, def_rel.source_range.byte_offset.0 as usize, def_rel.source_range.byte_offset.1 as usize)
        //     else {
        //         def_not_found += 1;
        //         // missing_source_fqns
        //         //     .insert((def_rel.definition_fqn.clone(), from_path.clone()));
        //         debug!(
        //             "(DEFINITION_IMPORT_RELATIONSHIPS) Source definition ID not found: byte_offset({},{}) File({})",
        //             def_rel.source_range.byte_offset.0 as usize,
        //             def_rel.source_range.byte_offset.1 as usize,
        //             from_path,
        //         );
        //         continue;
        //     };

        //     let Some(target_id) = self
        //         .node_id_generator
        //         .get_imported_symbol_id(&to_path, def_rel.target_range.byte_offset.0 as usize, def_rel.target_range.byte_offset.1 as usize)
        //     else {
        //         import_not_found += 1;
        //         warn!(
        //             "(DEFINITION_IMPORT_RELATIONSHIPS) Target imported symbol ID not found: byte_offset({},{}) File({})",
        //             def_rel.target_range.byte_offset.0 as usize,
        //             def_rel.target_range.byte_offset.1 as usize,
        //             to_path,
        //         );
        //         continue;
        //     };

        //     def_rel.target_id = Some(target_id);
        //     def_rel.source_id = Some(source_id);
        // }

        // // Process definition-to-imported-symbol relationships
        // for import_rel in &mut self.graph_data.relationships {
        //     if import_rel.kind != RelationshipKind::ImportedSymbolToDefinition {
        //         continue;
        //     }
        //     let Some(from_path) = import_rel.source_path.as_ref() else {
        //         continue;
        //     };
        //     let Some(to_path) = import_rel.target_path.as_ref() else {
        //         continue;
        //     };

        //     let Some(source_id) = self
        //         .node_id_generator
        //         .get_imported_symbol_id(&from_path, import_rel.source_range.byte_offset.0 as usize, import_rel.source_range.byte_offset.1 as usize)
        //     else {
        //         debug!(
        //             "(IMPORT_DEFINITION_RELATIONSHIPS) Source imported symbol ID not found: byte_offset({},{}) File({})",
        //             import_rel.source_range.byte_offset.0 as usize,
        //             import_rel.source_range.byte_offset.1 as usize,
        //             from_path,
        //         );
        //         continue;
        //     };

        //     let Some(target_id) = self.node_id_generator.get_definition_id(
        //         &to_path,
        //         import_rel.target_range.byte_offset.0 as usize,
        //         import_rel.target_range.byte_offset.1 as usize,
        //     ) else {
        //         warn!(
        //             "(IMPORT_DEFINITION_RELATIONSHIPS) Target definition ID not found: byte_offset({},{}) File({})",
        //             import_rel.target_range.byte_offset.0 as usize,
        //             import_rel.target_range.byte_offset.1 as usize,
        //             to_path,
        //         );
        //         continue;
        //     };

        //     import_rel.target_id = Some(target_id);
        //     import_rel.source_id = Some(source_id);
        // }

        // // Process imported-symbol-to-imported-symbol relationships
        // for import_rel in &mut self.graph_data.relationships
        // {
        //     if import_rel.kind != RelationshipKind::ImportedSymbolToImportedSymbol {
        //         continue;
        //     }

        //     let Some(from_path) = import_rel.source_path.as_ref() else {
        //         continue;
        //     };
        //     let Some(to_path) = import_rel.target_path.as_ref() else {
        //         continue;
        //     };

        //     let Some(source_id) = self
        //         .node_id_generator
        //         .get_imported_symbol_id(&from_path, import_rel.source_range.byte_offset.0 as usize, import_rel.source_range.byte_offset.1 as usize)
        //     else {
        //         debug!(
        //             "(IMPORT_IMPORT_RELATIONSHIPS) Source imported symbol ID not found: byte_offset({},{}) File({})",
        //             import_rel.source_range.byte_offset.0 as usize,
        //             import_rel.source_range.byte_offset.1 as usize,
        //             from_path,
        //         );
        //         continue;
        //     };

        //     let Some(target_id) = self
        //         .node_id_generator
        //         .get_imported_symbol_id(&to_path, import_rel.target_range.byte_offset.0 as usize, import_rel.target_range.byte_offset.1 as usize)
        //     else {
        //         warn!(
        //             "(IMPORT_IMPORT_RELATIONSHIPS) Target imported symbol ID not found: byte_offset({},{}) File({})",
        //             import_rel.target_range.byte_offset.0 as usize,
        //             import_rel.target_range.byte_offset.1 as usize,
        //             to_path,
        //         );
        //         continue;
        //     };

        //     import_rel.target_id = Some(target_id);
        //     import_rel.source_id = Some(source_id);
        // }

        // // Process imported-symbol-to-file relationships
        // for import_rel in &mut self.graph_data.relationships {
        //     if import_rel.kind != RelationshipKind::ImportedSymbolToFile {
        //         continue;
        //     }
        //     let Some(from_path) = import_rel.source_path.as_ref() else {
        //         continue;
        //     };
        //     let Some(to_path) = import_rel.target_path.as_ref() else {
        //         continue;
        //     };

        //     let Some(source_id) = self
        //         .node_id_generator
        //         .get_imported_symbol_id(&from_path, import_rel.source_range.byte_offset.0 as usize, import_rel.source_range.byte_offset.1 as usize)
        //     else {
        //         debug!(
        //             "(IMPORT_FILE_RELATIONSHIPS) Source imported symbol ID not found: byte_offset({},{}) File({})",
        //             import_rel.source_range.byte_offset.0 as usize,
        //             import_rel.source_range.byte_offset.1 as usize,
        //             from_path,
        //         );
        //         continue;
        //     };

        //     let Some(target_id) = self
        //         .node_id_generator
        //         .get_file_id(&to_path)
        //     else {
        //         warn!(
        //             "(IMPORT_FILE_RELATIONSHIPS) Target file ID not found: File({})",
        //             to_path
        //         );
        //         continue;
        //     };

        //     import_rel.target_id = Some(target_id);
        //     import_rel.source_id = Some(source_id);
        // }

        // info!(
        //     "Consolidated relationships: dir_not_found: {}, file_not_found: {}, def_not_found: {}, import_not_found: {}",
        //     dir_not_found, file_not_found, def_not_found, import_not_found
        // );
        // info!("Consolidated calls count: {}", calls_count);

        // // Show summary of missing definitions instead of individual warnings
        // if !missing_source_fqns.is_empty() {
        //     warn!(
        //         "Missing source definitions: {} unique FQNs",
        //         missing_source_fqns.len()
        //     );
        //     for (fqn, _file) in missing_source_fqns.iter().take(5) {
        //         debug!("  Missing source: {}", fqn);
        //     }
        //     if missing_source_fqns.len() > 5 {
        //         debug!("  ... and {} more", missing_source_fqns.len() - 5);
        //     }
        // }

        // if !missing_target_fqns.is_empty() {
        //     warn!(
        //         "Missing target definitions: {} unique FQNs",
        //         missing_target_fqns.len()
        //     );
        //     for (fqn, _file) in missing_target_fqns.iter().take(5) {
        //         debug!("  Missing target: {}", fqn);
        //     }
        //     if missing_target_fqns.len() > 5 {
        //         debug!("  ... and {} more", missing_target_fqns.len() - 5);
        //     }
        // }

        // // Show summary of missing definitions instead of individual warnings
        // if !missing_source_fqns.is_empty() {
        //     warn!(
        //         "Missing source definitions: {} unique FQNs",
        //         missing_source_fqns.len()
        //     );
        //     for (fqn, _file) in missing_source_fqns.iter().take(5) {
        //         debug!("  Missing source: {}", fqn);
        //     }
        //     if missing_source_fqns.len() > 5 {
        //         debug!("  ... and {} more", missing_source_fqns.len() - 5);
        //     }
        // }

        // if !missing_target_fqns.is_empty() {
        //     warn!(
        //         "Missing target definitions: {} unique FQNs",
        //         missing_target_fqns.len()
        //     );
        //     for (fqn, _file) in missing_target_fqns.iter().take(5) {
        //         debug!("  Missing target: {}", fqn);
        //     }
        //     if missing_target_fqns.len() > 5 {
        //         debug!("  ... and {} more", missing_target_fqns.len() - 5);
        //     }
        // }

        warn!("DEF NOT FOUND: {}", def_not_found);

        Ok(())
    }
}
