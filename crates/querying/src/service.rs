use anyhow::{Error, Result};
use database::{DatabaseConnection, DatabaseResult, DatabaseRow};
use serde_json::Map;

pub struct QueryingService {
    connection: Box<dyn DatabaseConnection>,
}

impl QueryingService {
    pub fn new(connection: Box<dyn DatabaseConnection>) -> Self {
        Self { connection }
    }

    pub fn execute_query(
        &self,
        database_path: &str,
        query: &str,
        params: Map<String, serde_json::Value>,
    ) -> Result<Box<dyn DatabaseResult>, Error> {
        self.connection.query(database_path, query, params)
    }

    pub fn execute_query_json(
        &self,
        database_path: &str,
        query: &str,
        params: Map<String, serde_json::Value>,
    ) -> Result<serde_json::Value, Error> {
        let mut result = self.execute_query(database_path, query, params)?;
        let mut rows = Vec::new();
        
        while let Some(row) = result.next() {
            let json = self.to_json_value(row.as_ref());

            if json.is_err() {
                break;
            }

            rows.push(json.unwrap());
        }

        Ok(serde_json::json!(rows))
    }

    fn to_json_value(&self, row: &dyn DatabaseRow) -> Result<serde_json::Value, Error> {
        let mut json = serde_json::Map::new();
        
        for i in 0..row.count() {
            let value = row.get_string_value(i);

            if value.is_err() {
                break;
            }

            json.insert(i.to_string(), serde_json::Value::String(value.unwrap()));
        }

        Ok(serde_json::Value::Object(json))
    }
}