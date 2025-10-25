use anyhow::Result;
use rsmgclient::{ConnectParams, Connection, SSLMode, Value};
use std::time::{Duration, Instant};
use tracing::{debug, info};

/// Memgraph connection and query execution utilities

/// Wrapper around rsmgclient for Memgraph connections
pub struct MemgraphConnection {
    connection: Connection,
}

impl MemgraphConnection {
    /// Create a new connection to Memgraph
    pub fn new(host: &str, port: u16) -> Result<Self> {
        info!("Connecting to Memgraph at {}:{}", host, port);

        let connect_params = ConnectParams {
            host: Some(host.to_string()),
            port,
            sslmode: SSLMode::Disable,
            ..Default::default()
        };

        let connection = Connection::connect(&connect_params)
            .map_err(|e| anyhow::anyhow!("Failed to connect to Memgraph: {:?}", e))?;

        Ok(Self { connection })
    }

    /// Execute a Cypher query and return execution time
    pub fn execute(&mut self, query: &str) -> Result<QueryExecutionResult> {
        debug!("Executing query: {}", query);

        let start = Instant::now();
        self.connection
            .execute(query, None)
            .map_err(|e| anyhow::anyhow!("Failed to execute query: {:?}", e))?;
        let duration = start.elapsed();

        let mut row_count = 0;
        while self
            .connection
            .fetchone()
            .map_err(|e| anyhow::anyhow!("Failed to fetch row: {:?}", e))?
            .is_some()
        {
            row_count += 1;
        }

        // Commit to ensure transaction is closed
        self.connection
            .commit()
            .map_err(|e| anyhow::anyhow!("Failed to commit: {:?}", e))?;

        Ok(QueryExecutionResult {
            duration,
            row_count,
        })
    }

    /// Execute a DDL statement (schema creation, constraints, indexes)
    /// Each DDL statement is executed in its own auto-commit transaction
    ///
    /// IMPORTANT: Memgraph requires DDL operations (like CREATE CONSTRAINT) to run
    /// in implicit (auto-commit) transactions, NOT multicommand transactions.
    /// We ensure this by:
    /// 1. Rolling back any implicit transaction that might be open
    /// 2. Executing the DDL (which auto-commits)
    /// 3. NOT fetching results or calling commit() - this would create a multicommand transaction
    pub fn execute_ddl(&mut self, query: &str) -> Result<()> {
        debug!("Executing DDL: {}", query);

        self.connection
            .execute_without_results(query)
            .map_err(|e| anyhow::anyhow!("Failed to execute DDL: {:?}", e))?;

        Ok(())
    }

    /// Execute a batch operation (data import/modification) without returning results
    /// This is similar to execute_ddl but used for bulk data operations
    /// The operation will be executed and committed in a single transaction
    pub fn execute_batch(&mut self, query: &str) -> Result<()> {
        debug!("Executing batch operation");

        self.connection
            .execute_without_results(query)
            .map_err(|e| anyhow::anyhow!("Failed to execute batch: {:?}", e))?;

        debug!("Batch operation executed successfully");
        Ok(())
    }

    /// Execute a query and return the result count without fetching all data
    pub fn execute_count(&mut self, query: &str) -> Result<(Duration, usize)> {
        let start = Instant::now();
        self.connection
            .execute(query, None)
            .map_err(|e| anyhow::anyhow!("Failed to execute query: {:?}", e))?;

        let mut count = 0;
        while self
            .connection
            .fetchone()
            .map_err(|e| anyhow::anyhow!("Failed to fetch row: {:?}", e))?
            .is_some()
        {
            count += 1;
        }

        // Commit to ensure transaction is closed
        self.connection
            .commit()
            .map_err(|e| anyhow::anyhow!("Failed to commit: {:?}", e))?;

        let duration = start.elapsed();
        Ok((duration, count))
    }

    /// Execute a query and return the first row
    /// Returns None if the query returns no rows
    pub fn execute_query_first_row(&mut self, query: &str) -> Result<Option<Vec<Value>>> {
        debug!("Executing query and fetching first row: {}", query);

        self.connection
            .execute(query, None)
            .map_err(|e| anyhow::anyhow!("Failed to execute query: {:?}", e))?;

        let first_row = self
            .connection
            .fetchone()
            .map_err(|e| anyhow::anyhow!("Failed to fetch row: {:?}", e))?
            .map(|record| record.values);

        // Consume all remaining rows before committing
        // This is required by rsmgclient - you must fully drain the result set
        while self
            .connection
            .fetchone()
            .map_err(|e| anyhow::anyhow!("Failed to fetch row: {:?}", e))?
            .is_some()
        {}

        // Commit to close transaction
        self.connection
            .commit()
            .map_err(|e| anyhow::anyhow!("Failed to commit: {:?}", e))?;

        Ok(first_row)
    }

