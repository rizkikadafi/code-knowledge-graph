use crate::gitlab_estimation::schema::{GITLAB_NODE_TABLES, GITLAB_RELATIONSHIP_TABLES};
use crate::memgraph::connection::MemgraphConnection;
use crate::schema::types::NodeTable;
use anyhow::{Context, Result};
use arrow::csv::WriterBuilder;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::fs::File;
use std::path::Path;
use std::time::Instant;
use tracing::{info, warn};

pub struct MemgraphSchemaManager {
    connection: MemgraphConnection,
    import_dir: String,
}

impl MemgraphSchemaManager {
    pub fn new(connection: MemgraphConnection) -> Self {
        Self {
            connection,
            import_dir: "/import".to_string(), // Default Memgraph import directory
        }
    }

    /// Create a new schema manager with custom import directory
    /// This should match the -v volume mount path inside Memgraph container
    pub fn with_import_dir(connection: MemgraphConnection, import_dir: String) -> Self {
        Self {
            connection,
            import_dir,
        }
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

    /// Convert Parquet files to CSV for Memgraph import
    pub fn export_parquet_to_csv(&self, parquet_dir: &str, csv_dir: &str) -> Result<()> {
        info!("Converting Parquet files to CSV");

        std::fs::create_dir_all(csv_dir)?;

        // Export node tables
        for table in GITLAB_NODE_TABLES.iter() {
            let parquet_path = Path::new(parquet_dir).join(table.parquet_filename);
            if !parquet_path.exists() {
                warn!(
                    "Parquet file not found: {}, skipping",
                    parquet_path.display()
                );
                continue;
            }

            let csv_filename = table.parquet_filename.replace(".parquet", ".csv");
            let csv_path = Path::new(csv_dir).join(csv_filename);

            self.parquet_to_csv(&parquet_path, &csv_path)?;
            info!("Converted {} to CSV", table.name);
        }

        // Export relationship tables
        for rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
            for (from_table, to_table, _) in rel_table.from_to_pairs {
                let filename = from_table.relationship_filename(to_table);
                let parquet_path = Path::new(parquet_dir).join(&filename);

                if !parquet_path.exists() {
                    warn!(
                        "Relationship parquet not found: {}, skipping",
                        parquet_path.display()
                    );
                    continue;
                }

                let csv_filename = filename.replace(".parquet", ".csv");
                let csv_path = Path::new(csv_dir).join(csv_filename);

                self.parquet_to_csv(&parquet_path, &csv_path)?;
                info!(
                    "Converted {} ({} -> {}) to CSV",
                    rel_table.name, from_table.name, to_table.name
                );
            }
        }

        info!("CSV export completed");
        Ok(())
    }

    /// Convert a single Parquet file to CSV
    fn parquet_to_csv(&self, parquet_path: &Path, csv_path: &Path) -> Result<()> {
        let file = File::open(parquet_path)?;
        let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
        let reader = builder.build()?;

        let csv_file = File::create(csv_path)?;
        let mut writer = WriterBuilder::new().with_header(true).build(csv_file);

        for batch_result in reader {
            let batch = batch_result?;
            writer.write(&batch)?;
        }

        Ok(())
    }

    /// Import data from CSV files using Cypher LOAD CSV
    pub fn import_data_from_csv(&mut self, csv_dir: &str) -> Result<()> {
        info!("Importing data from CSV files");

        // Import node tables
        for table in GITLAB_NODE_TABLES.iter() {
            let csv_filename = table.parquet_filename.replace(".parquet", ".csv");
            let csv_path = Path::new(csv_dir).join(&csv_filename);

            if !csv_path.exists() {
                warn!("CSV file not found: {}, skipping", csv_path.display());
                continue;
            }

            let start = Instant::now();
            self.import_nodes_from_csv(table, &csv_path)?;
            info!("Imported {} in {:?}", table.name, start.elapsed());
        }

        // Import relationship tables
        for rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
            for (from_table, to_table, _) in rel_table.from_to_pairs {
                let filename = from_table.relationship_filename(to_table);
                let csv_filename = filename.replace(".parquet", ".csv");
                let csv_path = Path::new(csv_dir).join(&csv_filename);

                if !csv_path.exists() {
                    warn!(
                        "Relationship CSV not found: {}, skipping",
                        csv_path.display()
                    );
                    continue;
                }

                let start = Instant::now();
                self.import_relationships_from_csv(
                    rel_table.name,
                    from_table.name,
                    to_table.name,
                    &csv_path,
                )?;
                info!(
                    "Imported {} ({} -> {}) in {:?}",
                    rel_table.name,
                    from_table.name,
                    to_table.name,
                    start.elapsed()
                );
            }
        }

        info!("Data import completed");
        Ok(())
    }

    /// Import nodes from CSV file
    fn import_nodes_from_csv(&mut self, table: &NodeTable, csv_path: &Path) -> Result<()> {
        // Use the Memgraph mount point path - just the filename is needed
        // since the volume is mounted at /import in Memgraph
        let filename = csv_path
            .file_name()
            .context("Invalid CSV path")?
            .to_string_lossy();
        let memgraph_csv_path = format!("{}/{}", self.import_dir, filename);

        // Build property list
        let properties: Vec<String> = table
            .columns
            .iter()
            .map(|col| {
                let value = format!("line.{}", col.name);
                // Handle type conversions - check if data type contains numeric types
                let data_type_str = format!("{:?}", col.data_type);
                let converted = if data_type_str.contains("Int") || data_type_str.contains("UInt") {
                    format!("toInteger({})", value)
                } else {
                    value
                };
                format!("{}: {}", col.name, converted)
            })
            .collect();

        let query = format!(
            "LOAD CSV FROM '{}' WITH HEADER AS line
             CREATE (n:{} {{ {} }})",
            memgraph_csv_path,
            table.name,
            properties.join(", ")
        );

        self.connection.execute_ddl(&query)?;
        Ok(())
    }

    /// Import relationships from CSV file
    fn import_relationships_from_csv(
        &mut self,
        rel_name: &str,
        from_node_type: &str,
        to_node_type: &str,
        csv_path: &Path,
    ) -> Result<()> {
        // Use the Memgraph mount point path - just the filename is needed
        // since the volume is mounted at /import in Memgraph
        let filename = csv_path
            .file_name()
            .context("Invalid CSV path")?
            .to_string_lossy();
        let memgraph_csv_path = format!("{}/{}", self.import_dir, filename);

        let query = format!(
            "LOAD CSV FROM '{}' WITH HEADER AS line
             MATCH (from:{} {{ id: toInteger(line.FROM) }})
             MATCH (to:{} {{ id: toInteger(line.TO) }})
             CREATE (from)-[:{}]->(to)",
            memgraph_csv_path, from_node_type, to_node_type, rel_name
        );

        self.connection.execute_ddl(&query)?;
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
