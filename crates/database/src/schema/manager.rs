use crate::kuzu::connection::KuzuConnection;
use crate::kuzu::types::DatabaseError;
use crate::kuzu::types::QueryNoop;
use crate::querying::query_builder::QueryBuilder;
use crate::schema::init::{NODE_TABLES, RELATIONSHIP_TABLES};
use crate::schema::types::{NodeTable, RelationshipTable, SchemaStats};
use dunce;
use kuzu::Database;
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::record::RowAccessor;
use std::fs;
use std::fs::File;
use std::path::Path;
use tracing::{info, warn};

/// Manages database schema creation and operations
fn sanitize_identifier(input: &str) -> String {
    let mut output = String::new();
    for ch in input.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            output.push(ch);
        } else {
            output.push('_');
        }
    }
    if output.is_empty() {
        "Custom".to_string()
    } else {
        output
    }
}

pub struct SchemaManager<'a> {
    database: &'a Database,
    query_builder: QueryBuilder,
}

impl<'a> SchemaManager<'a> {
    pub fn new(database: &'a Database) -> Self {
        Self {
            database,
            query_builder: QueryBuilder::new(),
        }
    }

    fn get_connection(&self) -> KuzuConnection<'_> {
        match KuzuConnection::new(self.database) {
            Ok(connection) => connection,
            Err(e) => panic!("Failed to create database connection: {e}"),
        }
    }

    /// Check if the schema already exists by looking for key tables
    fn schema_exists(&self) -> Result<bool, DatabaseError> {
        let connection = self.get_connection();
        for table in NODE_TABLES.iter() {
            if !connection.table_exists(table.name)? {
                return Ok(false);
            }
        }
        for table in RELATIONSHIP_TABLES.iter() {
            if !connection.table_exists(table.name)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Initialize the complete schema for the knowledge graph, including creating node and relationship tables
    pub fn initialize_schema(&self) -> Result<(), DatabaseError> {
        info!("Initializing knowledge graph schema...");

        if self.schema_exists()? {
            info!("Schema already exists, skipping creation");
            return Ok(());
        }

        // Setup node tables and relationship tables in a single transaction
        self.get_connection().transaction(|conn| {
            for table in NODE_TABLES.iter() {
                self.create_node_table(conn, table)?;
            }
            for table in RELATIONSHIP_TABLES.iter() {
                self.create_relationship_table(conn, table)?;
            }
            Ok(())
        })?;

        info!("Knowledge graph schema initialized successfully");
        Ok(())
    }

    /// Create a single node table
    fn create_node_table(
        &self,
        transaction_conn: &KuzuConnection,
        table: &NodeTable,
    ) -> Result<(), DatabaseError> {
        let (_, query) = self.query_builder.create_node_table(table);
        info!("Creating node table: {}", table.name);
        transaction_conn.execute_ddl(&query)?;
        info!("Successfully created node table: {}", table.name);
        Ok(())
    }

    /// Create a single relationship table
    fn create_relationship_table(
        &self,
        transaction_conn: &KuzuConnection,
        table: &RelationshipTable,
    ) -> Result<(), DatabaseError> {
        if table.from_to_pairs.is_empty() {
            return Err(DatabaseError::InitializationFailed(format!(
                "RelationshipTable {} must have from_to_pairs specified",
                table.name
            )));
        }
        let (noop, query) = self.query_builder.create_relationship_table(table);
        if noop == QueryNoop::Yes {
            return Ok(());
        }

        info!("Creating relationship table: {}", table.name);
        transaction_conn.execute_ddl(&query)?;
        info!("Successfully created relationship table: {}", table.name);

        Ok(())
    }

    // Verify that the parquet directory exists and is valid, and log the import
    fn _init_import_graph_data(&self, parquet_dir: &str) -> Result<(), DatabaseError> {
        info!(
            "Importing graph data from Parquet files in: {}",
            parquet_dir
        );

        let parquet_path = std::path::Path::new(parquet_dir);
        if !parquet_path.exists() {
            return Err(DatabaseError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Parquet directory not found: {parquet_dir}"),
            )));
        }

        Ok(())
    }

    /// Import graph data from Parquet files
    pub fn import_graph_data(&self, parquet_dir: &str) -> Result<(), DatabaseError> {
        self._init_import_graph_data(parquet_dir)?;
        self.import_nodes_and_relationships(parquet_dir, None)?;
        info!("Successfully imported graph data from Parquet files");
        Ok(())
    }

    // Import graph data with an existing connection, this is used for re-indexing and is for preserving transaction guarantees
    pub fn import_graph_data_with_existing_connection(
        &self,
        parquet_dir: &str,
        existing_connection: &mut KuzuConnection,
    ) -> Result<(), DatabaseError> {
        self._init_import_graph_data(parquet_dir)?;
        self.import_nodes_and_relationships(parquet_dir, Some(existing_connection))?;
        info!("Successfully imported graph data from Parquet files");
        Ok(())
    }

    // Import nodes and relationships in a single transaction
    fn import_nodes_and_relationships(
        &self,
        parquet_dir: &str,
        existing_connection: Option<&mut KuzuConnection>,
    ) -> Result<(), DatabaseError> {
        if let Some(connection) = existing_connection {
            self.import_nodes(connection, parquet_dir)?;
            self.import_relationships(connection, parquet_dir)?;
        } else {
            self.get_connection().transaction(|conn| {
                self.import_nodes(conn, parquet_dir)
                    .expect("Failed to import nodes");
                self.import_relationships(conn, parquet_dir)
                    .expect("Failed to import relationships");
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Import node data from Parquet files
    fn import_nodes(
        &self,
        transaction_conn: &KuzuConnection,
        parquet_dir: &str,
    ) -> Result<(), DatabaseError> {
        for table in NODE_TABLES.iter() {
            let file_path = std::path::Path::new(parquet_dir).join(table.parquet_filename);
            if file_path.exists() {
                // On Windows, `std::fs::canonicalize` can return a UNC path that is not
                // well-handled by some programs. `dunce::canonicalize` is a drop-in
                // replacement that avoids this issue. On other platforms, it's an
                // alias for `std::fs::canonicalize`.
                let canonical_path = dunce::canonicalize(&file_path).map_err(|e| {
                    DatabaseError::Io(std::io::Error::other(format!(
                        "Failed to canonicalize path {}: {}",
                        file_path.display(),
                        e
                    )))
                })?;
                info!("Importing {} from {}", table.name, canonical_path.display());
                transaction_conn
                    .copy_nodes_from_parquet(table.name, canonical_path.to_str().unwrap())
                    .map_err(|e| {
                        warn!("Failed to import {}: {}", table.name, e);
                        e
                    })?;
            } else {
                warn!(
                    "Parquet file not found: {}, skipping import",
                    file_path.display()
                );
            }
        }

        self.import_custom_nodes(transaction_conn, parquet_dir)?;

        Ok(())
    }

    fn import_custom_nodes(
        &self,
        transaction_conn: &KuzuConnection,
        parquet_dir: &str,
    ) -> Result<(), DatabaseError> {
        let mut imported = 0;

        for entry in fs::read_dir(parquet_dir).map_err(|e| {
            DatabaseError::Io(std::io::Error::other(format!(
                "Failed to read parquet directory {}: {}",
                parquet_dir, e
            )))
        })? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }

            let file_name = match path.file_name().and_then(|s| s.to_str()) {
                Some(name) => name,
                None => continue,
            };

            if !file_name.starts_with("custom_nodes_") || !file_name.ends_with(".parquet") {
                continue;
            }

            let label = &file_name["custom_nodes_".len()..file_name.len() - ".parquet".len()];
            let table_name = format!("CustomNode_{}", sanitize_identifier(label));

            if !transaction_conn.table_exists(&table_name)? {
                let ddl = format!(
                    "CREATE NODE TABLE IF NOT EXISTS {} (id UINT32 PRIMARY KEY, key STRING, name STRING, metadata STRING)",
                    table_name
                );
                info!("Creating custom node table: {}", table_name);
                transaction_conn.execute_ddl(&ddl)?;
            }

            let canonical_path = dunce::canonicalize(&path).map_err(|e| {
                DatabaseError::Io(std::io::Error::other(format!(
                    "Failed to canonicalize path {}: {}",
                    path.display(),
                    e
                )))
            })?;

            info!(
                "Importing custom nodes ({}) from {}",
                table_name,
                canonical_path.display()
            );
            transaction_conn
                .copy_nodes_from_parquet(&table_name, canonical_path.to_str().unwrap())?;
            imported += 1;
        }

        if imported > 0 {
            info!("Imported {} custom node tables", imported);
        }

        Ok(())
    }

    fn import_custom_relationships(
        &self,
        transaction_conn: &KuzuConnection,
        parquet_dir: &str,
    ) -> Result<(), DatabaseError> {
        let mut imported = 0;

        for entry in fs::read_dir(parquet_dir).map_err(|e| {
            DatabaseError::Io(std::io::Error::other(format!(
                "Failed to read parquet directory {}: {}",
                parquet_dir, e
            )))
        })? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }

            let file_name = match path.file_name().and_then(|s| s.to_str()) {
                Some(name) => name,
                None => continue,
            };

            if !file_name.starts_with("custom_relationships_") || !file_name.ends_with(".parquet") {
                continue;
            }

            let label =
                &file_name["custom_relationships_".len()..file_name.len() - ".parquet".len()];
            let table_name = format!("CustomRelationship_{}", sanitize_identifier(label));

            let canonical_path = dunce::canonicalize(&path).map_err(|e| {
                DatabaseError::Io(std::io::Error::other(format!(
                    "Failed to canonicalize path {}: {}",
                    path.display(),
                    e
                )))
            })?;

            let Some((from_table, to_table)) =
                self.read_relationship_tables(canonical_path.as_path())?
            else {
                warn!(
                    "Skipping custom relationship import for {} due to empty file",
                    file_name
                );
                continue;
            };

            if !transaction_conn.table_exists(&table_name)? {
                let ddl = format!(
                    "CREATE REL TABLE IF NOT EXISTS {} (FROM {} TO {}, label STRING, properties STRING, from_table STRING, to_table STRING)",
                    table_name, from_table, to_table
                );
                info!("Creating custom relationship table: {}", table_name);
                transaction_conn.execute_ddl(&ddl)?;
            }

            info!(
                "Importing custom relationships ({}) from {}",
                table_name,
                canonical_path.display()
            );
            transaction_conn.copy_relationships_from_parquet(
                &table_name,
                canonical_path.to_str().unwrap(),
                &from_table,
                &to_table,
            )?;
            imported += 1;
        }

        if imported > 0 {
            info!("Imported {} custom relationship tables", imported);
        }

        Ok(())
    }

    fn read_relationship_tables(
        &self,
        path: &Path,
    ) -> Result<Option<(String, String)>, DatabaseError> {
        let file = File::open(path).map_err(|e| {
            DatabaseError::Io(std::io::Error::other(format!(
                "Failed to open parquet file {}: {}",
                path.display(),
                e
            )))
        })?;

        let reader = SerializedFileReader::new(file).map_err(|e| {
            DatabaseError::Io(std::io::Error::other(format!(
                "Failed to read parquet file {}: {}",
                path.display(),
                e
            )))
        })?;

        let mut row_iter = reader.get_row_iter(None).map_err(|e| {
            DatabaseError::Io(std::io::Error::other(format!(
                "Failed to iterate parquet rows {}: {}",
                path.display(),
                e
            )))
        })?;

        if let Some(row) = row_iter.next() {
            let row = row.map_err(|e| {
                DatabaseError::Io(std::io::Error::other(format!(
                    "Failed to read parquet row {}: {}",
                    path.display(),
                    e
                )))
            })?;
            let from_table = row.get_string(2).map(|s| s.to_string()).unwrap_or_default();
            let to_table = row.get_string(3).map(|s| s.to_string()).unwrap_or_default();
            if from_table.is_empty() || to_table.is_empty() {
                return Ok(None);
            }
            Ok(Some((from_table, to_table)))
        } else {
            Ok(None)
        }
    }

    /// Import consolidated relationship data from Parquet files
    fn import_relationships(
        &self,
        transaction_conn: &KuzuConnection,
        parquet_dir: &str,
    ) -> Result<(), DatabaseError> {
        for table in RELATIONSHIP_TABLES.iter() {
            for (from_to_pair, filename) in table.get_parquet_filenames_from_pairs() {
                let (from, to) = from_to_pair;
                let file_path = std::path::Path::new(parquet_dir).join(filename);
                if file_path.exists() {
                    // On Windows, `std::fs::canonicalize` can return a UNC path that is not
                    // well-handled by some programs. `dunce::canonicalize` is a drop-in
                    // replacement that avoids this issue. On other platforms, it's an
                    // alias for `std::fs::canonicalize`.
                    let canonical_path = dunce::canonicalize(&file_path).map_err(|e| {
                        DatabaseError::Io(std::io::Error::other(format!(
                            "Failed to canonicalize path {}: {}",
                            file_path.display(),
                            e
                        )))
                    })?;
                    match transaction_conn.copy_relationships_from_parquet(
                        table.name,
                        canonical_path.to_str().unwrap(),
                        from.name,
                        to.name,
                    ) {
                        Ok(_) => info!(
                            "Successfully imported {} ({} -> {})",
                            table.name, from.name, to.name
                        ),
                        Err(e) => warn!(
                            "Failed to import {} ({} -> {}): {}",
                            table.name, from.name, to.name, e
                        ),
                    }
                } else {
                    warn!(
                        "Parquet file not found for relationship table: {}(path: {}), skipping import",
                        table.name,
                        file_path.display()
                    );
                }
            }
        }

        self.import_custom_relationships(transaction_conn, parquet_dir)?;

        info!("Successfully imported all available consolidated relationship data");
        Ok(())
    }

    /// Get schema statistics
    pub fn get_schema_stats(&self) -> Result<SchemaStats, DatabaseError> {
        let connection = self.get_connection();
        let db_stats = connection.get_database_stats()?;
        let table_names = connection.get_table_names()?;

        Ok(SchemaStats {
            total_tables: db_stats.total_tables,
            node_tables: db_stats.node_tables,
            relationship_tables: db_stats.rel_tables,
            total_nodes: db_stats.total_nodes,
            total_relationships: db_stats.total_relationships,
            table_names,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kuzu::database::KuzuDatabase;

    #[test]
    fn test_schema_stats() -> Result<(), DatabaseError> {
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .init();

        let kuzu_database = KuzuDatabase::new();
        let temp_dir = tempfile::tempdir()?;
        let temp_dir_path = temp_dir.path().to_str().unwrap();
        let dbpath = format!("{}/database.kz", temp_dir_path);
        println!("dbpath: {}", dbpath);

        let database = match kuzu_database.get_or_create_database(&dbpath, None) {
            Some(db) => db,
            None => {
                panic!("Failed to get or create database");
            }
        };

        let schema_manager = SchemaManager::new(&database);
        schema_manager.initialize_schema()?;
        let stats = schema_manager.get_schema_stats().unwrap();
        assert_eq!(stats.total_tables, 8);
        assert_eq!(stats.node_tables, 4);
        assert_eq!(stats.relationship_tables, 4);
        assert_eq!(stats.total_nodes, 0);
        assert_eq!(stats.total_relationships, 0);
        println!("{}", stats);

        Ok(())
    }
}