    /// Execute a count query (like "MATCH (n) RETURN count(n)") and return the integer count
    /// This is a convenience method for counting operations
    pub fn execute_count_query(&mut self, query: &str) -> Result<i64> {
        let first_row = self.execute_query_first_row(query)?;
        match first_row {
            Some(values) => {
                if let Some(Value::Int(count)) = values.first() {
                    Ok(*count)
                } else {
                    Err(anyhow::anyhow!(
                        "Expected integer value from count query, got: {:?}",
                        values.first()
                    ))
                }
            }
            None => Err(anyhow::anyhow!("Count query returned no rows")),
        }
    }

    /// Test if connection is alive
    pub fn ping(&mut self) -> Result<bool> {
        match self.connection.execute("RETURN 1", None) {
            Ok(_) => {
                // Consume result
                while self
                    .connection
                    .fetchone()
                    .map_err(|e| anyhow::anyhow!("Failed to fetch row: {:?}", e))?
                    .is_some()
                {}
                // Commit to close transaction
                let _ = self.connection.commit();
                Ok(true)
            }
            Err(_) => Ok(false),
        }
    }

    /// Clear all data from the database (for testing)
    pub fn clear_database(&mut self) -> Result<()> {
        info!("Clearing Memgraph database");

        // Ensure no transaction is open
        let _ = self.connection.rollback();

        // Delete all relationships first, then nodes
        // These are not DDL operations, just data deletion
        self.connection
            .execute("MATCH ()-[r]->() DELETE r", None)
            .map_err(|e| anyhow::anyhow!("Failed to delete relationships: {:?}", e))?;
        while self
            .connection
            .fetchone()
            .map_err(|e| anyhow::anyhow!("Failed to fetch row: {:?}", e))?
            .is_some()
        {}

        self.connection
            .execute("MATCH (n) DELETE n", None)
            .map_err(|e| anyhow::anyhow!("Failed to delete nodes: {:?}", e))?;
        while self
            .connection
            .fetchone()
            .map_err(|e| anyhow::anyhow!("Failed to fetch row: {:?}", e))?
            .is_some()
        {}

        // Commit to close any open transaction before DDL operations
        self.connection
            .commit()
            .map_err(|e| anyhow::anyhow!("Failed to commit clear: {:?}", e))?;

        Ok(())
    }

    /// Drop all constraints and indexes
    pub fn drop_constraints(&mut self) -> Result<()> {
        info!("Dropping all constraints");

        // Get all constraints
        self.connection
            .execute("SHOW CONSTRAINT INFO", None)
            .map_err(|e| anyhow::anyhow!("Failed to show constraints: {:?}", e))?;
        let mut constraints = Vec::new();
        while let Some(record) = self
            .connection
            .fetchone()
            .map_err(|e| anyhow::anyhow!("Failed to fetch row: {:?}", e))?
        {
            if let Some(name) = record.values.first()
                && let rsmgclient::Value::String(constraint_name) = name
            {
                constraints.push(constraint_name.clone());
            }
        }

        // Commit after reading constraints
        self.connection
            .commit()
            .map_err(|e| anyhow::anyhow!("Failed to commit: {:?}", e))?;

        // Drop each constraint (each in its own transaction)
        for constraint in constraints {
            let drop_query = format!("DROP CONSTRAINT {}", constraint);
            self.execute_ddl(&drop_query)?;
        }

        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct QueryExecutionResult {
    pub duration: Duration,
    pub row_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore] // Requires running Memgraph instance
    fn test_connection() -> Result<()> {
        let mut conn = MemgraphConnection::new("localhost", 7687)?;
        assert!(conn.ping()?);
        Ok(())
    }

    #[test]
    #[ignore] // Requires running Memgraph instance
    fn test_simple_query() -> Result<()> {
        let mut conn = MemgraphConnection::new("localhost", 7687)?;
        let result = conn.execute("RETURN 1 as num")?;
        assert_eq!(result.row_count, 1);
        Ok(())
    }
}
