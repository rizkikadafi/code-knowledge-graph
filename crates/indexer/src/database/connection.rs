use crate::database::DatabaseConfig;
use kuzu::{Connection, Database, QueryResult, SystemConfig};
use std::path::Path;
use thiserror::Error;
use tracing::{debug, info};

#[derive(Error, Debug)]
pub enum DatabaseError {
    #[error("Kuzu error: {0}")]
    Kuzu(#[from] kuzu::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Failed to execute query: {query}. Error: {error}")]
    QueryExecutionError { query: String, error: kuzu::Error },
    #[error("Failed to check existing schema state: {0}")]
    SchemaCheckFailed(kuzu::Error),
    #[error("Database initialization failed: {0}")]
    InitializationFailed(String),
    #[error("Connection closed or invalid")]
    ConnectionClosed,
    #[error("Prepared statement error: {0}")]
    PreparedStatementError(String),
}

pub type DbResult<T> = Result<T, DatabaseError>;

/// Manages Kuzu database connections and operations
pub struct KuzuConnection<'db> {
    connection: Connection<'db>,
    database_path: String,
}

pub enum KuzuNodeType {
    DirectoryNode,
    FileNode,
    DefinitionNode,
}

impl KuzuNodeType {
    pub fn as_str(&self) -> &str {
        match self {
            KuzuNodeType::DirectoryNode => "DirectoryNode",
            KuzuNodeType::FileNode => "FileNode",
            KuzuNodeType::DefinitionNode => "DefinitionNode",
        }
    }
}

impl<'db> KuzuConnection<'db> {
    /// Create a new Kuzu database connection
    pub fn new(database: &'db Database, database_path: String) -> DbResult<Self> {
        info!("Creating Kuzu database connection");
        let connection = Connection::new(database)?;
        info!("Successfully created Kuzu database connection");

        Ok(Self {
            connection,
            database_path,
        })
    }

