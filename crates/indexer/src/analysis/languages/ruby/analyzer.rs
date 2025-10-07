//! Main Ruby analyzer orchestrating the semantic analysis process.
//!
//! This module implements the central [`RubyAnalyzer`] that coordinates the two-phase
//! Ruby code analysis process, transforming parsed structural data into a semantic
//! Knowledge Graph with accurate cross-references.

use crate::analysis::common::DefinitionIndex;
use crate::analysis::types::{ConsolidatedRelationship, DefinitionNode, DefinitionType, FqnType};
use crate::parsing::processor::{FileProcessingResult, References};
use database::graph::RelationshipType;
use internment::ArcIntern;
use parser_core::utils::Range;
use parser_core::{
    references::ReferenceInfo,
    ruby::{
        references::types::{RubyExpressionMetadata, RubyReferenceType, RubyTargetResolution},
        types::{RubyDefinitionType, RubyFqn},
    },
};
use std::collections::HashMap;

// Import the new Ruby-specific analyzers
use super::ExpressionResolver;

pub type RubyReference =
    ReferenceInfo<RubyTargetResolution, RubyReferenceType, RubyExpressionMetadata, RubyFqn>;

pub struct RubyAnalyzer {
    expression_resolver: Option<ExpressionResolver>,
    /// Interval tree-based index for efficient O(log n) scope lookups
    definition_index: DefinitionIndex,
    stats: AnalyzerStats,
}

#[derive(Debug, Default)]
pub struct AnalyzerStats {
    pub definitions_processed: usize,
    pub references_processed: usize,
    pub relationships_created: usize,
}

impl Default for RubyAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl RubyAnalyzer {
    pub fn new() -> Self {
        Self {
            expression_resolver: Some(ExpressionResolver::new()),
            definition_index: DefinitionIndex::new(),
            stats: AnalyzerStats::default(),
        }
    }

    pub fn get_stats(&self) -> &AnalyzerStats {
        &self.stats
    }

    /// Get a reference to the definition index for advanced queries
    pub fn definition_index(&self) -> &DefinitionIndex {
        &self.definition_index
    }

    pub fn process_definitions(
        &mut self,
        file_result: &FileProcessingResult,
        relative_file_path: &str,
        definition_nodes: &mut Vec<DefinitionNode>,
        relationships: &mut Vec<ConsolidatedRelationship>,
    ) -> Result<(), String> {
        if let Some(defs) = file_result.definitions.iter_ruby() {
            // Collect all definitions for this file first (for efficient batch indexing)
            let mut file_definitions = Vec::new();

            for definition in defs {
                // Process all definition types including modules for better scope resolution
                // Modules provide namespace context that's important for method resolution
                let definition_node = DefinitionNode::new(
                    FqnType::Ruby(definition.fqn.clone()),
                    definition.name.clone(),
                    DefinitionType::Ruby(definition.definition_type),
                    definition.range,
                    relative_file_path.to_string(),
                );

                let fqn_type: FqnType = FqnType::Ruby(definition.fqn.clone());

                // Collect for batch indexing (store definition + fqn_type separately)
                file_definitions.push((definition_node.clone(), fqn_type.clone()));

                let mut relationship = ConsolidatedRelationship::file_to_definition(
                    relative_file_path.to_string(),
                    relative_file_path.to_string(),
                );
                relationship.relationship_type = RelationshipType::FileDefines;
                relationship.source_range = ArcIntern::new(Range::empty());
                relationship.target_range = ArcIntern::new(definition.range);
                relationships.push(relationship);

                // Add definition to expression resolver if available
                if let Some(ref mut resolver) = self.expression_resolver {
                    resolver.add_definition(fqn_type.to_string(), definition_node, &fqn_type);
                }

                self.stats.definitions_processed += 1;
            }

            // Batch build interval tree for this file (O(n log n) instead of O(n²))
            if !file_definitions.is_empty() {
                // Split into DefinitionNodes and FqnTypes
                let mut def_nodes = Vec::new();
                let mut fqn_types = HashMap::new();
                
                for (def_node, fqn_type) in file_definitions {
                    fqn_types.insert(def_node.fqn.clone(), fqn_type);
                    def_nodes.push(def_node);
                }
                
                let mut definitions_by_file = HashMap::new();
                definitions_by_file.insert(relative_file_path.to_string(), def_nodes);
                
                let mut fqn_types_by_file = HashMap::new();
                fqn_types_by_file.insert(relative_file_path.to_string(), fqn_types);
                
                let file_index =
                    crate::analysis::common::DefinitionIndex::build_from_definitions(
                        definitions_by_file
                    );
                
                // Merge into main index
                for (file_path, index) in file_index.file_indexes {
                    self.definition_index.file_indexes.insert(file_path, index);
                }
            }
        }

        Ok(())
    }

