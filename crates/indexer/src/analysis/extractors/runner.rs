use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use glob::Pattern as GlobPattern;
use once_cell::sync::Lazy;
use regex::Regex;
use tracing::{info, warn};

use super::model::{ExtractorConfig, Rule, RuleRelationship};
use crate::analysis::types::{
    CustomEndpoint, CustomNode, CustomRelationship, DefinitionNode, GraphData, SourceLocation,
};

static TRANSFORM_TEMPLATE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"\{\{\s*(?P<var>[a-zA-Z0-9_]+)\s*\|\s*transform:\s*'(?P<pattern>[^']*)'\s*->\s*'(?P<replacement>[^']*)'\s*\}\}",
    )
    .expect("Invalid transform regex")
});

/// Cached pattern for reuse
#[derive(Debug, Clone)]
enum CompiledPattern {
    Regex(Regex),
    Glob(GlobPattern),
}

impl CompiledPattern {
    fn matches(&self, candidate: &str) -> bool {
        match self {
            CompiledPattern::Regex(regex) => regex.is_match(candidate),
            CompiledPattern::Glob(pattern) => pattern.matches(candidate),
        }
    }
}

pub struct ExtractorRunner {
    configs: Vec<ExtractorConfig>,
    pattern_cache: HashMap<String, CompiledPattern>,
}

#[derive(Clone)]
struct DefinitionSnapshot {
    name: String,
    fqn: String,
    definition_type: String,
    location: SourceLocation,
}

impl DefinitionSnapshot {
    fn from_definition(definition: &DefinitionNode) -> Self {
        Self {
            name: definition.name.clone(),
            fqn: definition.fqn.clone(),
            definition_type: definition.definition_type.as_str().to_string(),
            location: definition.location.clone(),
        }
    }
}

impl ExtractorRunner {
    pub fn new(repository_path: &Path) -> Self {
        let mut runner = Self {
            configs: Vec::new(),
            pattern_cache: HashMap::new(),
        };

        if let Err(err) = runner.load_extractors(repository_path) {
            warn!(
                "Failed to load extractors from {}: {}",
                repository_path.display(),
                err
            );
        }

        runner
    }

