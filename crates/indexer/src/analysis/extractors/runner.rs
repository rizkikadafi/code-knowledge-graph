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
            info!("No extractors found at {}", extractors_path.display());
            return Ok(());
        }

        info!("Loading extractors from {}", extractors_path.display());

        for entry in fs::read_dir(extractors_path)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("toml") {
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
                    if let Some(ref pattern) = rule.match_criteria.file_pattern {
                        if !self.pattern_cache.contains_key(pattern) {
                            match CompiledPattern::from_str(pattern) {
                                Ok(compiled) => {
                                    log::debug!("Compiled file pattern '{}' as {:?}", pattern, 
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
                    if let Some(ref pattern) = rule.match_criteria.definition_name_pattern {
                        if !self.pattern_cache.contains_key(pattern) {
                            match Regex::new(pattern) {
                                Ok(regex) => {
                                    log::debug!("Compiled definition name pattern '{}' as regex", pattern);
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
        for extractor in &self.extractors {
            for rule in &extractor.rule {
                self.execute_rule(rule, graph_data, node_id_generator);
            }
        }
    }

    fn execute_rule(&self, rule: &super::model::Rule, graph_data: &mut GraphData, node_id_generator: &mut NodeIdGenerator) {
        log::debug!("Executing rule: {}", rule.name);

        match rule.match_criteria.r#type.as_str() {
            "definition_node" => {
                self.execute_definition_node_rule(rule, graph_data, node_id_generator);
            }
            _ => {
                log::warn!("Unknown rule match type: {}", rule.match_criteria.r#type);
            }
        }
    }

    fn execute_definition_node_rule(&self, rule: &super::model::Rule, graph_data: &mut GraphData, node_id_generator: &mut NodeIdGenerator) {
        // Find matching definition nodes by collecting FQNs
        let matching_fqns: Vec<String> = graph_data
            .definition_nodes
            .iter()
            .filter(|def| {
                // Check file pattern if specified
                if let Some(ref pattern) = rule.match_criteria.file_pattern {
                    if let Some(location) = def.primary_location() {
                        if !self.matches_pattern(&location.file_path, pattern) {
                            return false;
                        }
                    } else {
                        return false;
                    }
                }

                // Check definition types if specified
                if !rule.match_criteria.definition_types.is_empty() {
                    let def_type_str = match &def.definition_type {
                        UnifiedDefinitionType::TypeScript(ts_type) => {
                          println!("shayon matched type {:?}", ts_type);

                            format!("{:?}", ts_type)
                              
                        }
                        UnifiedDefinitionType::Ruby(ruby_type) => {
                            format!("{:?}", ruby_type)
                        }
                    };
                    
                    if !rule.match_criteria.definition_types.contains(&def_type_str) {
                        return false;
                    }
                }

                // Check definition name pattern if specified
                if let Some(ref pattern) = rule.match_criteria.definition_name_pattern {
                    if !self.matches_definition_name(&def.name, pattern) {
                        return false;
                    }
                }

                true
            })
            .map(|def| def.fqn.clone())
            .collect();

        // Now create custom nodes and relationships for each matching definition
        for fqn in matching_fqns {
            if let Some(definition) = graph_data.definition_nodes.iter().find(|def| def.fqn == fqn) {
                // Clone the definition to avoid borrow checker issues
                let definition_clone = definition.clone();
                let custom_node_id = self.create_custom_node_from_definition(rule, &definition_clone, graph_data, node_id_generator);
                
                // Create relationship if specified
                if let Some(ref relationships) = rule.create.relationships {
                    self.create_custom_relationship(relationships, custom_node_id, &definition_clone, graph_data, node_id_generator);
                }
            }
        }
    }

    fn create_custom_node_from_definition(&self, rule: &super::model::Rule, definition: &DefinitionNode, graph_data: &mut GraphData, node_id_generator: &mut NodeIdGenerator) -> u32 {
        let mut properties = HashMap::new();

        // Apply property templates
        for (key, template) in &rule.create.properties {
            let value = self.apply_template(template, definition);
            properties.insert(key.clone(), serde_json::Value::String(value));
        }

        // Determine the name to use for the custom node
        let node_name = if let Some(ref name_template) = rule.create.name {
            self.apply_template(name_template, definition)
        } else {
            definition.name.clone()
        };

        // Generate a unique integer ID for the custom node using the name instead of definition.fqn
        let custom_node_id = node_id_generator.get_or_assign_custom_node_id(&format!("{}_{}", rule.create.label, node_name));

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

        log::debug!("Created custom node '{}' with label '{}' and ID {}", node_name, label, custom_node_id);
        
        custom_node_id
    }

    fn create_custom_relationship(&self, relationships: &super::model::Relationships, custom_node_id: u32, definition: &DefinitionNode, graph_data: &mut GraphData, node_id_generator: &mut NodeIdGenerator) {
        // Get the actual database ID for the definition node
        let definition_db_id = match node_id_generator.get_definition_id(&definition.fqn) {
            Some(id) => id,
            None => {
                log::warn!("Could not find database ID for definition FQN: {}", definition.fqn);
                return; // Skip creating the relationship if we can't find the target ID
            }
        };

        let relationship = serde_json::json!({
            "id": format!("{}_{}", relationships.label, custom_node_id),
            "from": custom_node_id,
            "to": definition_db_id,
            "label": relationships.label
        });

        graph_data
            .custom_relationships
            .entry(relationships.label.clone())
            .or_insert_with(Vec::new)
            .push(relationship);

        log::debug!("Created custom relationship '{}' from {} to {} (definition: {})", relationships.label, custom_node_id, definition_db_id, definition.fqn);
    }

    fn apply_template(&self, template: &str, definition: &DefinitionNode) -> String {
        let mut result = template.to_string();

        // Simple template variable replacement
        result = result.replace("{{ definition_name }}", &definition.name);
        
        if let Some(location) = definition.primary_location() {
            result = result.replace("{{ file_path }}", &location.file_path);
            
            // Handle transform operations
            if template.contains("| transform:") {
                result = self.apply_transforms(&result, &location.file_path);
            }
        }

        result
    }

    /// Apply transform operations to template values
    fn apply_transforms(&self, template: &str, file_path: &str) -> String {
        // Parse transform syntax: {{ variable | transform: 'pattern' -> 'replacement' }}
        let transform_regex = Regex::new(r"\{\{\s*file_path\s*\|\s*transform:\s*'([^']+)'\s*->\s*'([^']+)'\s*\}\}").unwrap();
        
        transform_regex.replace_all(template, |caps: &regex::Captures| {
            let pattern = &caps[1];
            let replacement = &caps[2];
            
            match Regex::new(pattern) {
                Ok(regex) => regex.replace(file_path, replacement).to_string(),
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
            return match compiled_pattern {
                CompiledPattern::Regex(regex) => regex.is_match(definition_name),
                CompiledPattern::Glob(glob) => glob.matches(definition_name),
            };
        }

        // Fallback: compile pattern on-the-fly
        log::debug!("Definition name pattern '{}' not in cache, compiling on-the-fly", pattern);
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
            return compiled_pattern.matches(file_path);
        }

        // Fallback: compile pattern on-the-fly (less efficient)
        log::debug!("Pattern '{}' not in cache, compiling on-the-fly", pattern);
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