    /// Create definition-to-definition relationships using interval tree-based index
    ///
    /// This replaces the old FQN-parsing approach with efficient O(log n) range lookups.
    /// **No FQN string parsing needed** - just byte range queries!
    pub fn add_definition_relationships(
        &self,
        definition_nodes: &mut Vec<DefinitionNode>,
        relationships: &mut Vec<ConsolidatedRelationship>,
    ) {
        // Iterate through all files in the index
        for file_path in self.definition_index.file_paths() {
            if let Some(file_index) = self.definition_index.get_file_index(file_path) {
                // For each definition in this file
                for child_def in definition_nodes.iter() {
                    // Use interval tree to find the immediate parent definition (O(log n))
                    if let Some(parent_def) = file_index.find_parent(child_def.range) {
                        // Determine relationship type based on parent and child types
                        if let Some(relationship_type) = self.get_definition_relationship_type(
                            &parent_def.definition_type,
                            &child_def.definition_type,
                        ) {
                            let mut relationship = ConsolidatedRelationship::definition_to_definition(
                                parent_def.file_path.clone(),
                                child_def.file_path.clone(),
                            );
                            relationship.relationship_type = relationship_type;
                            relationship.source_range = ArcIntern::new(parent_def.range);
                            relationship.target_range = ArcIntern::new(child_def.range);
                            relationships.push(relationship);
                        }
                    }
                }
            }
        }
    }

    /// Processes Ruby references and creates call relationships in the Knowledge Graph.
    pub fn process_references(
        &mut self,
        references: &References,
        file_path: &str,
        relationships: &mut Vec<ConsolidatedRelationship>,
    ) {
        if let Some(ref mut resolver) = self.expression_resolver {
            let initial_count = relationships.len();

            resolver.process_references(references, file_path, relationships);

            let new_relationships = relationships.len() - initial_count;

            self.stats.references_processed += new_relationships;
            self.stats.relationships_created += new_relationships;
        }
    }


    /// Determine the relationship type between parent and child definitions using proper types
    fn get_definition_relationship_type(
        &self,
        parent_type: &DefinitionType,
        child_type: &DefinitionType,
    ) -> Option<RelationshipType> {
        use RubyDefinitionType::*;

        match (parent_type, child_type) {
            // Class relationships
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(Method)) => {
                Some(RelationshipType::ClassToMethod)
            }
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(SingletonMethod)) => {
                Some(RelationshipType::ClassToSingletonMethod)
            }
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(Class)) => {
                Some(RelationshipType::ClassToClass)
            }
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(Lambda)) => {
                Some(RelationshipType::ClassToLambda)
            }
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(Proc)) => {
                Some(RelationshipType::ClassToProc)
            }
            // Module relationships
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(Method)) => {
                Some(RelationshipType::ModuleToMethod)
            }
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(SingletonMethod)) => {
                Some(RelationshipType::ModuleToSingletonMethod)
            }
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(Class)) => {
                Some(RelationshipType::ModuleToClass)
            }
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(Module)) => {
                Some(RelationshipType::ModuleToModule)
            }
            _ => None, // Unknown or unsupported relationship
        }
    }

    /// Get the Ruby-specific scope relationship between definitions
    pub fn get_ruby_scope_relationship(
        parent_type: &RubyDefinitionType,
        child_type: &RubyDefinitionType,
    ) -> Option<String> {
        use RubyDefinitionType::*;

        match (parent_type, child_type) {
            // Namespace relationships
            (Module, _) => Some("NAMESPACE".to_string()),
            (Class, Method | SingletonMethod) => Some("SCOPE".to_string()),
            // Block relationships - Note: Block is not a RubyDefinitionType, so this pattern won't work
            (Method | SingletonMethod, _) => Some("BLOCK_SCOPE".to_string()),
            _ => None,
        }
    }
}
