use std::{collections::HashMap, fs, path::Path};
use log::info;
use regex::Regex;
use glob::Pattern as GlobPattern;

use super::model::ExtractorConfig;
use crate::analysis::{GraphData, DefinitionNode, UnifiedDefinitionType};
use crate::database::utils::NodeIdGenerator;

/// Compiled pattern for efficient reuse
#[derive(Debug, Clone)]
enum CompiledPattern {
    Regex(Regex),
    Glob(GlobPattern),
}

impl CompiledPattern {
    /// Create a compiled pattern from a string
    fn from_str(pattern: &str) -> Result<Self, String> {
        // Try to detect if this is a glob pattern vs regex pattern
        if Self::looks_like_glob(pattern) {
            GlobPattern::new(pattern)
                .map(CompiledPattern::Glob)
                .map_err(|e| format!("Invalid glob pattern '{}': {}", pattern, e))
        } else {
            Regex::new(pattern)
                .map(CompiledPattern::Regex)
                .map_err(|e| format!("Invalid regex pattern '{}': {}", pattern, e))
        }
    }

    /// Check if a pattern looks like a glob pattern
    fn looks_like_glob(pattern: &str) -> bool {
        // If it contains regex-specific syntax, treat as regex
        if pattern.starts_with('^') || pattern.ends_with('$') || 
           pattern.contains("\\d") || pattern.contains("\\w") || pattern.contains("\\s") ||
           pattern.contains("\\.") || // Escaped dots are regex-specific
           (pattern.contains('(') && pattern.contains('|') && pattern.contains(')')) || // Alternation groups
           pattern.contains(".*") || pattern.contains(".+") // Regex quantifiers
        {
            return false;
        }
        
        // If it contains glob-specific syntax, treat as glob
        pattern.contains('*') || pattern.contains('?') || pattern.contains('[') || pattern.contains('{')
    }

    /// Test if a file path matches this pattern
    fn matches(&self, file_path: &str) -> bool {
        match self {
            CompiledPattern::Regex(regex) => regex.is_match(file_path),
            CompiledPattern::Glob(glob) => glob.matches(file_path),
        }
    }
}

pub struct ExtractorRunner {
    extractors: Vec<ExtractorConfig>,
    /// Cache of compiled patterns for performance
    pattern_cache: HashMap<String, CompiledPattern>,
}

impl ExtractorRunner {
    pub fn new() -> Self {
        Self {
            extractors: Vec::new(),
            pattern_cache: HashMap::new(),
        }
    }

    pub fn load_extractors(&mut self, project_path: &Path) -> Result<(), std::io::Error> {
        let extractors_path = project_path.join(".gitlab/gel");
        if !extractors_path.exists() {
            log::info!("No extractors found at {}", extractors_path.display());
            return Ok(());
        }

        log::info!("Loading extractors from {}", extractors_path.display());

        for entry in fs::read_dir(extractors_path)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("toml") {
                log::info!("Found TOML file: {}", path.display());
                let content = fs::read_to_string(&path)?;
                let config: ExtractorConfig =
                    toml::from_str(&content).map_err(|e| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            format!("Failed to parse TOML extractor {}: {}", path.display(), e),
                        )
                    })?;
                
                // Pre-compile patterns for this extractor
                for rule in &config.rule {
                    // File patterns
                    if let Some(ref pattern) = rule.r#match.file_pattern {
                        if !self.pattern_cache.contains_key(pattern) {
                            log::info!("Compiling file pattern: {}", pattern);
                            match CompiledPattern::from_str(pattern) {
                                Ok(compiled) => {
                                    log::info!("Compiled file pattern '{}' as {:?}", pattern, 
                                        match compiled { 
                                            CompiledPattern::Regex(_) => "regex",
                                            CompiledPattern::Glob(_) => "glob"
                                        });
                                    self.pattern_cache.insert(pattern.clone(), compiled);
                                }
                                Err(e) => {
                                    log::warn!("Failed to compile file pattern '{}': {}", pattern, e);
                                }
                            }
                        }
                    }
                    
