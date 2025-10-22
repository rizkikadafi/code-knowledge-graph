use crate::{
    kuzu::{connection::KuzuConnection, database::KuzuDatabase},
    querying::types::{QueryResult, QueryResultRow, QueryingService},
};
use anyhow::{Error, Result};
use kuzu::{InternalID, NodeVal, RelVal, Value as KuzuValue};
use serde_json::{Map, Value as JsonValue, json};
use std::{path::PathBuf, sync::Arc};

struct DatabaseQueryResult {
    column_names: Vec<String>,
    result: Vec<Vec<kuzu::Value>>,
    current_index: usize,
}

impl QueryResult for DatabaseQueryResult {
    fn get_column_names(&self) -> &Vec<String> {
        &self.column_names
    }

    fn next(&mut self) -> Option<Box<dyn QueryResultRow>> {
        if self.current_index >= self.result.len() {
            return None;
        }

        let row = self.result[self.current_index].clone();
        self.current_index += 1;

        Some(Box::new(DatabaseQueryResultRow { row }))
    }
}

struct DatabaseQueryResultRow {
    row: Vec<kuzu::Value>,
}

impl QueryResultRow for DatabaseQueryResultRow {
    fn get_string_value(&self, index: usize) -> Result<String, Error> {
        Ok(self.row[index].to_string())
    }

    fn get_int_value(&self, index: usize) -> Result<i64, Error> {
        match &self.row[index] {
            kuzu::Value::Int64(value) => Ok(*value),
            kuzu::Value::Int32(value) => Ok((*value).into()),
            kuzu::Value::Int16(value) => Ok((*value).into()),
            kuzu::Value::Int8(value) => Ok((*value).into()),
            _ => Err(Error::msg(format!(
                "Expected index {} to be an integer value, got: {:?}",
                index, self.row[index]
            ))),
        }
    }

    fn get_uint_value(&self, index: usize) -> Result<u64, Error> {
        match &self.row[index] {
            kuzu::Value::UInt64(value) => Ok(*value),
            kuzu::Value::UInt32(value) => Ok((*value).into()),
            kuzu::Value::UInt16(value) => Ok((*value).into()),
            kuzu::Value::UInt8(value) => Ok((*value).into()),
            _ => Err(Error::msg(format!(
                "Expected unsigned integer value, got: {:?}",
                self.row[index]
            ))),
        }
    }

    fn count(&self) -> usize {
        self.row.len()
    }

    fn get_json_value(&self, index: usize) -> Result<Option<JsonValue>, Error> {
        let value = self
            .row
            .get(index)
            .ok_or_else(|| Error::msg(format!("Index {} out of bounds", index)))?;
        Ok(Some(kuzu_value_to_json(value)))
    }
}

fn kuzu_value_to_json(value: &KuzuValue) -> JsonValue {
    match value {
        KuzuValue::Null(_) => JsonValue::Null,
        KuzuValue::Bool(b) => JsonValue::Bool(*b),
        KuzuValue::Int64(i) => json!(*i),
        KuzuValue::Int32(i) => json!(*i),
        KuzuValue::Int16(i) => json!(*i),
        KuzuValue::Int8(i) => json!(*i),
        KuzuValue::UInt64(u) => json!(*u),
        KuzuValue::UInt32(u) => json!(*u),
        KuzuValue::UInt16(u) => json!(*u),
        KuzuValue::UInt8(u) => json!(*u),
        KuzuValue::Int128(i) => JsonValue::String(i.to_string()),
        KuzuValue::Double(f) => json!(*f),
        KuzuValue::Float(f) => json!(*f),
        KuzuValue::Date(d) => JsonValue::String(d.to_string()),
        KuzuValue::Interval(dur) => JsonValue::String(dur.to_string()),
        KuzuValue::Timestamp(ts)
        | KuzuValue::TimestampTz(ts)
        | KuzuValue::TimestampNs(ts)
        | KuzuValue::TimestampMs(ts)
        | KuzuValue::TimestampSec(ts) => JsonValue::String(ts.to_string()),
        KuzuValue::String(s) => JsonValue::String(s.clone()),
        KuzuValue::Blob(bytes) => JsonValue::String(String::from_utf8_lossy(bytes).to_string()),
        KuzuValue::List(_, items) | KuzuValue::Array(_, items) => {
            JsonValue::Array(items.iter().map(kuzu_value_to_json).collect())
        }
        KuzuValue::Struct(fields) => {
            let mut map = serde_json::Map::with_capacity(fields.len());
            for (name, val) in fields {
                map.insert(name.clone(), kuzu_value_to_json(val));
            }
            JsonValue::Object(map)
        }
        KuzuValue::Map(_, entries) => {
            let mut map = serde_json::Map::new();
            for (key, val) in entries {
                let key_string = json_key_from_value(&kuzu_value_to_json(key));
                map.insert(key_string, kuzu_value_to_json(val));
            }
            JsonValue::Object(map)
        }
        KuzuValue::Node(node) => node_to_json(node),
        KuzuValue::Rel(rel) => rel_to_json(rel),
        KuzuValue::RecursiveRel { nodes, rels } => {
            let mut map = serde_json::Map::new();
            map.insert(
                "_nodes".to_string(),
                JsonValue::Array(nodes.iter().map(node_to_json).collect()),
            );
            map.insert(
                "_rels".to_string(),
                JsonValue::Array(rels.iter().map(rel_to_json).collect()),
            );
            JsonValue::Object(map)
        }
        KuzuValue::InternalID(id) => JsonValue::String(format_internal_id(id)),
        KuzuValue::Union { value, .. } => kuzu_value_to_json(value),
        KuzuValue::UUID(uuid) => JsonValue::String(uuid.to_string()),
        KuzuValue::Decimal(dec) => JsonValue::String(dec.to_string()),
    }
}

