use crate::analysis::common::{create_imported_symbol_identifier, create_imported_symbol_location, FileDefinitionIndex};
use crate::analysis::types::{
    ConsolidatedRelationship, DefinitionNode, DefinitionType, FqnType, ImportType,
    ImportedSymbolNode,
};
use crate::parsing::processor::{FileProcessingResult, References};
use database::graph::RelationshipType;
use database::schema::types::RelationshipKind;
use internment::ArcIntern;
use crate::analysis::common::ArcDefinitionNode;
use parser_core::typescript::{
    ast::typescript_fqn_to_string,
    references::types::{TypeScriptReferenceTarget, TypeScriptTargetResolution},
    types::TypeScriptDefinitionType,
};
use parser_core::utils::Range;
use std::collections::HashMap;
use std::sync::Arc;

// Handles TypeScript-specific analysis operations
pub struct TypeScriptAnalyzer {
    /// Interval tree-based index for efficient O(log n) scope lookups
    index: HashMap<String, Arc<FileDefinitionIndex>>,
}

impl Default for TypeScriptAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeScriptAnalyzer {
    /// Create a new TypeScript analyzer
    pub fn new() -> Self {
        Self {
            index: HashMap::new(),
        }
    }

    /// Process definitions from a file result and update the definition index
    pub fn process_definitions(
        &mut self,
        file_result: &FileProcessingResult,
        relative_file_path: &str,
        definition_nodes: &mut Vec<Arc<DefinitionNode>>,
        relationships: &mut Vec<ConsolidatedRelationship>,
    ) {
        if let Some(defs) = file_result.definitions.iter_typescript() {
            // Collect all definitions for this file first (for efficient batch indexing)

            let mut file_defns = Vec::new();

            for definition in defs {
                if definition.definition_type == TypeScriptDefinitionType::Namespace {
                    continue;
                }

                let definition_node = Arc::new(DefinitionNode::new(
                    FqnType::TypeScript(definition.fqn.clone()),
                    definition.name.clone(),
                    DefinitionType::TypeScript(definition.definition_type),
                    definition.range,
                    relative_file_path.to_string(),
                ));

                file_defns.push(ArcDefinitionNode(definition_node.clone()));
                definition_nodes.push(definition_node.clone());

                // If top-level definition, add file-to-definition relationship
                if definition.fqn.len() == 1 {
                    let relationship = ConsolidatedRelationship {
                        source_path: Some(ArcIntern::new(relative_file_path.to_string())),
                        target_path: Some(ArcIntern::new(relative_file_path.to_string())),
                        kind: RelationshipKind::FileToDefinition,
                        relationship_type: RelationshipType::FileDefines,
                        source_range: ArcIntern::new(Range::empty()),
                        target_range: ArcIntern::new(definition.range),
                        ..Default::default()
                    };
                    relationships.push(relationship);
                }
            }

            let file_index = Arc::new(FileDefinitionIndex::new(relative_file_path.to_string(), file_defns));
            self.index.insert(relative_file_path.to_string(), file_index);
        }
    }

    /// Process imported symbols from a file result and update the import map
    pub fn process_imports(
        &self,
        file_result: &FileProcessingResult,
        relative_file_path: &str,
        imported_symbol_map: &mut HashMap<(String, String), Vec<ImportedSymbolNode>>,
        relationships: &mut Vec<ConsolidatedRelationship>,
    ) {
        if let Some(imported_symbols) = &file_result.imported_symbols
            && let Some(imports) = imported_symbols.iter_typescript()
        {
            for imported_symbol in imports {
                let location =
                    create_imported_symbol_location(imported_symbol.range, relative_file_path);
                let identifier =
                    create_imported_symbol_identifier(imported_symbol.identifier.as_ref());
                let scope_fqn_string = if let Some(ref scope) = imported_symbol.scope {
                    typescript_fqn_to_string(scope)
                } else {
                    "".to_string()
                };
                let imported_symbol_node = ImportedSymbolNode::new(
                    ImportType::TypeScript(imported_symbol.import_type),
                    imported_symbol.import_path.clone(),
                    identifier,
                    location.clone(),
                );

                if let Some(imported_symbol_nodes) = imported_symbol_map
                    .get_mut(&(scope_fqn_string.clone(), relative_file_path.to_string()))
                {
                    imported_symbol_nodes.push(imported_symbol_node);
                } else {
                    imported_symbol_map.insert(
                        (scope_fqn_string.clone(), relative_file_path.to_string()),
                        vec![imported_symbol_node],
                    );
                }

                let mut relationship = ConsolidatedRelationship::file_to_imported_symbol(
                    relative_file_path.to_string(),
                    location.file_path.clone(),
                );
                relationship.relationship_type = RelationshipType::FileImports;
                relationship.source_range = ArcIntern::new(Range::empty());
                relationship.target_range = ArcIntern::new(location.range());
                relationships.push(relationship);
            }
        }
    }

