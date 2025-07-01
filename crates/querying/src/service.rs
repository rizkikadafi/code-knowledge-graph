use anyhow::{Error, Result};
use database::{DatabaseConnection, DatabaseResult};

pub struct QueryingService {
    connection: Box<dyn DatabaseConnection>,
}

impl QueryingService {
    pub fn new(connection: Box<dyn DatabaseConnection>) -> Self {
        Self { connection }
    }

    pub fn execute_query(
        &self,
        query: &str,
        params: serde_json::Value,
    ) -> Result<Box<dyn DatabaseResult>, Error> {
        self.connection.query(query, params)
    }
}
