use crate::analysis::types::{
    DefinitionType,
    DefinitionLocation, 
    DefinitionNode, 
    DefinitionRelationship, 
    FileDefinitionRelationship
};
use crate::parsing::processor::FileProcessingResult;
use parser_core::python::{
    definitions::PythonDefinitionInfo,
    fqn::{PythonFqn, python_fqn_to_string},
    types::PythonDefinitionType,
};
use std::collections::HashMap;

/// Handles Python-specific analysis operations
pub struct PythonAnalyzer;

impl Default for PythonAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl PythonAnalyzer {
    /// Create a new Python analyzer
    pub fn new() -> Self {
        Self
    }

    /// Process definitions from a file result and update the merged definitions map
    pub fn process_definitions(
        &self,
        file_result: &FileProcessingResult,
        relative_file_path: &str,
        merged_definitions: &mut HashMap<String, (DefinitionNode, PythonFqn)>,
        file_definition_relationships: &mut Vec<FileDefinitionRelationship>,
    ) {
        for definition in &file_result.definitions {
            if let Some((location, fqn)) =
                self.create_definition_location(definition, relative_file_path)?
            {
                let fqn_string = python_fqn_to_string(&fqn);
                let definition_node = DefinitionNode::new(
                    fqn_string.clone(),
                    definition.name.clone(),
                    DefinitionType::Python(definition.definition_type),
                    location,
                );
                merged_definitions.insert(fqn_string.clone(), (definition_node, fqn));
                file_definition_relationships.push(FileDefinitionRelationship {
                    file_path: relative_file_path.to_string(),
                    definition_fqn: fqn_string,
                    relationship_type: "FILE_DEFINES".to_string(),
                });
            }
        }
    }

    /// Create a definition location from a definition info
    fn create_definition_location(
        &self,
        definition: &PythonDefinitionInfo,
        file_path: &str,
    ) -> Result<Option<(DefinitionLocation, PythonFqn)>, String> {
        // Only create definition locations if we have an FQN
        if let Some(ref fqn) = definition.fqn {
            let line_number = self.calculate_line_number(definition);
            let location = DefinitionLocation {
                file_path: file_path.to_string(),
                start_byte: definition.match_info.range.byte_offset.0 as i64,
                end_byte: definition.match_info.range.byte_offset.1 as i64,
                line_number,
            };

            Ok(Some((location, fqn.clone())))
        } else {
            // Skip definitions without FQNs
            log::debug!(
                "Skipping definition '{}' without FQN in file '{}'",
                definition.name,
                file_path
            );
            Ok(None)
        }
    }

    /// Create definition-to-definition relationships using merged definitions
    pub fn add_definition_relationships(
        &self,
        merged_definitions: &HashMap<String, (DefinitionNode, PythonFqn)>,
        definition_relationships: &mut Vec<DefinitionRelationship>,
    ) {
        for (child_fqn_string, (child_def, child_fqn)) in merged_definitions {
            if let Some(parent_fqn) = self.get_parent_fqn(child_fqn) {
                let parent_fqn_string = python_fqn_to_string(&parent_fqn);
                if let Some((parent_def, _)) = merged_definitions.get(&parent_fqn_string) {
                    if let Some(relationship_type) = self.get_definition_relationship_type(
                        &parent_def.definition_type,
                        &child_def.definition_type,
                    ) {
                        definition_relationships.push(DefinitionRelationship {
                            from_definition_fqn: parent_fqn_string,
                            to_definition_fqn: child_fqn_string.clone(),
                            relationship_type,
                        });
                    }
                }
            }
        }
    }

    /// Extract parent FQN from a given FQN
    fn get_parent_fqn(&self, fqn: &PythonFqn) -> Option<PythonFqn> {
        if fqn.parts.len() <= 1 {
            return None;
        }

        let parent_parts = fqn.parts[..fqn.parts.len() - 1];
        if parent_parts.is_empty() {
            None
        } else {
            parent_parts
        }
    }

    fn simplify_definition_type(&self, definition_type: &PythonDefinitionType) -> PythonDefinitionType {
        use PythonDefinitionType::*;

        match definition_type {
            Class | DecoratedClass => Class,
            Method | AsyncMethod | DecoratedMethod | DecoratedAsyncMethod => Method,
            Function | AsyncFunction | DecoratedFunction | DecoratedAsyncFunction => Function,
            Lambda => Lambda
        }
    }

    /// Determine the relationship type between parent and child definitions using proper types
    fn get_definition_relationship_type(
        &self,
        parent_type: &PythonDefinitionType,
        child_type: &PythonDefinitionType,
    ) -> Option<String> {
        use PythonDefinitionType::*;
        
        let parent_type = self.simplify_definition_type(parent_type);
        let child_type = self.simplify_definition_type(child_type);

        match (parent_type, child_type) {
            (Class, Class) => Some("CLASS_TO_CLASS".to_string()),
            (Class, Method) => Some("CLASS_TO_METHOD".to_string()),
            (Class, Function) => Some("CLASS_TO_FUNCTION".to_string()), // Technically invalid
            (Class, Lambda) => Some("CLASS_TO_LAMBDA".to_string()),
            (Method, Method) => Some("METHOD_TO_METHOD".to_string()),
            (Method, Class) => Some("METHOD_TO_CLASS".to_string()),
            (Method, Function) => Some("METHOD_TO_FUNCTION".to_string()),
            (Method, Function) => Some("METHOD_TO_FUNCTION".to_string()),
            (Method, Lambda) => Some("METHOD_TO_LAMBDA".to_string()),
            (Function, Function) => Some("FUNCTION_TO_FUNCTION".to_string()),
            (Function, Class) => Some("FUNCTION_TO_CLASS".to_string()),
            (Function, Method) => Some("FUNCTION_TO_METHOD".to_string()), // Technically invalid
            (Function, Lambda) => Some("FUNCTION_TO_LAMBDA".to_string()),
            (Lambda, Lambda) => Some("LAMBDA_TO_LAMBDA".to_string()),
            (Lambda, Class) => Some("LAMBDA_TO_CLASS".to_string()),
            (Lambda, Method) => Some("LAMBDA_TO_METHOD".to_string()),
            (Lambda, Function) => Some("LAMBDA_TO_FUNCTION".to_string()),
            _ => None, // Unknown or unsupported relationship
        }
    }

    /// Calculate approximate line number from byte position
    fn calculate_line_number(&self, definition: &PythonDefinitionInfo) -> i32 {
        // Use the line number from the match info (1-indexed)
        definition.match_info.range.start.line as i32
    }
}