    fn load_extractors(&mut self, repository_path: &Path) -> Result<(), std::io::Error> {
        let mut directories = Vec::new();
        directories.push(repository_path.join(".gitlab/gel"));
        directories.push(repository_path.join("extractors"));

        for dir in directories {
            if !dir.exists() {
                continue;
            }

            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let path = entry.path();
                if path.is_file()
                    && path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext.eq_ignore_ascii_case("toml"))
                        .unwrap_or(false)
                {
                    match fs::read_to_string(&path) {
                        Ok(content) => match toml::from_str::<ExtractorConfig>(&content) {
                            Ok(config) => {
                                info!("Loaded extractor config: {}", path.display());
                                self.configs.push(config);
                            }
                            Err(err) => {
                                warn!(
                                    "Failed to parse extractor config {}: {}",
                                    path.display(),
                                    err
                                );
                            }
                        },
                        Err(err) => {
                            warn!(
                                "Failed to read extractor config {}: {}",
                                path.display(),
                                err
                            );
                        }
                    }
                }
            }
        }

        Ok(())
    }

    fn compile_pattern(&mut self, pattern: &str) -> Option<&CompiledPattern> {
        if !self.pattern_cache.contains_key(pattern) {
            let compiled = if Self::looks_like_glob(pattern) {
                GlobPattern::new(pattern)
                    .map(CompiledPattern::Glob)
                    .map_err(|err| warn!("Invalid glob pattern '{}': {}", pattern, err))
            } else {
                Regex::new(pattern)
                    .map(CompiledPattern::Regex)
                    .map_err(|err| warn!("Invalid regex pattern '{}': {}", pattern, err))
            };

            if let Ok(compiled) = compiled {
                self.pattern_cache.insert(pattern.to_string(), compiled);
            } else {
                return None;
            }
        }

        self.pattern_cache.get(pattern)
    }

    fn looks_like_glob(pattern: &str) -> bool {
        pattern.contains('*') || pattern.contains('?') || pattern.contains('[')
    }

    fn matches_pattern(&mut self, candidate: &str, pattern: &str) -> bool {
        self.compile_pattern(pattern)
            .map(|compiled| compiled.matches(candidate))
            .unwrap_or(false)
    }

    fn matches_name_pattern(&mut self, candidate: &str, pattern: &str) -> bool {
        self.compile_pattern(pattern)
            .map(|compiled| compiled.matches(candidate))
            .unwrap_or(false)
    }

    fn render_template(&mut self, template: &str, definition: &DefinitionSnapshot) -> String {
        let mut result = template.to_string();

        // Simple replacements
        let replacements = [
            ("{{ definition_name }}", definition.name.as_str()),
            ("{{ definition_fqn }}", definition.fqn.as_str()),
            ("{{ definition_type }}", definition.definition_type.as_str()),
            ("{{ file_path }}", definition.location.file_path.as_str()),
        ];

        for (placeholder, value) in replacements {
            result = result.replace(placeholder, value);
        }

        // Handle transform syntax
        result = TRANSFORM_TEMPLATE_RE
            .replace_all(&result, |caps: &regex::Captures| {
                let var = caps.name("var").map(|m| m.as_str()).unwrap_or("");
                let value = match var {
                    "file_path" => definition.location.file_path.as_str(),
                    "definition_name" => definition.name.as_str(),
                    "definition_fqn" => definition.fqn.as_str(),
                    _ => "",
                };

                let pattern = caps.name("pattern").map(|m| m.as_str()).unwrap_or("");
                let replacement = caps.name("replacement").map(|m| m.as_str()).unwrap_or("");

                Regex::new(pattern)
                    .map(|regex| regex.replace(value, replacement).to_string())
                    .unwrap_or_else(|_| value.to_string())
            })
            .to_string();

        result
    }

    fn collect_property_values(
        &mut self,
        properties: &HashMap<String, String>,
        definition: &DefinitionSnapshot,
    ) -> HashMap<String, serde_json::Value> {
        properties
            .iter()
            .map(|(key, value)| {
                (
                    key.clone(),
                    serde_json::Value::String(self.render_template(value, definition)),
                )
            })
            .collect()
    }

    fn execute_relationships(
        &mut self,
        relationship: &RuleRelationship,
        node_key: &str,
        node_label: &str,
        definition: &DefinitionSnapshot,
        graph_data: &mut GraphData,
    ) {
        if relationship.relationship_type != "custom_relationship" {
            warn!(
                "Unsupported relationship type '{}'",
                relationship.relationship_type
            );
            return;
        }

        if relationship.from != "custom_node" || relationship.to != "definition_node" {
            warn!(
                "Unsupported relationship endpoints: from='{}' to='{}'",
                relationship.from, relationship.to
            );
            return;
        }

        let properties = self.collect_property_values(&relationship.properties, definition);

        graph_data.custom_relationships.push(CustomRelationship {
            label: relationship.label.clone(),
            from: CustomEndpoint::CustomNode {
                key: node_key.to_string(),
                label: node_label.to_string(),
            },
            to: CustomEndpoint::Definition {
                file_path: definition.location.file_path.clone(),
                start_byte: definition.location.start_byte,
                end_byte: definition.location.end_byte,
                start_line: definition.location.start_line,
                end_line: definition.location.end_line,
                start_col: definition.location.start_col,
                end_col: definition.location.end_col,
            },
            properties,
        });
    }

    fn execute_definition_rule(
        &mut self,
        rule: &Rule,
        graph_data: &mut GraphData,
        existing_keys: &mut HashSet<String>,
    ) {
        let definition_snapshots: Vec<DefinitionSnapshot> = graph_data
            .definition_nodes
            .iter()
            .map(DefinitionSnapshot::from_definition)
            .collect();

        for snapshot in definition_snapshots {
            if let Some(pattern) = &rule.matcher.file_pattern {
                if !self.matches_pattern(&snapshot.location.file_path, pattern) {
                    continue;
                }
            }

            if !rule.matcher.definition_types.is_empty()
                && !rule
                    .matcher
                    .definition_types
                    .iter()
                    .any(|ty| ty == &snapshot.definition_type)
            {
                continue;
            }

            if let Some(pattern) = &rule.matcher.definition_name_pattern {
                if !self.matches_name_pattern(&snapshot.name, pattern) {
                    continue;
                }
            }
            let node_key = format!(
                "{}::{}::{}",
                rule.create.label, snapshot.location.file_path, snapshot.fqn
            );
            if !existing_keys.insert(node_key.clone()) {
                continue;
            }

            let node_name = if let Some(template) = &rule.create.name {
                self.render_template(template, &snapshot)
            } else {
                snapshot.name.clone()
            };

            let properties = self.collect_property_values(&rule.create.properties, &snapshot);

            graph_data.custom_nodes.push(CustomNode {
                key: node_key.clone(),
                label: rule.create.label.clone(),
                name: node_name,
                properties,
            });

            if let Some(relationship) = &rule.create.relationships {
                self.execute_relationships(
                    relationship,
                    &node_key,
                    &rule.create.label,
                    &snapshot,
                    graph_data,
                );
            }
        }
    }

    fn execute_rule(
        &mut self,
        rule: &Rule,
        graph_data: &mut GraphData,
        existing_keys: &mut HashSet<String>,
    ) {
        match rule.matcher.match_type.as_str() {
            "definition_node" => self.execute_definition_rule(rule, graph_data, existing_keys),
            other => warn!("Unsupported match type '{}', skipping rule", other),
        }
    }

    pub fn run(&mut self, graph_data: &mut GraphData) {
        if self.configs.is_empty() {
            return;
        }

        let mut existing_keys: HashSet<String> = graph_data
            .custom_nodes
            .iter()
            .map(|node| node.key.clone())
            .collect();

        for config in self.configs.clone() {
            for rule in config.rule {
                self.execute_rule(&rule, graph_data, &mut existing_keys);
            }
        }
    }
}
