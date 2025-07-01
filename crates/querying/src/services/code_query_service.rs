use crate::{QueryLibrary, QueryingService};
use anyhow::{Error, Result};

pub struct CodeQueryService {
    query_service: QueryingService,
}

#[derive(Debug, Clone)]
pub struct Neighbour {
    pub name: String,
    pub definition_type: String,
    pub primary_file_path: String,
    pub primary_line_number: String,
    pub relationship_type: String,
    pub neighbor_fqn: String,
    pub neighbor_name: String,
    pub neighbor_definition_type: String,
    pub neighbor_primary_file_path: String,
    pub neighbor_primary_line_number: String,
}

impl CodeQueryService {
    pub fn new(query_service: QueryingService) -> Self {
        Self { query_service }
    }

    pub fn get_neighbours(&self, fqn: &str, limit: usize) -> Result<Vec<Neighbour>, Error> {
        let query = QueryLibrary::get_neighbours_query();

        let mut result = self
            .query_service
            .execute_query(query.query, serde_json::json!({ "fqn": fqn, "limit": limit }))?;

        let mut neighbours = Vec::with_capacity(limit);
        while let Some(row) = result.next() {
            neighbours.push(Neighbour {
                name: row.get_string_value(0)?,
                definition_type: row.get_string_value(1)?,
                primary_file_path: row.get_string_value(2)?,
                primary_line_number: row.get_string_value(3)?,
                relationship_type: row.get_string_value(4)?,
                neighbor_fqn: row.get_string_value(5)?,
                neighbor_name: row.get_string_value(6)?,
                neighbor_definition_type: row.get_string_value(7)?,
                neighbor_primary_file_path: row.get_string_value(8)?,
                neighbor_primary_line_number: row.get_string_value(9)?,
            });
        }

        Ok(neighbours)
    }
}