use crate::gitlab_estimation::schema::{GITLAB_NODE_TABLES, GITLAB_RELATIONSHIP_TABLES};
use crate::memgraph::connection::MemgraphConnection;
use crate::schema::types::NodeTable;
use anyhow::{Context, Result};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use tracing::{info, warn};

// Configuration constants for batched imports
const BATCH_SIZE: usize = 5000;
const MEMGRAPH_HOST: &str = "localhost";
const MEMGRAPH_PORT: u16 = 7687;

pub struct MemgraphSchemaManager {
    connection: MemgraphConnection,
}

impl MemgraphSchemaManager {
    pub fn new(connection: MemgraphConnection) -> Self {
        Self { connection }
    }

    /// Initialize the GitLab schema in Memgraph
    pub fn initialize_schema(&mut self) -> Result<()> {
        info!("Initializing GitLab schema in Memgraph");

        // Clear existing data
        self.connection.clear_database()?;

        // Create constraints for node primary keys
        for table in GITLAB_NODE_TABLES {
            self.create_node_constraint(table)?;
        }

        // Create indexes on node IDs for query performance
        self.create_node_indexes()?;

        info!("GitLab schema initialized successfully");
        Ok(())
    }

    /// Create a unique constraint for a node table's primary key
    /// This must be done in a separate auto-commit transaction
    fn create_node_constraint(&mut self, table: &NodeTable) -> Result<()> {
        let pk_column = table
            .columns
            .iter()
            .find(|col| col.is_primary_key)
            .context("No primary key found")?;

        let constraint_query = format!(
            "CREATE CONSTRAINT ON (n:{}) ASSERT n.{} IS UNIQUE",
            table.name, pk_column.name
        );

        info!("Creating constraint for {}", table.name);

        // Execute constraint creation - rsmgclient automatically uses auto-commit
        self.connection.execute_ddl(&constraint_query)?;

        Ok(())
    }

    /// Create indexes on node IDs for query performance
    fn create_node_indexes(&mut self) -> Result<()> {
        let index_queries = vec![
            "CREATE INDEX ON :GitLabUser(id)",
            "CREATE INDEX ON :GitLabGroup(id)",
            "CREATE INDEX ON :GitLabProject(id)",
            "CREATE INDEX ON :GitLabIssue(id)",
            "CREATE INDEX ON :GitLabMergeRequest(id)",
            "CREATE INDEX ON :GitLabEpic(id)",
            "CREATE INDEX ON :GitLabMilestone(id)",
        ];

        for query in index_queries {
            info!("Creating index: {}", query);
            self.connection.execute_ddl(query)?;
        }

        Ok(())
    }

    /// Import data directly from Parquet files using DuckDB with batching and parallelization
    pub fn import_data_from_parquet(&mut self, parquet_dir: &str) -> Result<()> {
        info!("Importing data from Parquet files using DuckDB (batched + parallel)");

        let parquet_dir = parquet_dir.to_string();

        // Phase 1: Import all node tables in parallel
        info!("Phase 1: Importing node tables in parallel");
        let node_start = Instant::now();

        let results: Arc<Mutex<Vec<Result<(String, std::time::Duration)>>>> =
            Arc::new(Mutex::new(Vec::new()));

        thread::scope(|s| {
            for table in GITLAB_NODE_TABLES.iter() {
                let parquet_path = Path::new(&parquet_dir).join(table.parquet_filename);

                if !parquet_path.exists() {
                    warn!(
                        "Parquet file not found: {}, skipping",
                        parquet_path.display()
                    );
                    continue;
                }

                let results_clone = Arc::clone(&results);
                let table_name = table.name.to_string();

                s.spawn(move || {
                    let start = Instant::now();
                    let result = Self::import_nodes_from_parquet_batched(table, &parquet_path);

                    let duration = start.elapsed();

                    let final_result = match result {
                        Ok(_) => {
                            info!("Thread: Imported {} in {:?}", table_name, duration);
                            Ok((table_name, duration))
                        }
                        Err(e) => {
                            warn!("Thread: Failed to import {}: {:?}", table_name, e);
                            Err(e)
                        }
                    };

                    results_clone.lock().unwrap().push(final_result);
                });
            }
        });

        // Check results from node imports
        let node_results = results.lock().unwrap();
        for result in node_results.iter() {
            match result {
                Ok((name, duration)) => {
                    info!("Completed {} in {:?}", name, duration);
                }
                Err(e) => {
                    return Err(anyhow::anyhow!("Node import failed: {:?}", e));
                }
            }
        }

        info!("All node tables imported in {:?}", node_start.elapsed());

        // Phase 2: Import relationship tables sequentially
        // Sequential import avoids transaction conflicts while still benefiting from batching
        info!("Phase 2: Importing relationship tables sequentially (batched)");
        let rel_start = Instant::now();

        let mut rel_results: Vec<Result<(String, String, String, std::time::Duration)>> =
            Vec::new();

        for rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
            for (from_table, to_table, _) in rel_table.from_to_pairs {
                let filename = from_table.relationship_filename(to_table);
                let parquet_path = Path::new(&parquet_dir).join(&filename);

                if !parquet_path.exists() {
                    warn!(
                        "Relationship parquet not found: {}, skipping",
                        parquet_path.display()
                    );
                    continue;
                }

                let rel_name = rel_table.name;
                let from_name = from_table.name;
                let to_name = to_table.name;

                let start = Instant::now();
                let result = Self::import_relationships_from_parquet_batched(
                    rel_name,
                    from_name,
                    to_name,
                    &parquet_path,
                );

                let duration = start.elapsed();

                match result {
                    Ok(_) => {
                        info!(
                            "Imported {} ({} -> {}) in {:?}",
                            rel_name, from_name, to_name, duration
                        );
                        rel_results.push(Ok((
                            rel_name.to_string(),
                            from_name.to_string(),
                            to_name.to_string(),
                            duration,
                        )));
                    }
                    Err(e) => {
                        warn!(
                            "Failed to import {} ({} -> {}): {:?}",
                            rel_name, from_name, to_name, e
                        );
                        return Err(anyhow::anyhow!(
                            "Relationship import failed for {} ({} -> {}): {:?}",
                            rel_name,
                            from_name,
                            to_name,
                            e
                        ));
                    }
                }
            }
        }

