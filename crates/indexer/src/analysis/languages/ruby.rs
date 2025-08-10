use crate::analysis::types::{
    DefinitionCallRelationship, DefinitionLocation, DefinitionNode, DefinitionRelationship, DefinitionType,
    FileDefinitionRelationship, FqnType,
};
use crate::parsing::processor::FileProcessingResult;
use database::graph::RelationshipType;
use parser_core::ruby::{
    definitions::RubyDefinitionInfo,
    fqn::ruby_fqn_to_string,
    references::RubyReferenceInfo,
    types::{RubyDefinitionType, RubyFqn},
};
use parser_core::references::{ReferenceTarget, TargetResolution};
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
        definition_map: &mut HashMap<(String, String), (DefinitionNode, FqnType)>,
        file_definition_relationships: &mut Vec<FileDefinitionRelationship>,
    ) -> Result<(), String> {
        if let Some(defs) = file_result.definitions.iter_ruby() {
            for definition in defs {
                if definition.definition_type == RubyDefinitionType::Module {
                    // Modules are not strictly valid definitions per phase 1, so we skip them for now.
                    // TODO: However, we should handle module call definitions eventually.
                    continue;
                }

                if let Some((location, ruby_fqn)) =
                    self.create_definition_location(definition, relative_file_path)?
                {
                    let fqn_string = ruby_fqn_to_string(&ruby_fqn);

                    // Create new definition
                    let definition_node = DefinitionNode::new(
                        fqn_string.clone(),
                        definition.name.clone(),
                        DefinitionType::Ruby(definition.definition_type),
                        location.clone(),
                    );
                    definition_map.insert(
                        (fqn_string.clone(), relative_file_path.to_string()),
                        (definition_node, FqnType::Ruby(ruby_fqn)),
                    );

                    // Always create file-definition relationship for this specific location
                    file_definition_relationships.push(FileDefinitionRelationship {
                        file_path: relative_file_path.to_string(),
                        definition_fqn: fqn_string,
                        relationship_type: RelationshipType::FileDefines,
                        definition_location: location.clone(),
                    });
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
        let location = DefinitionLocation {
            file_path: file_path.to_string(),
            start_byte: definition.range.byte_offset.0 as i64,
            end_byte: definition.range.byte_offset.1 as i64,
            start_line: definition.range.start.line as i32,
            end_line: definition.range.end.line as i32,
            start_col: definition.range.start.column as i32,
            end_col: definition.range.end.column as i32,
        };

        Ok(Some((location, definition.fqn.clone())))
    }

    /// Create definition-to-definition relationships using definitions map
    pub fn add_definition_relationships(
        &self,
        definition_map: &HashMap<(String, String), (DefinitionNode, FqnType)>,
        definition_relationships: &mut Vec<DefinitionRelationship>,
    ) {
        for ((child_fqn_string, child_file_path), (child_def, child_fqn)) in definition_map {
            // Find parent definition by using FQN parts directly
            if let Some(parent_fqn_string) = self.get_parent_fqn_from_parts(child_fqn)
                && let Some((parent_def, _)) =
                    definition_map.get(&(parent_fqn_string.clone(), child_file_path.clone()))
            {
                // Determine relationship type based on parent and child types
                if let Some(relationship_type) = self.get_definition_relationship_type(
                    &parent_def.definition_type,
                    &child_def.definition_type,
                ) {
                    definition_relationships.push(DefinitionRelationship {
                        from_file_path: parent_def.location.file_path.clone(),
                        to_file_path: child_def.location.file_path.clone(),
                        from_definition_fqn: parent_fqn_string,
                        to_definition_fqn: child_fqn_string.clone(),
                        from_location: parent_def.location.clone(),
                        to_location: child_def.location.clone(),
                        relationship_type,
                    });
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
    ) -> Option<RelationshipType> {
        use RubyDefinitionType::*;

        match (parent_type, child_type) {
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

    /// Process references from a file result and create call relationships
    pub fn process_references(
        &self,
        file_result: &FileProcessingResult,
        relative_file_path: &str,
        definition_map: &HashMap<(String, String), (DefinitionNode, FqnType)>,
        definition_call_relationships: &mut Vec<DefinitionCallRelationship>,
    ) -> Result<(), String> {
        let Some(refs) = &file_result.references else {
            return Ok(());
        };

        let Some(ruby_refs) = refs.iter_ruby() else {
            return Ok(());
        };

        for reference in ruby_refs {
            if let Some(call_relationship) = self.create_call_relationship(
                reference,
                relative_file_path,
                definition_map,
            )? {
                definition_call_relationships.push(call_relationship);
            }
        }

        Ok(())
    }

    /// Create a call relationship from a resolved reference (optimized for performance)
    fn create_call_relationship(
        &self,
        reference: &RubyReferenceInfo,
        file_path: &str,
        definition_map: &HashMap<(String, String), (DefinitionNode, FqnType)>,
    ) -> Result<Option<DefinitionCallRelationship>, String> {
        // Fast path: only process clearly resolved references to avoid expensive lookups
        let target_fqn = match &reference.target {
            ReferenceTarget::Resolved(TargetResolution::Definition(def)) => {
                ruby_fqn_to_string(&def.fqn)
            }
            ReferenceTarget::Ambiguous(targets) => {
                // For ambiguous references, take the first definition (simple heuristic)
                if let Some(TargetResolution::Definition(def)) = targets.first() {
                    ruby_fqn_to_string(&def.fqn)
                } else {
                    return Ok(None); // Skip partial resolutions for performance
                }
            }
            _ => return Ok(None), // Skip unresolved and partial references for speed
        };

        // Fast exact lookup first
        let target_def = definition_map
            .values()
            .find(|(def_node, _)| def_node.fqn == target_fqn);

        let Some((target_def_node, _)) = target_def else {
            // Fast fallback: try simple method name matching only if exact match fails
            return self.try_simple_method_match(&target_fqn, definition_map, reference, file_path);
        };

        // Find the calling definition by looking for the definition that contains this reference location
        let calling_def = self.find_calling_definition(&reference.range, definition_map)?;

        let Some((calling_def_node, _)) = calling_def else {
            return Ok(None); // Could not determine calling definition
        };

        // Create call location from reference range
        let call_location = DefinitionLocation {
            file_path: file_path.to_string(),
            start_byte: reference.range.byte_offset.0 as i64,
            end_byte: reference.range.byte_offset.1 as i64,
            start_line: reference.range.start.line as i32,
            end_line: reference.range.end.line as i32,
            start_col: reference.range.start.column as i32,
            end_col: reference.range.end.column as i32,
        };

        Ok(Some(DefinitionCallRelationship {
            from_file_path: calling_def_node.location.file_path.clone(),
            from_definition_fqn: calling_def_node.fqn.clone(),
            from_definition_location: calling_def_node.location.clone(),
            to_file_path: target_def_node.location.file_path.clone(),
            to_definition_fqn: target_def_node.fqn.clone(),
            to_definition_location: target_def_node.location.clone(),
            call_location,
            call_name: reference.name.clone(),
            relationship_type: RelationshipType::Calls,
        }))
    }

    /// Find the definition that contains the given reference location
    fn find_calling_definition(
        &self,
        reference_range: &parser_core::utils::Range,
        definition_map: &HashMap<(String, String), (DefinitionNode, FqnType)>,
    ) -> Result<Option<(DefinitionNode, FqnType)>, String> {
        // Find the definition whose range contains the reference range
        for (def_node, fqn_type) in definition_map.values() {
            let def_range = &def_node.location;
            
            // Check if reference is within this definition's range
            if reference_range.start.line >= def_range.start_line as usize
                && reference_range.end.line <= def_range.end_line as usize
                && reference_range.byte_offset.0 >= def_range.start_byte as usize
                && reference_range.byte_offset.1 <= def_range.end_byte as usize
            {
                return Ok(Some((def_node.clone(), fqn_type.clone())));
            }
        }

        Ok(None)
    }

    /// Fast fallback method matching for cross-file resolution (performance optimized)
    fn try_simple_method_match(
        &self,
        target_fqn: &str,
        definition_map: &HashMap<(String, String), (DefinitionNode, FqnType)>,
        reference: &RubyReferenceInfo,
        file_path: &str,
    ) -> Result<Option<DefinitionCallRelationship>, String> {
        // Extract just the method name for simple matching
        let method_name = target_fqn.split("::").last().unwrap_or(target_fqn);
        
        // Look for any definition with matching method name (simple heuristic)
        for (def_node, _) in definition_map.values() {
            if def_node.fqn.ends_with(method_name) {
                // Found a potential match - create the relationship
                let calling_def = self.find_calling_definition(&reference.range, definition_map)?;
                
                if let Some((calling_def_node, _)) = calling_def {
                    let call_location = DefinitionLocation {
                        file_path: file_path.to_string(),
                        start_byte: reference.range.byte_offset.0 as i64,
                        end_byte: reference.range.byte_offset.1 as i64,
                        start_line: reference.range.start.line as i32,
                        end_line: reference.range.end.line as i32,
                        start_col: reference.range.start.column as i32,
                        end_col: reference.range.end.column as i32,
                    };

                    return Ok(Some(DefinitionCallRelationship {
                        from_file_path: calling_def_node.location.file_path.clone(),
                        from_definition_fqn: calling_def_node.fqn.clone(),
                        from_definition_location: calling_def_node.location.clone(),
                        to_file_path: def_node.location.file_path.clone(),
                        to_definition_fqn: def_node.fqn.clone(),
                        to_definition_location: def_node.location.clone(),
                        call_location,
                        call_name: reference.name.clone(),
                        relationship_type: RelationshipType::Calls,
                    }));
                }
                break; // Only try the first match for performance
            }
        }
        
        Ok(None)
    }
}
