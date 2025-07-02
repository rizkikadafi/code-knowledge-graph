use anyhow::{Error, Result};
use serde_json::Map;

pub trait DatabaseConnection: Send + Sync {
    fn query(
        &self,
        database_path: &str,
        query: &str,
        params: Map<String, serde_json::Value>,
    ) -> Result<Box<dyn DatabaseResult>, Error>;
}

pub trait DatabaseResult: Send + Sync {
    fn get_column_names(&self) -> Vec<String>;
    fn next(&mut self) -> Option<Box<dyn DatabaseRow>>;
}

pub trait DatabaseRow: Send + Sync {
    fn get_string_value(&self, index: usize) -> Result<String, Error>;
    fn count(&self) -> usize;
}
