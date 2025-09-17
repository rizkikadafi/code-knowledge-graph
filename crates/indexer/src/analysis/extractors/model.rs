use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct ExtractorConfig {
    #[serde(default)]
    pub rule: Vec<Rule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rule {
    pub name: String,
    pub description: Option<String>,
    #[serde(rename = "match")]
    pub matcher: RuleMatch,
    pub create: RuleCreate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuleMatch {
    #[serde(rename = "type")]
    pub match_type: String,
    pub file_pattern: Option<String>,
    #[serde(default)]
    pub definition_types: Vec<String>,
    pub definition_name_pattern: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuleCreate {
    #[serde(rename = "type")]
    pub create_type: String,
    pub label: String,
    pub name: Option<String>,
    #[serde(default)]
    pub properties: HashMap<String, String>,
    pub relationships: Option<RuleRelationship>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuleRelationship {
    #[serde(rename = "type")]
    pub relationship_type: String,
    pub label: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub properties: HashMap<String, String>,
}
