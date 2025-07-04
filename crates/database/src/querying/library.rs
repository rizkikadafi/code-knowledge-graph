use serde_json::Value;
use std::collections::HashMap;

pub struct QueryLibrary;

#[derive(Debug, Clone)]
pub struct Query {
    pub name: &'static str,
    pub slug: &'static str,
    pub description: &'static str,
    pub query: &'static str,
    pub parameters: HashMap<&'static str, QueryParameter>,
}

#[derive(Debug, Clone)]
pub struct QueryParameter {
    pub name: &'static str,
    pub description: &'static str,
    pub required: bool,
    pub kind: QueryParameterKind,
    pub default: Option<Value>,
}

#[derive(Debug, Clone)]
pub enum QueryParameterKind {
    String,
    Int,
    Float,
    Boolean,
}

impl QueryLibrary {
    pub fn get_definition_neighbours_query() -> Query {
        Query {
            name: "list_neighbours",
            slug: "List Neighbours",
            description: "Get all neighbouring definitions for any given definition.",
            query: r#"
                MATCH (n:DefinitionNode)-[r]-(neighbor)
                WHERE n.fqn = $fqn
                RETURN
                    neighbor.fqn as neighbor_fqn,
                    r.type as relationship_type,
                    neighbor.name as neighbor_name,
                    neighbor.definition_type as neighbor_type,
                    neighbor.primary_file_path as neighbor_file,
                    neighbor.primary_line_number as neighbor_line
                LIMIT $limit
            "#,
            parameters: HashMap::from([
                (
                    "fqn",
                    QueryParameter {
                        name: "fqn",
                        description: "The FQN of the definition to get neighbours for.",
                        required: true,
                        kind: QueryParameterKind::String,
                        default: None,
                    },
                ),
                (
                    "limit",
                    QueryParameter {
                        name: "limit",
                        description: "The maximum number of neighbours to return.",
                        required: false,
                        kind: QueryParameterKind::Int,
                        default: Some(Value::Number(100.into())),
                    },
                ),
            ]),
        }
    }

    pub fn get_file_definitions_query() -> Query {
        Query {
            name: "list_file_definitions",
            slug: "List File Definitions",
            description: "List all definitions inside a specific file.",
            query: r#"
                MATCH (file:FileNode)-[r:FILE_RELATIONSHIPS]->(definition:DefinitionNode)
                WHERE file.path = $file_path OR file.absolute_path = $file_path
                RETURN
                    definition.fqn as definition_fqn,
                    definition.name as definition_name,
                    definition.definition_type as definition_type,
                    definition.primary_line_number as line_number,
                    definition.primary_file_path as file_path
                ORDER BY definition.primary_line_number
                LIMIT $limit
            "#,
            parameters: HashMap::from([
                (
                    "file_path",
                    QueryParameter {
                        name: "file_path",
                        description: "The path of the file to get definitions for.",
                        required: true,
                        kind: QueryParameterKind::String,
                        default: None,
                    },
                ),
                (
                    "limit",
                    QueryParameter {
                        name: "limit",
                        description: "The maximum number of definitions to return.",
                        required: false,
                        kind: QueryParameterKind::Int,
                        default: Some(Value::Number(100.into())),
                    },
                ),
            ]),
        }
    }

    pub fn get_list_matches_query() -> Query {
        Query {
            name: "list_matches",
            slug: "List Matches",
            description: "Get all definitions with FQNs that contain the provided string (case insensitive).",
            query: r#"
                MATCH (n:DefinitionNode)
                WHERE toLower(n.fqn) CONTAINS toLower($search_string)
                RETURN
                    n.fqn as fqn,
                    n.name as name,
                    n.definition_type as definition_type,
                    n.primary_file_path as file_path,
                    n.primary_line_number as line_number
                ORDER BY n.fqn
                LIMIT $limit
            "#,
            parameters: HashMap::from([
                (
                    "search_string",
                    QueryParameter {
                        name: "search_string",
                        description: "The string to search for within FQNs (case insensitive).",
                        required: true,
                        kind: QueryParameterKind::String,
                        default: None,
                    },
                ),
                (
                    "limit",
                    QueryParameter {
                        name: "limit",
                        description: "The maximum number of matches to return.",
                        required: false,
                        kind: QueryParameterKind::Int,
                        default: Some(Value::Number(100.into())),
                    },
                ),
            ]),
        }
    }

    pub fn all_queries() -> Vec<Query> {
        vec![
            Self::get_definition_neighbours_query(),
            Self::get_file_definitions_query(),
            Self::get_list_matches_query(),
        ]
    }
}
