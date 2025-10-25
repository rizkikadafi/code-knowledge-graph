use crate::gitlab_estimation::schema::{GITLAB_NODE_TABLES, GITLAB_RELATIONSHIP_TABLES};
use crate::memgraph::connection::MemgraphConnection;
use crate::schema::types::NodeTable;
use anyhow::{Context, Result};
use std::path::Path;
use std::time::Instant;
use tracing::{info, warn};

// Configuration constants for batched imports
const BATCH_SIZE: usize = 1_000_000;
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
            "CREATE INDEX ON :GitLabUser",
            "CREATE INDEX ON :GitLabGroup(id)",
            "CREATE INDEX ON :GitLabGroup",
            "CREATE INDEX ON :GitLabProject(id)",
            "CREATE INDEX ON :GitLabProject",
            "CREATE INDEX ON :GitLabIssue(id)",
            "CREATE INDEX ON :GitLabIssue",
            "CREATE INDEX ON :GitLabMergeRequest(id)",
            "CREATE INDEX ON :GitLabMergeRequest",
            "CREATE INDEX ON :GitLabEpic(id)",
            "CREATE INDEX ON :GitLabEpic",
            "CREATE INDEX ON :GitLabMilestone(id)",
            "CREATE INDEX ON :GitLabMilestone",
        ];

        for query in index_queries {
            info!("Creating index: {}", query);
            self.connection.execute_ddl(query)?;
        }

        Ok(())
    }

    /// Import data directly from Parquet files using DuckDB with batching (sequential)
    pub fn import_data_from_parquet(&mut self, parquet_dir: &str) -> Result<()> {
        info!("Importing data from Parquet files using DuckDB (batched, sequential)");

        let parquet_dir = parquet_dir.to_string();

        // Phase 1: Import all node tables sequentially
        info!("Phase 1: Importing node tables sequentially");
        let node_start = Instant::now();

        for table in GITLAB_NODE_TABLES.iter() {
            let parquet_path = Path::new(&parquet_dir).join(table.parquet_filename);

            if !parquet_path.exists() {
                warn!(
                    "Parquet file not found: {}, skipping",
                    parquet_path.display()
                );
                continue;
            }

            let table_name = table.name;
            let start = Instant::now();

            match Self::import_nodes_from_parquet_batched(table, &parquet_path) {
                Ok(_) => {
                    let duration = start.elapsed();
                    info!("Imported {} in {:?}", table_name, duration);
                }
                Err(e) => {
                    warn!("Failed to import {}: {:?}", table_name, e);
                    return Err(anyhow::anyhow!(
                        "Node import failed for {}: {:?}",
                        table_name,
                        e
                    ));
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

    /// Import nodes from Parquet file using batching with LIMIT/OFFSET
    /// Process records in configurable batch sizes to avoid transaction bloat
    fn import_nodes_from_parquet_batched(table: &NodeTable, parquet_path: &Path) -> Result<()> {
        let path_str = parquet_path.to_str().context("Invalid parquet path")?;

        // First, get the total count
        let mut connection = MemgraphConnection::new(MEMGRAPH_HOST, MEMGRAPH_PORT)?;
        let count_query = format!(
            "CALL migrate.duckdb(\"SELECT COUNT(*) as cnt FROM '{}'\")
             YIELD row
             RETURN row.cnt as total",
            path_str
        );

        let total_rows = match connection.execute_query_first_row(&count_query)? {
            Some(values) if !values.is_empty() => match &values[0] {
                rsmgclient::Value::Int(count) => *count as usize,
                _ => return Err(anyhow::anyhow!("Invalid count response")),
            },
            _ => return Err(anyhow::anyhow!("Failed to get row count")),
        };

        info!(
            "Importing {} rows from {} in batches of {}",
            total_rows, table.name, BATCH_SIZE
        );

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

        // Process in batches
        let mut offset = 0;
        while offset < total_rows {
            let batch_start = Instant::now();

            let query = format!(
                "CALL migrate.duckdb(\"SELECT {} FROM '{}' LIMIT {} OFFSET {}\")
                 YIELD row
                 CREATE (n:{})
                 SET {}",
                columns.join(", "),
                path_str,
                BATCH_SIZE,
                offset,
                table.name,
                table
                    .columns
                    .iter()
                    .map(|col| format!("n.{} = row.{}", col.name, col.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            );

            // Create a new connection for each batch to avoid transaction bloat
            let mut batch_connection = MemgraphConnection::new(MEMGRAPH_HOST, MEMGRAPH_PORT)?;
            batch_connection.execute_batch(&query)?;

            let elapsed = batch_start.elapsed();
            info!(
                "Batch: {}-{}/{} ({} rows) in {:?}",
                offset,
                (offset + BATCH_SIZE).min(total_rows),
                total_rows,
                BATCH_SIZE,
                elapsed
            );

            offset += BATCH_SIZE;
        }

        Ok(())
    }

    /// Import relationships from Parquet file using batching with LIMIT/OFFSET
    /// Process records in configurable batch sizes to avoid massive single transactions
    fn import_relationships_from_parquet_batched(
        rel_name: &str,
        from_node_type: &str,
        to_node_type: &str,
        parquet_path: &Path,
    ) -> Result<()> {
        let path_str = parquet_path.to_str().context("Invalid parquet path")?;

        // First, get the total count
        let mut connection = MemgraphConnection::new(MEMGRAPH_HOST, MEMGRAPH_PORT)?;
        let count_query = format!(
            "CALL migrate.duckdb(\"SELECT COUNT(*) as cnt FROM '{}'\")
             YIELD row
             RETURN row.cnt as total",
            path_str
        );

        let total_rows = match connection.execute_query_first_row(&count_query)? {
            Some(values) if !values.is_empty() => match &values[0] {
                rsmgclient::Value::Int(count) => *count as usize,
                _ => return Err(anyhow::anyhow!("Invalid count response")),
            },
            _ => return Err(anyhow::anyhow!("Failed to get relationship count")),
        };

        info!(
            "Importing {} relationships ({} -> {}) in batches of {}",
            total_rows, from_node_type, to_node_type, BATCH_SIZE
        );

        // Process in batches
        let mut offset = 0;
        while offset < total_rows {
            let batch_start = Instant::now();

            let query = format!(
                "CALL migrate.duckdb(\"SELECT CAST(\\\"FROM\\\" AS BIGINT) as from_id, CAST(\\\"TO\\\" AS BIGINT) as to_id FROM '{}' LIMIT {} OFFSET {}\")
                 YIELD row
                 MATCH (from:{} {{ id: row.from_id }})
                 MATCH (to:{} {{ id: row.to_id }})
                 CREATE (from)-[:{}]->(to)",
                path_str,
                BATCH_SIZE,
                offset,
                from_node_type,
                to_node_type,
                rel_name
            );

            // Create a new connection for each batch to avoid transaction bloat
            let mut batch_connection = MemgraphConnection::new(MEMGRAPH_HOST, MEMGRAPH_PORT)?;
            batch_connection.execute_batch(&query)?;

            let elapsed = batch_start.elapsed();
            info!(
                "Relationship batch: {}-{}/{} ({} rows) in {:?}",
                offset,
                (offset + BATCH_SIZE).min(total_rows),
                total_rows,
                BATCH_SIZE,
                elapsed
            );

            offset += BATCH_SIZE;
        }

        Ok(())
    }

    /// Generate and print all import queries without executing them (dry-run mode)
    pub fn print_import_queries(parquet_dir: &str) -> Result<()> {
        info!("=== DRY RUN: Printing all import queries ===\n");

        let parquet_dir = parquet_dir.to_string();

        // Phase 1: Print node import queries
        info!("=== PHASE 1: Node Import Queries ===\n");
        for table in GITLAB_NODE_TABLES.iter() {
            let parquet_path = std::path::Path::new(&parquet_dir).join(table.parquet_filename);

            if !parquet_path.exists() {
                warn!(
                    "Parquet file not found: {}, skipping",
                    parquet_path.display()
                );
                continue;
            }

            let path_str = parquet_path.to_str().context("Invalid parquet path")?;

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

            // Print count query
            let count_query = format!(
                "CALL migrate.duckdb(\"SELECT COUNT(*) as cnt FROM '{}'\")
                 YIELD row
                 RETURN row.cnt as total;",
                path_str
            );
            println!("-- {}: Get row count", table.name);
            println!("{}\n", count_query);

            // Print sample batch queries
            let sample_batch_query = format!(
                "CALL migrate.duckdb(\"SELECT {} FROM '{}' LIMIT {} OFFSET {}\")
                 YIELD row
                 CREATE (n:{})
                 SET {};",
                columns.join(", "),
                path_str,
                BATCH_SIZE,
                0,
                table.name,
                table
                    .columns
                    .iter()
                    .map(|col| format!("n.{} = row.{}", col.name, col.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            println!(
                "-- {}: Example batch import (repeat with OFFSET incrementing by {})",
                table.name, BATCH_SIZE
            );
            println!("{}\n", sample_batch_query);
        }

        // Phase 2: Print relationship import queries
        info!("\n=== PHASE 2: Relationship Import Queries ===\n");

        for rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
            for (from_table, to_table, _) in rel_table.from_to_pairs {
                let filename = from_table.relationship_filename(to_table);
                let parquet_path = std::path::Path::new(&parquet_dir).join(&filename);

                if !parquet_path.exists() {
                    warn!(
                        "Relationship parquet not found: {}, skipping",
                        parquet_path.display()
                    );
                    continue;
                }

                let path_str = parquet_path.to_str().context("Invalid parquet path")?;

                // Print count query
                let count_query = format!(
                    "CALL migrate.duckdb(\"SELECT COUNT(*) as cnt FROM '{}'\")
                     YIELD row
                     RETURN row.cnt as total;",
                    path_str
                );
                println!(
                    "-- {} ({} -> {}): Get row count",
                    rel_table.name, from_table.name, to_table.name
                );
                println!("{}\n", count_query);

                // Print sample batch query
                let sample_batch_query = format!(
                    "CALL migrate.duckdb(\"SELECT CAST(\\\"FROM\\\" AS BIGINT) as from_id, CAST(\\\"TO\\\" AS BIGINT) as to_id FROM '{}' LIMIT {} OFFSET {}\")
                     YIELD row
                     MATCH (from:{} {{ id: row.from_id }})
                     MATCH (to:{} {{ id: row.to_id }})
                     CREATE (from)-[:{}]->(to);",
                    path_str,
                    BATCH_SIZE,
                    0,
                    from_table.name,
                    to_table.name,
                    rel_table.name
                );
                println!(
                    "-- {} ({} -> {}): Example batch import (repeat with OFFSET incrementing by {})",
                    rel_table.name, from_table.name, to_table.name, BATCH_SIZE
                );
                println!("{}\n", sample_batch_query);
            }
        }

        info!("=== DRY RUN COMPLETE ===");
        info!("Use the above queries to manually import data");
        info!("Note: Replace the OFFSET values as needed for batching");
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
