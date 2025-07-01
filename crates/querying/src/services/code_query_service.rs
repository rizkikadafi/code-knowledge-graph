use crate::{QueryLibrary, QueryingService};
use anyhow::{Error, Result};

pub struct CodeQueryService {
    query_service: QueryingService,
}

pub struct Neighbour {
    fqn: String,
    relationship_type: String,
    relationship_subtype: String,
}

impl CodeQueryService {
    pub fn new(query_service: QueryingService) -> Self {
        Self { query_service }
    }

    pub fn get_neighbours(&self, fqn: &str) -> Result<Vec<Neighbour>, Error> {
        let query = QueryLibrary::get_neighbours_query();
        let mut result = self
            .query_service
            .execute_query(query.query, serde_json::json!({ "fqn": fqn }))?;

        let mut neighbours = Vec::new();
        while let Some(row) = result.next() {
            neighbours.push(Neighbour {
                fqn: row.get_string_value(0)?,
                relationship_type: row.get_string_value(1)?,
                relationship_subtype: row.get_string_value(2)?,
            });
        }

        Ok(neighbours)
    }
}
