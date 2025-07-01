use anyhow::{Error, Result};
use crate::{QueryingService, QueryLibrary};

pub struct CodeQueryService {
    queryService: QueryingService,
}

pub struct Neighbour {
    fqn: String,
    relationship_type: String,
    relationship_subtype: String,
}

impl CodeQueryService {
    pub fn new(queryService: QueryingService) -> Self {
        Self { queryService }
    }

    pub fn get_neighbours(&self, fqn: &str) -> Result<Vec<Neighbour>, Error> {
        let query = QueryLibrary::get_neighbours_query();
        let mut result = self.queryService.execute_query(&query.query, serde_json::json!({ "fqn": fqn }))?;
        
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