fn json_key_from_value(value: &JsonValue) -> String {
    match value {
        JsonValue::String(s) => s.clone(),
        JsonValue::Number(num) => num.to_string(),
        JsonValue::Bool(b) => b.to_string(),
        JsonValue::Null => "null".to_string(),
        _ => value.to_string(),
    }
}

fn node_to_json(node: &NodeVal) -> JsonValue {
    let mut map = serde_json::Map::new();
    map.insert(
        "_id".to_string(),
        JsonValue::String(format_internal_id(node.get_node_id())),
    );
    map.insert(
        "_label".to_string(),
        JsonValue::String(node.get_label_name().clone()),
    );
    for (name, value) in node.get_properties() {
        map.insert(name.clone(), kuzu_value_to_json(value));
    }
    JsonValue::Object(map)
}

fn rel_to_json(rel: &RelVal) -> JsonValue {
    let mut map = serde_json::Map::new();
    map.insert(
        "_src".to_string(),
        JsonValue::String(format_internal_id(rel.get_src_node())),
    );
    map.insert(
        "_dst".to_string(),
        JsonValue::String(format_internal_id(rel.get_dst_node())),
    );
    map.insert(
        "_label".to_string(),
        JsonValue::String(rel.get_label_name().clone()),
    );
    for (name, value) in rel.get_properties() {
        map.insert(name.clone(), kuzu_value_to_json(value));
    }
    JsonValue::Object(map)
}

fn format_internal_id(id: &InternalID) -> String {
    format!("{}:{}", id.table_id, id.offset)
}
pub struct DatabaseQueryingService {
    database: Arc<KuzuDatabase>,
}

/// This service should only be used for uncontrolled query execution (e.g., MCP, Playground, API endpoints).
/// For controlled query execution with strict typing for arguments and return types, a proper service should be created instead.
impl DatabaseQueryingService {
    pub fn new(database: Arc<KuzuDatabase>) -> Self {
        Self { database }
    }
}

impl QueryingService for DatabaseQueryingService {
    fn execute_query(
        &self,
        database_path: PathBuf,
        query: String,
        params: Map<String, serde_json::Value>,
    ) -> Result<Box<dyn QueryResult>, Error> {
        let database = self
            .database
            .get_or_create_database(database_path.to_str().unwrap(), None);
        if database.is_none() {
            return Err(Error::msg(format!(
                "Database not found for path: {database_path:?}"
            )));
        }

        let database = database.unwrap();
        let connection = KuzuConnection::new(&database);
        if connection.is_err() {
            return Err(Error::msg(format!(
                "Failed to create connection to database: {database_path:?}"
            )));
        }

        let connection = connection.unwrap();

        let result = connection.generic_query(query.as_str(), params)?;
        Ok(Box::new(DatabaseQueryResult {
            column_names: result.column_names,
            result: result.result,
            current_index: 0,
        }))
    }
}
