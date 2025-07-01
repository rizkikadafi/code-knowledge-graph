use anyhow::{Error, Result};
use tracing::debug;
use indexer::KuzuConnection;

use crate::{DatabaseConnection, DatabaseResult, DatabaseRow};

struct KuzuDatabaseConnection<'db> {
    connection: KuzuConnection<'db>,
}

struct KuzuDatabaseResult {
    result: Vec<Vec<kuzu::Value>>,
    current_index: usize,
}

struct KuzuDatabaseRow {
    row: Vec<kuzu::Value>,
}

impl DatabaseRow for KuzuDatabaseRow {
    fn get_string_value(&self, index: usize) -> Result<String, Error> {
        Ok(self.row[index].to_string())
    }
}

impl DatabaseResult for KuzuDatabaseResult {
    fn next(&mut self) -> Option<Box<dyn DatabaseRow>> {
        if self.current_index >= self.result.len() {
            return None;
        }
        
        let row = self.result[self.current_index].clone();
        self.current_index += 1;

        Some(Box::new(KuzuDatabaseRow { row }))
    }
}

impl<'db> DatabaseConnection for KuzuDatabaseConnection<'db> {
    fn query(&self, query: &str, params: serde_json::Value) -> Result<Box<dyn DatabaseResult>, Error> {
        let Some(json_params) = params.as_object() else {
            debug!("Invalid params: {:?}", params);
            return Err(anyhow::anyhow!("Invalid params: {:?}", params));
        };
    
        let kuzu_params = extract_kuzu_params(json_params);
        let mut prepared = self.connection.prepare(query)?;
        let result = self.connection.execute(&mut prepared, kuzu_params)?;
        
        Ok(Box::new(KuzuDatabaseResult { result: result.into_iter().collect::<Vec<_>>(), current_index: 0 }))
    }
}

fn extract_kuzu_params(json_params: &serde_json::Map<String, serde_json::Value>) -> Vec<(&str, kuzu::Value)> {
    let mut kuzu_params = Vec::new();
    for (key, value) in json_params {
        kuzu_params.push((key.as_str(), kuzu::Value::from(value.to_string())));
    }
    kuzu_params
}