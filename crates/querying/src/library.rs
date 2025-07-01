pub struct QueryLibrary;

#[derive(Debug, Clone)]
pub struct Query {
    pub name: String,
    pub slug: String,
    pub description: String,
    pub query: &'static str,
    pub parameters: serde_json::Value,
}

impl QueryLibrary {
    pub fn get_neighbours_query() -> Query {
        Query {
            name: "Get Neighbours".to_string(),
            slug: "get_neighbours".to_string(),
            description: "Get all neighbours of a definition".to_string(),
            query: r#"
                MATCH (target:DefinitionNode {fqn: $fqn})
                MATCH (target)-[r]-(neighbor)
                RETURN neighbor.fqn, type(r) as relationship_type, r.type as relationship_subtype
            "#,
            parameters: serde_json::json!({
                "fqn": {
                    "type": "string",
                    "description": "The FQN of the definition to get neighbours for"
                }
            }),
        }
    }

    pub fn all_queries() -> Vec<Query> {
        vec![Self::get_neighbours_query()]
    }
}
