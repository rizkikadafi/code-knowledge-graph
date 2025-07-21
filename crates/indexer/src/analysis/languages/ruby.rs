use crate::analysis::types::{
    DefinitionLocation, DefinitionNode, DefinitionRelationship, DefinitionType,
    FileDefinitionRelationship, FqnType,
};
use crate::parsing::processor::FileProcessingResult;
use parser_core::ruby::{
    definitions::RubyDefinitionInfo,
    fqn::{RubyFqn, ruby_fqn_to_string},
    types::RubyDefinitionType,
};
use std::collections::HashMap;

/// Handles Ruby-specific analysis operations
pub struct RubyAnalyzer;

impl Default for RubyAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl RubyAnalyzer {
    /// Create a new Ruby analyzer
    pub fn new() -> Self {
        Self
    }

    /// Process definitions from a file result and update the definitions map
    pub fn process_definitions(
        &self,
        file_result: &FileProcessingResult,
        relative_file_path: &str,
        definition_map: &mut HashMap<String, (DefinitionNode, FqnType)>,
        file_definition_relationships: &mut Vec<FileDefinitionRelationship>,
    ) -> Result<(), String> {
        if let Some(definitions) = &file_result.definitions {
            if let Some(defs) = definitions.iter_ruby() {
                for definition in defs {
                    if let Some((location, ruby_fqn)) =
                        self.create_definition_location(definition, relative_file_path)?
                    {
                        let fqn_string = ruby_fqn_to_string(&ruby_fqn);

                        // Check if we already have this definition
                        if let Some((existing_def, _existing_fqn)) =
                            definition_map.get_mut(&fqn_string)
                        {
                            if existing_def.definition_type
                                == DefinitionType::Ruby(definition.definition_type)
                            {
                                // Same type - this is normal in Ruby (method redefinition, module reopening, etc.)
                                existing_def.add_location(location);
                                log::debug!(
                                    "Merged definition '{fqn_string}' from file '{relative_file_path}'"
                                );
                            } else {
                                // Different types - this is a true conflict
                                log::warn!(
                                    "Conflicting definition types for FQN '{}': existing {:?} vs new {:?} in file '{}'",
                                    fqn_string,
                                    existing_def.definition_type,
                                    DefinitionType::Ruby(definition.definition_type),
                                    relative_file_path
                                );
                                // Still add the location for completeness
                                existing_def.add_location(location);
                            }
                        } else {
                            // Create new definition
                            let definition_node = DefinitionNode::new(
                                fqn_string.clone(),
                                definition.name.clone(),
                                DefinitionType::Ruby(definition.definition_type),
                                location,
                            );
                            definition_map.insert(
                                fqn_string.clone(),
                                (definition_node, FqnType::Ruby(ruby_fqn)),
                            );
                        }

                        // Always create file-definition relationship for this specific location
                        // Use relative path to match FileNode primary keys
                        file_definition_relationships.push(FileDefinitionRelationship {
                            file_path: relative_file_path.to_string(),
                            definition_fqn: fqn_string,
                            relationship_type: "FILE_DEFINES".to_string(),
                        });
                    }
                }
            }
        }

        Ok(())
    }

    /// Create a definition location from a definition info
    fn create_definition_location(
        &self,
        definition: &RubyDefinitionInfo,
        file_path: &str,
    ) -> Result<Option<(DefinitionLocation, RubyFqn)>, String> {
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

    /// Create definition-to-definition relationships using definitions map
    pub fn add_definition_relationships(
        &self,
        definition_map: &HashMap<String, (DefinitionNode, FqnType)>,
        definition_relationships: &mut Vec<DefinitionRelationship>,
    ) {
        for (child_fqn_string, (child_def, child_fqn)) in definition_map {
            // Find parent definition by using FQN parts directly
            if let Some(parent_fqn_string) = self.get_parent_fqn_from_parts(child_fqn) {
                if let Some((parent_def, _)) = definition_map.get(&parent_fqn_string) {
                    // Determine relationship type based on parent and child types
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

    /// Extract parent FQN from a RubyFqn by working with parts directly (more efficient)
    fn get_parent_fqn_from_parts(&self, fqn: &FqnType) -> Option<String> {
        match fqn {
            FqnType::Ruby(ruby_fqn) => {
                if ruby_fqn.parts.len() <= 1 {
                    // No parent if FQN has only one part or is empty
                    return None;
                }

                // Take all parts except the last one to create parent FQN
                let parent_parts: Vec<String> = ruby_fqn.parts[..ruby_fqn.parts.len() - 1]
                    .iter()
                    .map(|part| part.node_name.clone())
                    .collect();

                if parent_parts.is_empty() {
                    None
                } else {
                    Some(parent_parts.join("::"))
                }
            }
            _ => None,
        }
    }

    /// Determine the relationship type between parent and child definitions using proper types
    fn get_definition_relationship_type(
        &self,
        parent_type: &DefinitionType,
        child_type: &DefinitionType,
    ) -> Option<String> {
        use RubyDefinitionType::*;

        match (parent_type, child_type) {
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(Class)) => {
                Some("MODULE_TO_CLASS".to_string())
            }
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(Module)) => {
                Some("MODULE_TO_MODULE".to_string())
            }
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(Method)) => {
                Some("MODULE_TO_METHOD".to_string())
            }
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(SingletonMethod)) => {
                Some("MODULE_TO_SINGLETON_METHOD".to_string())
            }
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(Lambda)) => {
                Some("MODULE_TO_LAMBDA".to_string())
            }
            (DefinitionType::Ruby(Module), DefinitionType::Ruby(Proc)) => {
                Some("MODULE_TO_PROC".to_string())
            }
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(Method)) => {
                Some("CLASS_TO_METHOD".to_string())
            }
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(SingletonMethod)) => {
                Some("CLASS_TO_SINGLETON_METHOD".to_string())
            }
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(Class)) => {
                Some("CLASS_TO_CLASS".to_string())
            }
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(Lambda)) => {
                Some("CLASS_TO_LAMBDA".to_string())
            }
            (DefinitionType::Ruby(Class), DefinitionType::Ruby(Proc)) => {
                Some("CLASS_TO_PROC".to_string())
            }
            _ => None, // Unknown or unsupported relationship
        }
    }

    /// Calculate approximate line number from byte position
    fn calculate_line_number(&self, definition: &RubyDefinitionInfo) -> i32 {
        // Use the line number from the match info (1-indexed)
        definition.match_info.range.start.line as i32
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