    pub fn process_references(
        &self,
        file_references: &Option<References>,
        relative_file_path: &str,
        relationships: &mut Vec<ConsolidatedRelationship>,
    ) {
        if let Some(analyzer_references) = file_references {
            let iter_refs = analyzer_references.iter_typescript();
            if let Some(iter_refs) = iter_refs {
                for reference in iter_refs {
                    let target_defn = match &reference.target {
                        TypeScriptReferenceTarget::Resolved(target) => target,
                        _ => continue,
                    };
                    let target_defn = match &**target_defn {
                        TypeScriptTargetResolution::Definition(definition) => definition,
                        _ => continue,
                    };

                    let Some(scope) = &reference.scope else {
                        let mut relationship = ConsolidatedRelationship::file_to_definition(
                            relative_file_path.to_string(),
                            relative_file_path.to_string(),
                        );
                        relationship.relationship_type = RelationshipType::Calls;
                        relationship.source_range = ArcIntern::new(Range::empty());
                        relationship.target_range = ArcIntern::new(target_defn.range);
                        relationships.push(relationship);
                        continue;
                    };


                    let Some(scope_range) = scope.last().map(|part| part.range) else {
                        continue;
                    };

                    let relationship = ConsolidatedRelationship {
                        source_path: Some(ArcIntern::new(relative_file_path.to_string())),
                        target_path: Some(ArcIntern::new(relative_file_path.to_string())),
                        kind: RelationshipKind::DefinitionToDefinition,
                        relationship_type: RelationshipType::Calls,
                        source_range: ArcIntern::new(reference.range), // Call site location for source_start_line etc
                        target_range: ArcIntern::new(target_defn.range),
                        source_definition_range: Some(ArcIntern::new(scope_range)), // Source definition range for ID lookup
                        target_definition_range: Some(ArcIntern::new(target_defn.range)),
                        ..Default::default()
                    };

                    relationships.push(relationship);
                }
            }
        }
    }

    /// Create definition-to-definition and definition-to-imported-symbol relationships using interval tree-based index
    ///
    /// This replaces the old FQN-parsing approach with efficient O(log n) range lookups.
    /// **No FQN string parsing needed** - just byte range queries!
    pub fn add_definition_relationships(
        &self,
        definition_nodes: &mut Vec<DefinitionNode>,
        imported_symbol_map: &HashMap<(String, String), Vec<ImportedSymbolNode>>,
        relationships: &mut Vec<ConsolidatedRelationship>,
    ) {
        // Iterate through all files in the index
        for file_path in self.index.keys() {
            if let Some(file_index) = self.index.get(file_path) {
                // For each definition in this file
                for child_def in definition_nodes.iter() {
                    // Skip if this definition is not in the current file
                    if child_def.file_path != *file_path {
                        continue;
                    }

                    // Handle definition-to-imported-symbol relationships
                    // Use the FQN string for lookup in imported_symbol_map
                    let child_fqn_string = child_def.fqn.to_string();
                    if let Some(imported_symbol_nodes) =
                        imported_symbol_map.get(&(child_fqn_string, child_def.file_path.clone()))
                    {
                        for imported_symbol in imported_symbol_nodes {
                            let relationship = ConsolidatedRelationship {
                                source_path: Some(ArcIntern::new(child_def.file_path.clone())),
                                target_path: Some(ArcIntern::new(
                                    imported_symbol.location.file_path.clone(),
                                )),
                                kind: RelationshipKind::DefinitionToImportedSymbol,
                                relationship_type: RelationshipType::DefinesImportedSymbol,
                                source_range: ArcIntern::new(child_def.range),
                                target_range: ArcIntern::new(imported_symbol.location.range()),
                                ..Default::default()
                            };
                            relationships.push(relationship);
                        }
                    }

                    // Handle definition-to-definition relationships
                    // Use interval tree to find the immediate parent definition (O(log n))
                    if let Some(parent_def) = file_index.find_parent(child_def.range) {
                        // Determine relationship type based on parent and child types
                        if let Some(relationship_type) = self.get_definition_relationship_type(
                            &parent_def.definition_type,
                            &child_def.definition_type,
                        ) {
                            let relationship = ConsolidatedRelationship {
                                source_path: Some(ArcIntern::new(parent_def.file_path.clone())),
                                target_path: Some(ArcIntern::new(child_def.file_path.clone())),
                                kind: RelationshipKind::DefinitionToDefinition,
                                relationship_type,
                                source_range: ArcIntern::new(parent_def.range),
                                target_range: ArcIntern::new(child_def.range),
                                ..Default::default()
                            };
                            relationships.push(relationship);
                        }
                    }
                }
            }
        }
    }

