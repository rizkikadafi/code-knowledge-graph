use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct ExtractorConfig {
    pub rule: Vec<Rule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rule {
    pub name: String,
    #[serde(rename = "match")]
    pub match_criteria: Match,
    pub create: Create,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Match {
    pub r#type: String,
    pub file_pattern: Option<String>,
    #[serde(default)]
    pub definition_types: Vec<String>,
    pub definition_name_pattern: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Create {
    pub r#type: String,
    pub label: String,
    pub name: Option<String>,
    pub properties: HashMap<String, String>,
    pub relationships: Option<Relationships>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Relationships {
    pub r#type: String,
    pub label: String,
    pub from: String,
    pub to: String,
} 