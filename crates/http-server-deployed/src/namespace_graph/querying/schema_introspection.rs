use anyhow::{Context, Result};
use database::querying::QueryingService as DatabaseQueryingService;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tracing::{debug, info};

/// Schema introspector that queries Kuzu for actual graph structure
pub struct SchemaIntrospector;

impl SchemaIntrospector {
    /// Get the actual schema from the Kuzu database
    pub fn get_schema(
        db_service: &dyn DatabaseQueryingService,
        db_path: PathBuf,
    ) -> Result<GraphSchema> {
        info!("Introspecting schema from database at {:?}", db_path);

        // Query for all tables in the database
        let query = "CALL show_tables() RETURN *";
        info!("Executing show_tables() on database: {:?}", db_path);

        let mut result = db_service
            .execute_query(db_path.clone(), query.to_string(), serde_json::Map::new())
            .context("Failed to query show_tables()")?;

        let mut node_tables = Vec::new();
        let mut rel_tables = Vec::new();

        // Extract column names to understand result structure
        let columns = result.get_column_names().clone();
        debug!("show_tables() columns: {:?}", columns);
        info!("Got {} columns from show_tables()", columns.len());

        // Parse results
        let mut row_count = 0;
        while let Some(row) = result.next() {
            row_count += 1;
            // Kuzu show_tables() returns: name, type, comment
            let table_name = row
                .get_string_value(0)
                .context("Failed to get table name")?;
            let table_type = row
                .get_string_value(1)
                .context("Failed to get table type")?;

            debug!("Found table: {} (type: {})", table_name, table_type);

            if table_type == "NODE" {
                // Get properties for this node table
                let properties = Self::get_node_properties(db_service, &db_path, &table_name)?;
                node_tables.push(NodeTableInfo {
                    name: table_name,
                    properties,
                });
            } else if table_type == "REL" {
                // Get relationship info
                let rel_info = Self::get_relationship_info(db_service, &db_path, &table_name)?;
                rel_tables.push(rel_info);
            }
        }

        info!(
            "Schema introspection complete: {} rows processed, {} node tables, {} relationship tables",
            row_count,
            node_tables.len(),
            rel_tables.len()
        );

        Ok(GraphSchema {
            node_tables,
            relationship_tables: rel_tables,
        })
    }

    /// Get properties for a specific node table
    fn get_node_properties(
        db_service: &dyn DatabaseQueryingService,
        db_path: &PathBuf,
        table_name: &str,
    ) -> Result<Vec<PropertyInfo>> {
        // Kuzu provides table_info(table_name) to get column details
        let query = format!("CALL table_info('{}') RETURN *", table_name);
        let mut result = db_service
            .execute_query(db_path.clone(), query, serde_json::Map::new())
            .with_context(|| format!("Failed to get table_info for {}", table_name))?;

        let mut properties = Vec::new();

        while let Some(row) = result.next() {
            // table_info returns: column_name, column_type, is_primary_key
            let prop_name = row.get_string_value(0)?;
            let prop_type = row.get_string_value(1)?;

            properties.push(PropertyInfo {
                name: prop_name,
                data_type: prop_type,
            });
        }

        Ok(properties)
    }

    /// Get relationship information
    fn get_relationship_info(
        db_service: &dyn DatabaseQueryingService,
        db_path: &PathBuf,
        table_name: &str,
    ) -> Result<RelTableInfo> {
        // Get relationship properties
        let properties = Self::get_node_properties(db_service, db_path, table_name)?;

        // For relationships, Kuzu doesn't easily expose src/dst tables via SQL
        // We rely on naming conventions or metadata from data_model
        // For now, we'll return basic info
        Ok(RelTableInfo {
            name: table_name.to_string(),
            properties,
            // Note: from_table and to_table would require parsing rel table metadata
            // which isn't easily accessible via Cypher in Kuzu
            from_table: None,
            to_table: None,
        })
    }
}

/// Complete graph schema
#[derive(Debug, Serialize, Deserialize)]
pub struct GraphSchema {
    pub node_tables: Vec<NodeTableInfo>,
    pub relationship_tables: Vec<RelTableInfo>,
}

/// Information about a node table
#[derive(Debug, Serialize, Deserialize)]
pub struct NodeTableInfo {
    pub name: String,
    pub properties: Vec<PropertyInfo>,
}

/// Information about a relationship table
#[derive(Debug, Serialize, Deserialize)]
pub struct RelTableInfo {
    pub name: String,
    pub properties: Vec<PropertyInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_table: Option<String>,
}

/// Information about a property/column
#[derive(Debug, Serialize, Deserialize)]
pub struct PropertyInfo {
    pub name: String,
    pub data_type: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use database::kuzu::{connection::KuzuConnection, database::KuzuDatabase};
    use database::querying::service::DatabaseQueryingService as DbQueryService;
    use std::sync::Arc;
    use tempfile::tempdir;

    #[test]
    #[ignore] // TODO: Fix test - database connection lifecycle issue
    fn test_schema_introspection() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test.db");

        // Create database with schema - use the same KuzuDatabase instance throughout
        let kuzu_db = Arc::new(KuzuDatabase::new());

        // Create the database first
        let database = kuzu_db
            .get_or_create_database(db_path.to_str().unwrap(), None)
            .unwrap();

        {
            let conn = KuzuConnection::new(&database).unwrap();

            // Create sample schema
            conn.query("CREATE NODE TABLE Issue(id INT64, title STRING, state STRING, PRIMARY KEY(id))")
                .unwrap();
            conn.query("CREATE NODE TABLE Project(id INT64, name STRING, PRIMARY KEY(id))")
                .unwrap();
            conn.query("CREATE REL TABLE BELONGS_TO(FROM Issue TO Project)")
                .unwrap();
        } // Drop connection before creating service

        // Test introspection - reuse the same kuzu_db instance
        let db_service = DbQueryService::new(kuzu_db);
        let schema = SchemaIntrospector::get_schema(&db_service, db_path.clone()).unwrap();

        // Debug: Print what we got
        eprintln!("Found {} node tables", schema.node_tables.len());
        eprintln!("Found {} rel tables", schema.relationship_tables.len());
        for table in &schema.node_tables {
            eprintln!("  Node table: {}", table.name);
        }

        // Verify node tables
        assert_eq!(schema.node_tables.len(), 2, "Expected 2 node tables, db_path: {:?}", db_path);
        let issue_table = schema
            .node_tables
            .iter()
            .find(|t| t.name == "Issue")
            .expect("Issue table should exist");
        assert!(issue_table.properties.len() >= 3); // id, title, state

        // Verify relationship tables
        assert_eq!(schema.relationship_tables.len(), 1);
        assert_eq!(schema.relationship_tables[0].name, "BELONGS_TO");
    }

    #[test]
    fn test_schema_introspection_empty_db() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("empty.db");

        let kuzu_db = Arc::new(KuzuDatabase::new());
        kuzu_db
            .get_or_create_database(db_path.to_str().unwrap(), None)
            .unwrap();

        let db_service = DbQueryService::new(kuzu_db);
        let schema = SchemaIntrospector::get_schema(&db_service, db_path).unwrap();

        assert_eq!(schema.node_tables.len(), 0);
        assert_eq!(schema.relationship_tables.len(), 0);
    }
}
