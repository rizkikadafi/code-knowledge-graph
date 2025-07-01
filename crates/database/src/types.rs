use anyhow::{Error, Result};


pub trait DatabaseConnection: Send + Sync {
    fn query(
        &self,
        query: &str,
        params: serde_json::Value,
    ) -> Result<Box<dyn DatabaseResult>, Error>;
}

pub trait DatabaseResult: Send + Sync {
    fn next(&mut self) -> Option<Box<dyn DatabaseRow>>;
}

pub trait DatabaseRow: Send + Sync {
    fn get_string_value(&self, index: usize) -> Result<String, Error>;
    fn count(&self) -> usize;
}
