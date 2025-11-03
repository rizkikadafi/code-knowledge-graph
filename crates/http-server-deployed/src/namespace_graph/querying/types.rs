use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

/// Response from a graph query
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryResponse {
    /// The ClickHouse SQL query that was executed
    #[serde(rename = "sql", alias = "cypher")]
    pub sql: String,

    /// Columns returned
    pub columns: Vec<String>,

    /// Result rows
    pub rows: Vec<HashMap<String, serde_json::Value>>,

    /// Number of rows returned
    pub row_count: usize,

    /// Execution metadata
    pub metadata: QueryMetadata,
}

/// Metadata about query execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryMetadata {
    /// Time taken to execute query in milliseconds
    pub execution_time_ms: u64,

    /// Whether results were truncated due to limit
    pub truncated: bool,

    /// Original tool call that generated this query
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call: Option<serde_json::Value>,
}

/// Error response from query execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryError {
    pub error: String,
    #[serde(rename = "sql", alias = "cypher")]
    pub sql: Option<String>,
    pub details: Option<String>,
}

impl QueryError {
    pub fn new(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            sql: None,
            details: None,
        }
    }

    pub fn with_sql(mut self, sql: impl Into<String>) -> Self {
        self.sql = Some(sql.into());
        self
    }

    pub fn with_details(mut self, details: impl Into<String>) -> Self {
        self.details = Some(details.into());
        self
    }
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.error)?;
        if let Some(sql) = &self.sql {
            write!(f, " (sql: {})", sql)?;
        }
        if let Some(details) = &self.details {
            write!(f, " (details: {})", details)?;
        }
        Ok(())
    }
}

impl std::error::Error for QueryError {}
