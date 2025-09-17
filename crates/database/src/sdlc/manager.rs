use crate::kuzu::connection::KuzuConnection;
use crate::kuzu::types::DatabaseError;
use crate::querying::query_builder::QueryBuilder;
use crate::sdlc::init::{SDLC_NODE_TABLES, SDLC_RELATIONSHIP_TABLES};
use kuzu::Database;
use tracing::info;

pub struct SdlcSchemaManager<'a> {
    database: &'a Database,
    query_builder: QueryBuilder,
}

impl<'a> SdlcSchemaManager<'a> {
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

    pub fn initialize_schema(&self) -> Result<(), DatabaseError> {
        info!("Initializing SDLC (MR) schema...");

        self.get_connection().transaction(|conn| {
            for table in SDLC_NODE_TABLES.iter() {
                let (_, query) = self.query_builder.create_node_table(table);
                conn.execute_ddl(&query)?;
            }
            for table in SDLC_RELATIONSHIP_TABLES.iter() {
                let (_, query) = self.query_builder.create_relationship_table(table);
                conn.execute_ddl(&query)?;
            }
            Ok(())
        })?;

        info!("SDLC schema initialized successfully");
        Ok(())
    }
}