        info!(
            "All relationship tables imported in {:?}",
            rel_start.elapsed()
        );
        info!("Data import from Parquet completed");
        Ok(())
    }

    /// Import nodes from Parquet file using streaming approach
    /// Each thread creates its own connection to avoid contention
    fn import_nodes_from_parquet_batched(table: &NodeTable, parquet_path: &Path) -> Result<()> {
        let path_str = parquet_path.to_str().context("Invalid parquet path")?;

        // Create a new connection for this thread
        let mut connection = MemgraphConnection::new(MEMGRAPH_HOST, MEMGRAPH_PORT)?;

        // Build property list with type conversions in DuckDB SELECT
        let columns: Vec<String> = table
            .columns
            .iter()
            .map(|col| {
                let data_type_str = format!("{:?}", col.data_type);
                if data_type_str.contains("Int") || data_type_str.contains("UInt") {
                    format!("CAST({} AS BIGINT) as {}", col.name, col.name)
                } else {
                    col.name.to_string()
                }
            })
            .collect();

        // Use streaming approach - single query that processes all rows
        let query = format!(
            "CALL migrate.duckdb(\"SELECT {} FROM '{}'\")
             YIELD row
             CREATE (n:{})
             SET {}",
            columns.join(", "),
            path_str,
            table.name,
            table
                .columns
                .iter()
                .map(|col| format!("n.{} = row.{}", col.name, col.name))
                .collect::<Vec<_>>()
                .join(", ")
        );

        connection.execute_batch(&query)?;
        Ok(())
    }

    /// Import relationships from Parquet file using streaming approach
    /// Each thread creates its own connection to avoid contention
    fn import_relationships_from_parquet_batched(
        rel_name: &str,
        from_node_type: &str,
        to_node_type: &str,
        parquet_path: &Path,
    ) -> Result<()> {
        let path_str = parquet_path.to_str().context("Invalid parquet path")?;

        // Create a new connection for this thread
        let mut connection = MemgraphConnection::new(MEMGRAPH_HOST, MEMGRAPH_PORT)?;

        // Use streaming approach - single query that processes all rows
        // Pre-cast types in DuckDB to avoid runtime conversion overhead
        let query = format!(
            "CALL migrate.duckdb(\"SELECT CAST(\\\"FROM\\\" AS BIGINT) as from_id, CAST(\\\"TO\\\" AS BIGINT) as to_id FROM '{}'\")
             YIELD row
             MATCH (from:{} {{ id: row.from_id }})
             MATCH (to:{} {{ id: row.to_id }})
             CREATE (from)-[:{}]->(to)",
            path_str,
            from_node_type,
            to_node_type,
            rel_name
        );

        connection.execute_batch(&query)?;
        Ok(())
    }

    /// Get node counts for validation
    pub fn get_node_count(&mut self, node_label: &str) -> Result<usize> {
        let query = format!("MATCH (n:{}) RETURN count(n) as count", node_label);
        let result = self.connection.execute_count_query(&query)?;
        Ok(result as usize)
    }

    /// Get relationship counts for validation
    pub fn get_relationship_count(&mut self, rel_type: &str) -> Result<usize> {
        let query = format!("MATCH ()-[r:{}]->() RETURN count(r) as count", rel_type);
        let result = self.connection.execute_count_query(&query)?;
        Ok(result as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore] // Requires running Memgraph instance
    fn test_schema_creation() -> Result<()> {
        let connection = MemgraphConnection::new("localhost", 7687)?;
        let mut manager = MemgraphSchemaManager::new(connection);
        manager.initialize_schema()?;
        Ok(())
    }
}
