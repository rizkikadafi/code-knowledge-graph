use super::{
    DefinitionLocation, DefinitionNode, DefinitionRelationship, FileDefinitionRelationship,
};
use crate::parsing::processor::FileProcessingResult;
use parser_core::{
    parser::{SupportedLanguage, GenericParser, LanguageParser},
    typescript::{
        analyzer::TypeScriptAnalyzer as CoreTypeScriptAnalyzer,
        types::TypeScriptDefinitionInfo,
    },
    rules::{RuleManager, run_rules},
};
use std::collections::HashMap;

// Re-export TypeScriptDefinitionType for use in other modules
pub use parser_core::typescript::types::TypeScriptDefinitionType;

pub struct TypeScriptAnalyzer;

impl Default for TypeScriptAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeScriptAnalyzer {
    pub fn new() -> Self {
        Self
    }

    pub fn process_definitions(
        &self,
        file_result: &FileProcessingResult,
        relative_file_path: &str,
        merged_definitions: &mut HashMap<String, DefinitionNode>,
        file_definition_relationships: &mut Vec<FileDefinitionRelationship>,
    ) -> Result<(), String> {
        if !self.is_typescript_file(file_result) {
            return Ok(());
        }

        let definitions = self.extract_typescript_definitions(file_result)?;

        for definition in definitions {
            let fqn = if let Some(ref fqn) = definition.fqn {
                // Simple FQN to string conversion using node_name field with relative_file_path prefix
                format!("{}::{}", relative_file_path, fqn.parts.iter().map(|p| p.node_name.clone()).collect::<Vec<String>>().join("::"))
            } else {
                format!("{}::{}", relative_file_path, definition.name)
            };

            let location = DefinitionLocation {
                file_path: relative_file_path.to_string(),
                start_byte: definition.match_info.range.byte_offset.0 as i64,
                end_byte: definition.match_info.range.byte_offset.1 as i64,
                line_number: definition.match_info.range.start.line as i32,
            };

            if definition.definition_type == TypeScriptDefinitionType::NamedCallExpression {
                println!("shayon definition id {:?}", definition.name);
            }

            if let Some(existing_def) = merged_definitions.get_mut(&fqn) {
                existing_def.add_location(location);
                log::debug!(
                    "Merged TypeScript definition '{}' from file '{}'",
                    fqn,
                    relative_file_path
                );
            } else {
                let definition_node = DefinitionNode::new_typescript(
                    fqn.clone(),
                    definition.name.clone(),
                    definition.definition_type,
                    location,
                );
                merged_definitions.insert(fqn.clone(), definition_node);
            }

            file_definition_relationships.push(FileDefinitionRelationship {
                file_path: relative_file_path.to_string(),
                definition_fqn: fqn,
                relationship_type: "FILE_DEFINES".to_string(),
            });
        }

        Ok(())
    }

    fn is_typescript_file(&self, file_result: &FileProcessingResult) -> bool {
        matches!(
            file_result.language,
            SupportedLanguage::TypeScript
        )
    }

    fn extract_typescript_definitions(
        &self,
        file_result: &FileProcessingResult,
    ) -> Result<Vec<TypeScriptDefinitionInfo>, String> {
        // Read the file content
        let file_content = std::fs::read_to_string(&file_result.file_path)
            .map_err(|e| format!("Failed to read file {}: {}", file_result.file_path, e))?;

        // Parse the file using the generic parser
        let language = SupportedLanguage::TypeScript;

        let parser = GenericParser::default_for_language(language);
        let parse_result = parser
            .parse(&file_content, Some(&file_result.file_path))
            .map_err(|e| format!("Failed to parse TypeScript file '{}': {}", file_result.file_path, e))?;

        // Run rules to find matches
        let rule_manager = RuleManager::new(language);
        let matches = run_rules(&parse_result.ast, Some(&file_result.file_path), &rule_manager);

        // Use TypeScript analyzer to extract definitions
        let analyzer = CoreTypeScriptAnalyzer::new();
        let analysis_result = analyzer
            .analyze(&matches, &parse_result)
            .map_err(|e| format!("Failed to analyze TypeScript file '{}': {}", file_result.file_path, e))?;

        Ok(analysis_result.definitions)
    }

    pub fn finalize_definitions_and_relationships(
        &self,
        merged_definitions: HashMap<String, DefinitionNode>,
        _definition_relationships: &mut Vec<DefinitionRelationship>,
    ) -> Vec<DefinitionNode> {
        // For now, we don't create TypeScript-specific relationships
        // This could be extended in the future to handle imports, exports, etc.
        merged_definitions.into_values().collect()
    }
} 