    fn simplify_definition_type(&self, definition_type: &DefinitionType) -> DefinitionType {
        match definition_type {
            DefinitionType::TypeScript(TypeScriptDefinitionType::NamedClassExpression) => {
                DefinitionType::TypeScript(TypeScriptDefinitionType::Class)
            }
            DefinitionType::TypeScript(TypeScriptDefinitionType::NamedFunctionExpression) => {
                DefinitionType::TypeScript(TypeScriptDefinitionType::Function)
            }
            DefinitionType::TypeScript(TypeScriptDefinitionType::NamedArrowFunction) => {
                DefinitionType::TypeScript(TypeScriptDefinitionType::Function)
            }
            DefinitionType::TypeScript(
                TypeScriptDefinitionType::NamedGeneratorFunctionExpression,
            ) => DefinitionType::TypeScript(TypeScriptDefinitionType::Function),
            DefinitionType::TypeScript(TypeScriptDefinitionType::NamedCallExpression) => {
                DefinitionType::TypeScript(TypeScriptDefinitionType::Function)
            }
            _ => *definition_type,
        }
    }
    /// Determine the relationship type between parent and child definitions using proper types
    fn get_definition_relationship_type(
        &self,
        parent_type: &DefinitionType,
        child_type: &DefinitionType,
    ) -> Option<RelationshipType> {
        use TypeScriptDefinitionType::*;

        let parent_type = self.simplify_definition_type(parent_type);
        let child_type = self.simplify_definition_type(child_type);

        match (parent_type, child_type) {
            (DefinitionType::TypeScript(Class), DefinitionType::TypeScript(Class)) => {
                Some(RelationshipType::ClassToClass)
            }
            (DefinitionType::TypeScript(Class), DefinitionType::TypeScript(Method)) => {
                Some(RelationshipType::ClassToMethod)
            }
            (DefinitionType::TypeScript(Method), DefinitionType::TypeScript(Class)) => {
                Some(RelationshipType::MethodToClass)
            }
            (DefinitionType::TypeScript(Method), DefinitionType::TypeScript(Function)) => {
                Some(RelationshipType::MethodToFunction)
            }
            (DefinitionType::TypeScript(Function), DefinitionType::TypeScript(Class)) => {
                Some(RelationshipType::FunctionToClass)
            }
            (DefinitionType::TypeScript(Function), DefinitionType::TypeScript(Function)) => {
                Some(RelationshipType::FunctionToFunction)
            }
            (DefinitionType::TypeScript(Interface), DefinitionType::TypeScript(Class)) => {
                Some(RelationshipType::InterfaceToClass)
            }
            (DefinitionType::TypeScript(Interface), DefinitionType::TypeScript(Function)) => {
                Some(RelationshipType::InterfaceToFunction)
            }
            _ => None, // Unknown or unsupported relationship
        }
    }
}