    /// Create a database from configuration
    pub fn create_database(config: DatabaseConfig) -> DbResult<Database> {
        info!(
            "Creating Kuzu database from config at: {}",
            config.database_path
        );

        // Delete existing database if it exists to start fresh
        let db_path = Path::new(&config.database_path);
        if db_path.exists() {
            info!("Removing existing database at: {}", config.database_path);
            if db_path.is_dir() {
                std::fs::remove_dir_all(db_path).map_err(|e| {
                    DatabaseError::InitializationFailed(format!(
                        "Failed to remove existing database directory: {e}"
                    ))
                })?;
            } else {
                std::fs::remove_file(db_path).map_err(|e| {
                    DatabaseError::InitializationFailed(format!(
                        "Failed to remove existing database file: {e}"
                    ))
                })?;
            }
        }

        // Create database directory if it doesn't exist
        if let Some(parent) = Path::new(&config.database_path).parent() {
            if !parent.exists() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    DatabaseError::InitializationFailed(format!(
                        "Failed to create database directory: {e}"
                    ))
                })?;
            }
        }

        // Configure system settings
        let mut system_config = SystemConfig::default();

        if let Some(buffer_size) = config.buffer_pool_size {
            system_config = system_config.buffer_pool_size(buffer_size as u64);
        }

        if let Some(compression) = config.enable_compression {
            system_config = system_config.enable_compression(compression);
        }

        if let Some(read_only) = config.read_only {
            system_config = system_config.read_only(read_only);
        }

        if let Some(max_size) = config.max_db_size {
            system_config = system_config.max_db_size(max_size as u64);
        }

        // Create database
        let database = Database::new(&config.database_path, system_config)?;
        info!("Successfully created Kuzu database");

        Ok(database)
    }

    /// Execute a query and return the result
    pub fn query(&self, query: &str) -> DbResult<QueryResult> {
        debug!("Executing query: {}", query);

        self.connection
            .query(query)
            .map_err(|e| DatabaseError::QueryExecutionError {
                query: query.to_string(),
                error: e,
            })
    }

    /// Prepare a statement for repeated execution
    pub fn prepare(&self, query: &str) -> DbResult<kuzu::PreparedStatement> {
        debug!("Preparing statement: {}", query);

        self.connection.prepare(query).map_err(|e| {
            DatabaseError::PreparedStatementError(format!(
                "Failed to prepare statement '{query}': {e}"
            ))
        })
    }

    /// Execute a prepared statement with parameters
    pub fn execute(
        &self,
        statement: &mut kuzu::PreparedStatement,
        params: Vec<(&str, kuzu::Value)>,
    ) -> DbResult<QueryResult> {
        debug!(
            "Executing prepared statement with {} parameters",
            params.len()
        );

        self.connection
            .execute(statement, params)
            .map_err(DatabaseError::Kuzu)
    }

    /// Execute a query that doesn't return results (DDL, DML)
    pub fn execute_ddl(&self, query: &str) -> DbResult<()> {
        debug!("Executing DDL: {}", query);

        let mut result = self.query(query)?;

        // Consume the result to ensure the query executed
        while result.next().is_some() {
            // DDL queries typically don't return data, but we consume any results
        }

        Ok(())
    }

    /// Check if a table exists in the database
    pub fn table_exists(&self, table_name: &str) -> DbResult<bool> {
        let query = "CALL SHOW_TABLES() RETURN *";
        let result = self.query(query)?;

        for row in result {
            if let Some(kuzu::Value::String(existing_table_name)) = row.get(1) {
                // Index 1 contains the table name
                if existing_table_name.eq_ignore_ascii_case(table_name) {
                    return Ok(true);
                }
            }
        }

        Ok(false)
    }

    /// Get all existing table names
    pub fn get_table_names(&self) -> DbResult<Vec<String>> {
        let query = "CALL SHOW_TABLES() RETURN *";
        let result = self.query(query)?;
        let mut table_names = Vec::new();

        for row in result {
            if let Some(kuzu::Value::String(table_name)) = row.get(1) {
                // Index 1 contains the table name
                table_names.push(table_name.to_string());
            }
        }

        Ok(table_names)
    }

    /// Bulk import data from a Parquet file
    pub fn copy_from_parquet(&self, table_name: &str, file_path: &str) -> DbResult<()> {
        let absolute_path = std::path::Path::new(file_path)
            .canonicalize()
            .map_err(DatabaseError::Io)?;

        // For Parquet files, we don't need HEADER option as schema is embedded
        // Schema information is stored in Parquet metadata
        let query = format!("COPY {} FROM '{}'", table_name, absolute_path.display());

        println!("copy_from_parquet::query: {}", query);
        info!("Importing data into {}: {}", table_name, file_path);
        self.execute_ddl(&query)?;
        info!("Successfully imported data into {}", table_name);

        Ok(())
    }

    /// Bulk import relationships from a Parquet file with specific FROM/TO types
    pub fn copy_relationship_from_parquet(
        &self,
        table_name: &str,
        file_path: &str,
        from_table: Option<&str>,
        to_table: Option<&str>,
    ) -> DbResult<()> {
        let absolute_path = std::path::Path::new(file_path)
            .canonicalize()
            .map_err(DatabaseError::Io)?;

        let mut query = format!("COPY {} FROM '{}'", table_name, absolute_path.display());

        println!("copy_relationship_from_parquet::query: {}", query);

        // For Parquet files, only from/to options are needed for relationship tables
        // HEADER is not needed as schema is embedded in Parquet metadata
        let mut options = Vec::new();
        if let Some(from) = from_table {
            options.push(format!("from='{from}'"));
        }

        if let Some(to) = to_table {
            options.push(format!("to='{to}'"));
        }

        if !options.is_empty() {
            let options_str: Vec<&str> = options.iter().map(|s| s.as_str()).collect();
            query.push_str(&format!(" ({})", options_str.join(", ")));
        }

        info!(
            "Importing relationship data into {}: {}",
            table_name, file_path
        );
        self.execute_ddl(&query)?;
        info!(
            "Successfully imported relationship data into {}",
            table_name
        );

        Ok(())
    }

    /// Get database statistics
    pub fn get_database_stats(&self) -> DbResult<DatabaseStats> {
        let table_names = self.get_table_names()?;
        let mut node_tables = 0;
        let mut rel_tables = 0;
        let mut total_nodes = 0;
        let mut total_relationships = 0;

        for table_name in &table_names {
            // Check if it's a node or relationship table by trying to count
            let count_query = format!("MATCH (n:{table_name}) RETURN count(n)");
            if let Ok(mut result) = self.query(&count_query) {
                if let Some(row) = result.next() {
                    if let Some(kuzu::Value::Int64(count)) = row.first() {
                        total_nodes += count;
                        node_tables += 1;
                    }
                }
            } else {
                // Try as relationship table
                let rel_count_query = format!("MATCH ()-[r:{table_name}]-() RETURN count(r)");
                if let Ok(mut result) = self.query(&rel_count_query) {
                    if let Some(row) = result.next() {
                        if let Some(kuzu::Value::Int64(count)) = row.first() {
                            total_relationships += count;
                            rel_tables += 1;
                        }
                    }
                }
            }
        }

        Ok(DatabaseStats {
            total_tables: table_names.len(),
            node_tables,
            rel_tables,
            total_nodes: total_nodes as usize,
            total_relationships: total_relationships as usize,
        })
    }

    /// Get the database path
    pub fn database_path(&self) -> &str {
        &self.database_path
    }

    /// Set query timeout (in milliseconds)
    pub fn set_query_timeout(&self, timeout_ms: u64) {
        self.connection.set_query_timeout(timeout_ms);
    }

    /// Interrupt currently running queries
    pub fn interrupt(&self) -> DbResult<()> {
        self.connection.interrupt().map_err(DatabaseError::Kuzu)
    }

    // TODO: abstract these both out into a trait, trait object, or just a higher order method that takes a closure

    // Knowledge graph specific methods
    pub fn count_node_by_path(&self, node_type: KuzuNodeType, file_paths: &Vec<String>) -> i64 {
        // Build the file paths condition for the query
        let file_paths_str = file_paths
            .iter()
            .map(|path| format!("'{}'", path))
            .collect::<Vec<_>>()
            .join(", ");

        let query = format!(
            "MATCH (n:{}) WHERE n.primary_file_path IN [{file_paths_str}] RETURN COUNT(n)",
            node_type.as_str()
        );

        let mut result = match self.query(&query) {
            Ok(result) => result,
            Err(_) => return 0,
        };

        if let Some(row) = result.next() {
            if let Some(kuzu::Value::Int64(count)) = row.first() {
                *count
            } else {
                0
            }
        } else {
            0
        }
    }

    pub fn count_node_by_fqn(&self, node_type: KuzuNodeType, fqns: &Vec<String>) -> i64 {
        // Build the file paths condition for the query
        let fqns_str = fqns
            .iter()
            .map(|fqn| format!("'{}'", fqn))
            .collect::<Vec<_>>()
            .join(", ");

        let query = format!(
            "MATCH (n:{}) WHERE n.fqn IN [{fqns_str}] RETURN COUNT(n)",
            node_type.as_str()
        );

        let mut result = match self.query(&query) {
            Ok(result) => result,
            Err(_) => return 0,
        };

        if let Some(row) = result.next() {
            if let Some(kuzu::Value::Int64(count)) = row.first() {
                *count
            } else {
                0
            }
        } else {
            0
        }
    }

    /// Get definition nodes by FQN
    pub fn get_definition_nodes_by_fqn(&self, fqns: &[String]) -> DbResult<Vec<DefinitionNodeResult>> {
        let fqns_str = fqns
            .iter()
            .map(|fqn| format!("'{}'", fqn))
            .collect::<Vec<_>>()
            .join(", ");

        let query = format!(
            "MATCH (n:DefinitionNode) WHERE n.fqn IN [{}] RETURN n.id, n.fqn, n.name, n.definition_type, n.primary_file_path, n.total_locations",
            fqns_str
        );

        let mut result = self.query(&query)?;
        let mut nodes = Vec::new();

        while let Some(row) = result.next() {
            let id = row.get(0).and_then(|v| if let kuzu::Value::UInt32(id) = v { Some(*id) } else { None }).unwrap_or(0);
            let fqn = row.get(1).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let name = row.get(2).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let definition_type = row.get(3).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let primary_file_path = row.get(4).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let total_locations = row.get(5).and_then(|v| if let kuzu::Value::Int32(count) = v { Some(*count) } else { None }).unwrap_or(0);

            nodes.push(DefinitionNodeResult {
                id,
                fqn,
                name,
                definition_type,
                primary_file_path,
                total_locations,
            });
        }

        Ok(nodes)
    }

    /// Get file nodes by paths
    pub fn get_file_nodes_by_paths(&self, paths: &[String]) -> DbResult<Vec<FileNodeResult>> {
        let paths_str = paths
            .iter()
            .map(|path| format!("'{}'", path))
            .collect::<Vec<_>>()
            .join(", ");

        let query = format!(
            "MATCH (n:FileNode) WHERE n.path IN [{}] RETURN n.id, n.path, n.language, n.name",
            paths_str
        );

        let mut result = self.query(&query)?;
        let mut nodes = Vec::new();

        while let Some(row) = result.next() {
            let id = row.get(0).and_then(|v| if let kuzu::Value::UInt32(id) = v { Some(*id) } else { None }).unwrap_or(0);
            let path = row.get(1).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let language = row.get(2).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let name = row.get(3).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();

            nodes.push(FileNodeResult {
                id,
                path,
                language,
                name,
            });
        }

        Ok(nodes)
    }

    /// Get file-definition relationships for specific definition FQNs
    pub fn get_file_definition_relationships(&self, definition_fqns: &[String]) -> DbResult<Vec<RelationshipResult>> {
        // First get the definition IDs
        let definition_nodes = self.get_definition_nodes_by_fqn(definition_fqns)?;
        let def_ids: Vec<String> = definition_nodes.iter().map(|n| n.id.to_string()).collect();

        if def_ids.is_empty() {
            return Ok(Vec::new());
        }

        let def_ids_str = def_ids.join(", ");

        let query = format!(
            "MATCH (f:FileNode)-[r:FILE_RELATIONSHIPS]->(d:DefinitionNode) WHERE d.id IN [{}] RETURN f.id, f.path, d.id, d.fqn, r.type",
            def_ids_str
        );

        let mut result = self.query(&query)?;
        let mut relationships = Vec::new();

        while let Some(row) = result.next() {
            let source_id = row.get(0).and_then(|v| if let kuzu::Value::UInt32(id) = v { Some(*id) } else { None }).unwrap_or(0);
            let source_path = row.get(1).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let target_id = row.get(2).and_then(|v| if let kuzu::Value::UInt32(id) = v { Some(*id) } else { None }).unwrap_or(0);
            let target_fqn = row.get(3).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let relationship_type = row.get(4).and_then(|v| if let kuzu::Value::UInt8(t) = v { Some(*t) } else { None }).unwrap_or(0);

            relationships.push(RelationshipResult {
                source_id,
                source_identifier: source_path,
                target_id,
                target_identifier: target_fqn,
                relationship_type,
            });
        }

        Ok(relationships)
    }

    /// Get definition-definition relationships for specific FQNs
    pub fn get_definition_relationships(&self, from_fqns: &[String]) -> DbResult<Vec<RelationshipResult>> {
        // First get the definition IDs
        let definition_nodes = self.get_definition_nodes_by_fqn(from_fqns)?;
        let def_ids: Vec<String> = definition_nodes.iter().map(|n| n.id.to_string()).collect();

        if def_ids.is_empty() {
            return Ok(Vec::new());
        }

        let def_ids_str = def_ids.join(", ");

        let query = format!(
            "MATCH (from:DefinitionNode)-[r:DEFINITION_RELATIONSHIPS]->(to:DefinitionNode) WHERE from.id IN [{}] RETURN from.id, from.fqn, to.id, to.fqn, r.type",
            def_ids_str
        );

        let mut result = self.query(&query)?;
        let mut relationships = Vec::new();

        while let Some(row) = result.next() {
            let source_id = row.get(0).and_then(|v| if let kuzu::Value::UInt32(id) = v { Some(*id) } else { None }).unwrap_or(0);
            let source_fqn = row.get(1).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let target_id = row.get(2).and_then(|v| if let kuzu::Value::UInt32(id) = v { Some(*id) } else { None }).unwrap_or(0);
            let target_fqn = row.get(3).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let relationship_type = row.get(4).and_then(|v| if let kuzu::Value::UInt8(t) = v { Some(*t) } else { None }).unwrap_or(0);

            relationships.push(RelationshipResult {
                source_id,
                source_identifier: source_fqn,
                target_id,
                target_identifier: target_fqn,
                relationship_type,
            });
        }

        Ok(relationships)
    }

    /// Get directory-file relationships for specific directory paths
    pub fn get_directory_file_relationships(&self, directory_paths: &[String]) -> DbResult<Vec<RelationshipResult>> {
        let paths_str = directory_paths
            .iter()
            .map(|path| format!("'{}'", path))
            .collect::<Vec<_>>()
            .join(", ");

        let query = format!(
            "MATCH (d:DirectoryNode)-[r:DIRECTORY_RELATIONSHIPS]->(target) WHERE d.path IN [{}] RETURN d.id, d.path, target.id, CASE WHEN target:FileNode THEN target.path ELSE target.path END, r.type",
            paths_str
        );

        let mut result = self.query(&query)?;
        let mut relationships = Vec::new();

        while let Some(row) = result.next() {
            let source_id = row.get(0).and_then(|v| if let kuzu::Value::UInt32(id) = v { Some(*id) } else { None }).unwrap_or(0);
            let source_path = row.get(1).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let target_id = row.get(2).and_then(|v| if let kuzu::Value::UInt32(id) = v { Some(*id) } else { None }).unwrap_or(0);
            let target_path = row.get(3).and_then(|v| if let kuzu::Value::String(s) = v { Some(s.clone()) } else { None }).unwrap_or_default();
            let relationship_type = row.get(4).and_then(|v| if let kuzu::Value::UInt8(t) = v { Some(*t) } else { None }).unwrap_or(0);

            relationships.push(RelationshipResult {
                source_id,
                source_identifier: source_path,
                target_id,
                target_identifier: target_path,
                relationship_type,
            });
        }

        Ok(relationships)
    }

    /// Get all nodes count by type
    pub fn get_node_counts(&self) -> DbResult<NodeCounts> {
        let mut directory_count = 0;
        let mut file_count = 0;
        let mut definition_count = 0;

        // Count directory nodes
        let query = "MATCH (n:DirectoryNode) RETURN count(n)";
        if let Ok(mut result) = self.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    directory_count = *count as u32;
                }
            }
        }

        // Count file nodes
        let query = "MATCH (n:FileNode) RETURN count(n)";
        if let Ok(mut result) = self.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    file_count = *count as u32;
                }
            }
        }

        // Count definition nodes
        let query = "MATCH (n:DefinitionNode) RETURN count(n)";
        if let Ok(mut result) = self.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    definition_count = *count as u32;
                }
            }
        }

        Ok(NodeCounts {
            directory_count,
            file_count,
            definition_count,
        })
    }

    /// Get all relationship counts by type
    pub fn get_relationship_counts(&self) -> DbResult<RelationshipCounts> {
        let mut directory_relationships = 0;
        let mut file_relationships = 0;
        let mut definition_relationships = 0;

        // Count directory relationships
        let query = "MATCH ()-[r:DIRECTORY_RELATIONSHIPS]->() RETURN count(r)";
        if let Ok(mut result) = self.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    directory_relationships = *count as u32;
                }
            }
        }

        // Count file relationships
        let query = "MATCH ()-[r:FILE_RELATIONSHIPS]->() RETURN count(r)";
        if let Ok(mut result) = self.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    file_relationships = *count as u32;
                }
            }
        }

        // Count definition relationships
        let query = "MATCH ()-[r:DEFINITION_RELATIONSHIPS]->() RETURN count(r)";
        if let Ok(mut result) = self.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    definition_relationships = *count as u32;
                }
            }
        }

        Ok(RelationshipCounts {
            directory_relationships,
            file_relationships,
            definition_relationships,
        })
    }

}

