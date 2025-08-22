use crate::kuzu::connection::KuzuConnection;
use crate::kuzu::types::DatabaseError;
use kuzu::Database;
use tracing::{info, warn};
use crate::schema::types::{SchemaStats, NodeTable, RelationshipTable};
use crate::schema::init::{NODE_TABLES, RELATIONSHIP_TABLES};

/// Manages database schema creation and operations
pub struct SchemaManager<'a> {
    database: &'a Database,
}

impl<'a> SchemaManager<'a> {
    pub fn new(database: &'a Database) -> Self {
        Self { database }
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
            if !connection.table_exists(&table.name)? {
                return Ok(false);
            }
        }
        for table in RELATIONSHIP_TABLES.iter() {
            if !connection.table_exists(&table.name)? {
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
        let columns_str = table
            .columns
            .iter()
            .map(|col| {
                let mut col_def = format!("{} {}", col.name, col.data_type);
                if col.is_primary_key {
                    col_def.push_str(" PRIMARY KEY");
                }
                col_def
            })
            .collect::<Vec<_>>()
            .join(", ");

        let query = format!(
            "CREATE NODE TABLE IF NOT EXISTS {} ({})",
            table.name, columns_str
        );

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
        let mut query = format!("CREATE REL TABLE IF NOT EXISTS {} (", table.name);

        // Handle multiple FROM-TO pairs if specified
        if let Some(pairs) = &table.from_to_pairs {
            let from_to_clauses = pairs
                .iter()
                .map(|(from, to)| format!("FROM {from} TO {to}"))
                .collect::<Vec<_>>()
                .join(", ");
            query.push_str(&from_to_clauses);
        } else if let (Some(from), Some(to)) = (&table.from_table, &table.to_table) {
            // Use single FROM-TO for backward compatibility
            query.push_str(&format!("FROM {from} TO {to}"));
        } else {
            return Err(DatabaseError::InitializationFailed(format!(
                "RelationshipTable {} must have either from_to_pairs or both from_table and to_table specified",
                table.name
            )));
        }

        if !table.columns.is_empty() {
            let columns_str = table
                .columns
                .iter()
                .map(|col| format!("{} {}", col.name, col.data_type))
                .collect::<Vec<_>>()
                .join(", ");
            query.push_str(&format!(", {columns_str}"));
        }

        query.push(')');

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
            let file_path = std::path::Path::new(parquet_dir).join(&table.parquet_filename);
            if file_path.exists() {
                info!("Importing {} from {}", table.name, file_path.display());
                transaction_conn
                    .copy_nodes_from_parquet(&table.name, file_path.to_str().unwrap())?;
            } else {
                warn!(
                    "Parquet file not found: {}, skipping import",
                    file_path.display()
                );
            }
        }

        Ok(())
    }

    /// Import consolidated relationship data from Parquet files
    fn import_relationships(
        &self,
        transaction_conn: &KuzuConnection,
        parquet_dir: &str,
    ) -> Result<(), DatabaseError> {
        // Import directory-to-directory relationships
        let dir_to_dir_file =
            std::path::Path::new(parquet_dir).join("directory_to_directory_relationships.parquet");
        if dir_to_dir_file.exists() {
            match transaction_conn.copy_relationships_from_parquet(
                "DIRECTORY_RELATIONSHIPS",
                dir_to_dir_file.to_str().unwrap(),
                Some("DirectoryNode"),
                Some("DirectoryNode"),
            ) {
                Ok(_) => info!(
                    "Successfully imported DIRECTORY_RELATIONSHIPS (DirectoryNode -> DirectoryNode)"
                ),
                Err(e) => warn!(
                    "Failed to import DirectoryNode->DirectoryNode relationships: {}",
                    e
                ),
            }
        }

        // Import directory-to-file relationships
        let dir_to_file_file =
            std::path::Path::new(parquet_dir).join("directory_to_file_relationships.parquet");
        if dir_to_file_file.exists() {
            match transaction_conn.copy_relationships_from_parquet(
                "DIRECTORY_RELATIONSHIPS",
                dir_to_file_file.to_str().unwrap(),
                Some("DirectoryNode"),
                Some("FileNode"),
            ) {
                Ok(_) => info!(
                    "Successfully imported DIRECTORY_RELATIONSHIPS (DirectoryNode -> FileNode)"
                ),
                Err(e) => warn!(
                    "Failed to import DirectoryNode->FileNode relationships: {}",
                    e
                ),
            }
        }

        // Import file-to-definition relationships
        let file_to_def_file =
            std::path::Path::new(parquet_dir).join("file_to_definition_relationships.parquet");
        if file_to_def_file.exists() {
            match transaction_conn.copy_relationships_from_parquet(
                "FILE_RELATIONSHIPS",
                file_to_def_file.to_str().unwrap(),
                Some("FileNode"),
                Some("DefinitionNode"),
            ) {
                Ok(_) => {
                    info!("Successfully imported FILE_RELATIONSHIPS (FileNode -> DefinitionNode)")
                }
                Err(e) => warn!(
                    "Failed to import FileNode->DefinitionNode relationships: {}",
                    e
                ),
            }
        }

        // Import file-to-imported-symbol relationships
        let file_to_imported_symbol_file =
            std::path::Path::new(parquet_dir).join("file_to_imported_symbol_relationships.parquet");
        if file_to_imported_symbol_file.exists() {
            match transaction_conn.copy_relationships_from_parquet(
                "FILE_RELATIONSHIPS",
                file_to_imported_symbol_file.to_str().unwrap(),
                Some("FileNode"),
                Some("ImportedSymbolNode"),
            ) {
                Ok(_) => info!(
                    "Successfully imported FILE_RELATIONSHIPS (FileNode -> ImportedSymbolNode)"
                ),
                Err(e) => warn!(
                    "Failed to import FileNode->ImportedSymbolNode relationships: {}",
                    e
                ),
            }
        }

        // Import definition-to-definition relationships
        let def_to_def_file = std::path::Path::new(parquet_dir)
            .join("definition_to_definition_relationships.parquet");
        if def_to_def_file.exists() {
            match transaction_conn.copy_relationships_from_parquet(
                "DEFINITION_RELATIONSHIPS",
                def_to_def_file.to_str().unwrap(),
                Some("DefinitionNode"),
                Some("DefinitionNode"),
            ) {
                Ok(_) => {
                    info!(
                        "Successfully imported DEFINITION_RELATIONSHIPS (DefinitionNode -> DefinitionNode)"
                    )
                }
                Err(e) => warn!(
                    "Failed to import DefinitionNode->DefinitionNode relationships: {}",
                    e
                ),
            }
        }

        // Import definition-to-imported-symbol relationships
        let def_to_import_file = std::path::Path::new(parquet_dir)
            .join("definition_to_imported_symbol_relationships.parquet");
        if def_to_import_file.exists() {
            match transaction_conn.copy_relationships_from_parquet(
                "DEFINITION_RELATIONSHIPS",
                def_to_import_file.to_str().unwrap(),
                Some("DefinitionNode"),
                Some("ImportedSymbolNode"),
            ) {
                Ok(_) => {
                    info!(
                        "Successfully imported DEFINITION_RELATIONSHIPS (DefinitionNode -> ImportedSymbolNode)"
                    )
                }
                Err(e) => warn!(
                    "Failed to import DefinitionNode->ImportedSymbolNode relationships: {}",
                    e
                ),
            }
        }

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

