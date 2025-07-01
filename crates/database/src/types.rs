use anyhow::{Error, Result};

pub trait DatabaseConnection {
    fn query(
        &self,
        query: &str,
        params: serde_json::Value,
    ) -> Result<Box<dyn DatabaseResult>, Error>;
}

pub trait DatabaseResult {
    fn next(&mut self) -> Option<Box<dyn DatabaseRow>>;
}

pub trait DatabaseRow {
    fn get_string_value(&self, index: usize) -> Result<String, Error>;
}