/// Result structure for definition node queries
#[derive(Debug, Clone)]
pub struct DefinitionNodeResult {
    pub id: u32,
    pub fqn: String,
    pub name: String,
    pub definition_type: String,
    pub primary_file_path: String,
    pub total_locations: i32,
}

/// Result structure for file node queries
#[derive(Debug, Clone)]
pub struct FileNodeResult {
    pub id: u32,
    pub path: String,
    pub language: String,
    pub name: String,
}

/// Result structure for relationship queries
#[derive(Debug, Clone)]
pub struct RelationshipResult {
    pub source_id: u32,
    pub source_identifier: String,
    pub target_id: u32,
    pub target_identifier: String,
    pub relationship_type: u8,
}

/// Node counts structure
#[derive(Debug, Clone)]
pub struct NodeCounts {
    pub directory_count: u32,
    pub file_count: u32,
    pub definition_count: u32,
}

/// Relationship counts structure
#[derive(Debug, Clone)]
pub struct RelationshipCounts {
    pub directory_relationships: u32,
    pub file_relationships: u32,
    pub definition_relationships: u32,
}

/// Database statistics
#[derive(Debug, Clone)]
pub struct DatabaseStats {
    pub total_tables: usize,
    pub node_tables: usize,
    pub rel_tables: usize,
    pub total_nodes: usize,
    pub total_relationships: usize,
}

impl std::fmt::Display for DatabaseStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Database Stats: {} tables ({} node, {} rel), {} nodes, {} relationships",
            self.total_tables,
            self.node_tables,
            self.rel_tables,
            self.total_nodes,
            self.total_relationships
        )
    }
}