                    // Definition name patterns
                    if let Some(ref pattern) = rule.r#match.definition_name_pattern {
                        if !self.pattern_cache.contains_key(pattern) {
                            log::info!("Compiling definition name pattern: {}", pattern);
                            match Regex::new(pattern) {
                                Ok(regex) => {
                                    log::info!("Compiled definition name pattern '{}' as regex", pattern);
                                    self.pattern_cache.insert(pattern.clone(), CompiledPattern::Regex(regex));
                                }
                                Err(e) => {
                                    log::warn!("Failed to compile definition name pattern '{}': {}", pattern, e);
                                }
                            }
                        }
                    }
                }
                
                self.extractors.push(config);
                log::info!("Loaded extractor from {}", path.display());
            }
        }

        Ok(())
    }

    pub fn run(&self, graph_data: &mut GraphData, node_id_generator: &mut NodeIdGenerator) {
        for (extractor_idx, extractor) in self.extractors.iter().enumerate() {
            log::info!("Running extractor at index {}", extractor_idx);
            for rule in &extractor.rule {
                log::info!("Running rule: {}", rule.name);
                self.execute_rule(rule, graph_data, node_id_generator);
            }
        }
    }

    fn execute_rule(&self, rule: &super::model::Rule, graph_data: &mut GraphData, node_id_generator: &mut NodeIdGenerator) {
        log::info!("Executing rule: {}", rule.name);

        match rule.r#match.r#type.as_str() {
            "definition_node" => {
                log::info!("Rule match type is 'definition_node'");
                self.execute_definition_node_rule(rule, graph_data, node_id_generator);
            }
            _ => {
                log::warn!("Unknown rule match type: {}", rule.r#match.r#type);
            }
        }
    }

    fn execute_definition_node_rule(&self, rule: &super::model::Rule, graph_data: &mut GraphData, node_id_generator: &mut NodeIdGenerator) {
        // Collect all matching definitions first to avoid borrow checker issues
        let matching_definitions: Vec<DefinitionNode> = graph_data
            .definition_nodes
            .iter()
            .filter(|def| {
                // Check file pattern if specified
                if let Some(ref pattern) = rule.r#match.file_pattern {
                    println!("shayon checking file pattern {:?}", pattern);
                    if let Some(location) = def.primary_location() {
                        let matches = self.matches_pattern(&location.file_path, pattern);
                        log::info!("Checking file pattern: '{}' against '{}' => {}", pattern, location.file_path, matches);
                        if !matches {
                            println!("shayon did not match file pattern {:?}", pattern);
                            return false;
                        }
                    } else {
                        log::info!("Definition {:?} has no primary location, skipping file pattern check", def);
                        return false;
                    }
                }

                // Check definition types if specified
                if !rule.r#match.definition_types.is_empty() {
                    let def_type_str = match &def.definition_type {
                        UnifiedDefinitionType::TypeScript(ts_type) => {
                            match ts_type {
                                crate::analysis::TypeScriptDefinitionTypeWrapper::Function => "Function",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::Class => "Class",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::Interface => "Interface",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::Type => "Type",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::Enum => "Enum",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::Namespace => "Namespace",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::Method => "Method",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::NamedArrowFunction => "NamedArrowFunction",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::NamedFunctionExpression => "NamedFunctionExpression",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::NamedGeneratorFunctionExpression => "NamedGeneratorFunctionExpression",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::NamedClassExpression => "NamedClassExpression",
                                crate::analysis::TypeScriptDefinitionTypeWrapper::NamedCallExpression => "NamedCallExpression",
                            }.to_string()
                        }
                        UnifiedDefinitionType::Ruby(ruby_type) => {
                            format!("{:?}", ruby_type)
                        }
                    };
                    let contains = rule.r#match.definition_types.contains(&def_type_str);
                    log::info!("Checking definition type: '{}' in {:?} => {}", def_type_str, rule.r#match.definition_types, contains);
                    if !contains {
                        return false;
                    }
                }

                // Check definition name pattern if specified
                if let Some(ref pattern) = rule.r#match.definition_name_pattern {
                    println!("shayon checking definition name pattern {:?}", def.name);
                    let matches = self.matches_definition_name(&def.name, pattern);
                    log::info!("Checking definition name pattern: '{}' against '{}' => {}", pattern, def.name, matches);
                    if !matches {
                        return false;
                    }
                }
                
                println!("shayon matched definition {:?}", def);

                true
            })
            .cloned()
            .collect();

        log::info!("Found {} matching definitions for rule '{}'.", matching_definitions.len(), rule.name);

        // Now create custom nodes and relationships for each matching definition
        for definition in matching_definitions {
            log::info!("Creating custom node and relationship for definition: {:?}", definition);
            let custom_node_id = self.create_custom_node_from_definition(rule, &definition, graph_data, node_id_generator);
            
            // Create relationship if specified
            if let Some(ref relationships) = rule.create.relationships {
                log::info!("Creating custom relationship for node id {} and definition {:?}", custom_node_id, definition);
                self.create_custom_relationship(relationships, custom_node_id, &definition, graph_data, node_id_generator);
            } else {
                log::info!("No relationships specified for rule '{}', skipping relationship creation.", rule.name);
            }
        }
    }

    fn create_custom_node_from_definition(&self, rule: &super::model::Rule, definition: &DefinitionNode, graph_data: &mut GraphData, node_id_generator: &mut NodeIdGenerator) -> u32 {
        println!("shayon creating custom node from definition {:?}", definition);
        log::info!("Creating custom node from definition: {:?}", definition);
        let mut properties = HashMap::new();

        // Apply property templates
        for (key, template) in &rule.create.properties {
            let value = self.apply_template(template, definition);
            log::info!("Applying property template: key='{}', template='{}', value='{}'", key, template, value);
            properties.insert(key.clone(), serde_json::Value::String(value));
        }

        // Determine the name to use for the custom node
        let node_name = if let Some(ref name_template) = rule.create.name {
            let name = self.apply_template(name_template, definition);
            log::info!("Applying name template: template='{}', result='{}'", name_template, name);
            name
        } else {
            log::info!("No name template specified, using definition name: {}", definition.name);
            definition.name.clone()
        };

        // Generate a unique integer ID for the custom node using the definition's FQN to ensure uniqueness
        let custom_node_id = node_id_generator.get_or_assign_custom_node_id(&format!("{}_{}", rule.create.label, definition.fqn));

        // Create the custom node
        let custom_node = serde_json::json!({
            "id": custom_node_id,
            "name": node_name,
            "definition_type": definition.definition_type.to_string(),
            "properties": properties
        });

        // Add to custom nodes
        let label = &rule.create.label;
        graph_data
            .custom_nodes
            .entry(label.clone())
            .or_insert_with(Vec::new)
            .push(custom_node);

        log::info!("Created custom node '{}' with label '{}' and ID {}", node_name, label, custom_node_id);
        
        custom_node_id
    }

    fn create_custom_relationship(&self, relationships: &super::model::Relationships, custom_node_id: u32, definition: &DefinitionNode, graph_data: &mut GraphData, node_id_generator: &mut NodeIdGenerator) {
        println!("shayon creating custom relationship from definition {:?}", definition);
        log::info!("Creating custom relationship from definition: {:?}", definition);
        // Get the target ID based on the relationship type
        let target_id = match relationships.to.as_str() {
            "definition_node" => {
                log::info!("Relationship target is 'definition_node', looking up definition FQN: {}", definition.fqn);
                match node_id_generator.get_definition_id(&definition.fqn) {
                    Some(id) => id,
                    None => {
                        log::warn!("Could not find database ID for definition FQN: {}", definition.fqn);
                        return;
                    }
                }
            }
            "file_node" => {
                if let Some(location) = definition.primary_location() {
                    log::info!("Relationship target is 'file_node', looking up file path: {}", location.file_path);
                    match node_id_generator.get_file_id(&location.file_path) {
                        Some(id) => id,
                        None => {
                            log::warn!("Could not find database ID for file path: {}", location.file_path);
                            return;
                        }
                    }
                } else {
                    log::warn!("Definition has no primary location for file relationship");
                    return;
                }
            }
            _ => {
                log::warn!("Unknown relationship target type: {}", relationships.to);
                return;
            }
        };

        let relationship = serde_json::json!({
            "id": format!("{}_{}", relationships.label, custom_node_id),
            "from": custom_node_id,
            "to": target_id,
            "label": relationships.label
        });

        graph_data
            .custom_relationships
            .entry(relationships.label.clone())
            .or_insert_with(Vec::new)
            .push(relationship);

        log::info!("Created custom relationship '{}' from {} to {} (target: {})", relationships.label, custom_node_id, target_id, relationships.to);
    }

    fn apply_template(&self, template: &str, definition: &DefinitionNode) -> String {
        let mut result = template.to_string();

        // Simple template variable replacement
        result = result.replace("{{ definition_name }}", &definition.name);
        log::info!("Template after replacing definition_name: {}", result);
        
        if let Some(location) = definition.primary_location() {
            result = result.replace("{{ file_path }}", &location.file_path);
            log::info!("Template after replacing file_path: {}", result);
            
            // Handle transform operations
            if template.contains("| transform:") {
                log::info!("Template contains transform operation: {}", template);
                result = self.apply_transforms(&result, &location.file_path);
                log::info!("Template after applying transforms: {}", result);
            }
        }

        result
    }

    /// Apply transform operations to template values
    fn apply_transforms(&self, template: &str, file_path: &str) -> String {
        // Parse transform syntax: {{ variable | transform: 'pattern' -> 'replacement' }}
        let transform_regex = Regex::new(r"\{\{\s*file_path\s*\|\s*transform:\s*'([^']+)'\s*->\s*'([^']+)'\s*\}\}").unwrap();
        log::info!("Applying transforms with regex: {} on template: {}", transform_regex, template);
        
        transform_regex.replace_all(template, |caps: &regex::Captures| {
            let pattern = &caps[1];
            let replacement = &caps[2];
            
            match Regex::new(pattern) {
                Ok(regex) => {
                    let replaced = regex.replace(file_path, replacement).to_string();
                    log::info!("Transform regex '{}' applied to '{}' => '{}'", pattern, file_path, replaced);
                    replaced
                }
                Err(e) => {
                    log::warn!("Invalid transform regex pattern '{}': {}", pattern, e);
                    file_path.to_string()
                }
            }
        }).to_string()
    }

    /// Check if a definition name matches a pattern
    fn matches_definition_name(&self, definition_name: &str, pattern: &str) -> bool {
        // Try to use cached compiled pattern first
        if let Some(compiled_pattern) = self.pattern_cache.get(pattern) {
            log::info!("Using cached compiled pattern for definition name: {}", pattern);
            return match compiled_pattern {
                CompiledPattern::Regex(regex) => regex.is_match(definition_name),
                CompiledPattern::Glob(glob) => glob.matches(definition_name),
            };
        }

        // Fallback: compile pattern on-the-fly
        log::info!("Definition name pattern '{}' not in cache, compiling on-the-fly", pattern);
        match Regex::new(pattern) {
            Ok(regex) => regex.is_match(definition_name),
            Err(e) => {
                log::warn!("Failed to compile definition name pattern '{}': {}. Using fallback matching.", pattern, e);
                // Simple fallback - check if pattern matches definition name
                definition_name == pattern
            }
        }
    }

    /// Enhanced pattern matching using compiled regex/glob patterns
    fn matches_pattern(&self, file_path: &str, pattern: &str) -> bool {
        // Try to use cached compiled pattern first
        if let Some(compiled_pattern) = self.pattern_cache.get(pattern) {
            log::info!("Using cached compiled pattern for file pattern: {}", pattern);
            return compiled_pattern.matches(file_path);
        }

        // Fallback: compile pattern on-the-fly (less efficient)
        log::info!("Pattern '{}' not in cache, compiling on-the-fly", pattern);
        match CompiledPattern::from_str(pattern) {
            Ok(compiled) => compiled.matches(file_path),
            Err(e) => {
                log::warn!("Failed to compile pattern '{}': {}. Using fallback matching.", pattern, e);
                // Simple fallback - check if pattern is contained in file path
                file_path.contains(pattern)
            }
        }
    }
}