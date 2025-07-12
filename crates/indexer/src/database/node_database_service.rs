use crate::database::types::{
    FromKuzuNode, KuzuNodeType, NodeCounts, QuoteEscape, RelationshipCounts,
    Query, QueryNoop, QueryGeneratorResult
};
use database::graph::{RelationshipType, RelationshipTypeMapping};
use database::kuzu::{connection::KuzuConnection, types::DatabaseError};
use kuzu::Database;

pub struct NodeDatabaseService<'a> {
    database: &'a Database,
    query_generator: QueryGenerator,
}

pub struct QueryGenerator {}

impl QueryGenerator {
    pub fn new() -> Self {
        Self {}
    }

    // HELPERS
    fn build_values_str<T: std::fmt::Display + QuoteEscape>(&self, values: &[T]) -> String {
        values
        .iter()
        .map(|val| {
            if val.needs_quotes() {
                format!("'{val}'")
            } else {
                format!("{val}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
    }

    pub fn delete_by<T: std::fmt::Display + QuoteEscape>(
        &self,
        node_type: KuzuNodeType,
        column: &str,
        values: &[T],
    ) -> QueryGeneratorResult {
        if values.is_empty() {
            return (QueryNoop::No, String::new());
        }
        let values_str = self.build_values_str(values);
        (QueryNoop::Yes, format!(
            "MATCH (n:{}) WHERE n.{column} IN [{values_str}] DETACH DELETE n",
            node_type.as_str(),
        ))
    }

    pub fn get_by<T: std::fmt::Display + QuoteEscape, R: FromKuzuNode>(
        &self,
        node_type: KuzuNodeType,
        column: &str,
        values: &[T],
    ) -> QueryGeneratorResult {
        if values.is_empty() {
            return (QueryNoop::No, String::new());
        }
        let values_str = self.build_values_str(values);
        (QueryNoop::Yes, format!(
            "MATCH (n:{}) WHERE n.{column} IN [{values_str}] RETURN n",
            node_type.as_str(),
        ))
    }

    pub fn agg_node_by<R: FromKuzuNode>(
        &self,
        agg_func: &str,
        field: &str,
    ) -> QueryGeneratorResult {
        (QueryNoop::Yes, format!(
            "MATCH (n:{}) RETURN {}(n.{})",
            R::name(),
            agg_func,
            field
        ))
    }

    pub fn count_nodes<R: FromKuzuNode>(
        &self,
    ) -> QueryGeneratorResult {
        (QueryNoop::Yes, format!(
            "MATCH (n:{}) RETURN COUNT(n)",
            R::name()
        ))
    }

    pub fn count_nodes_by<T: std::fmt::Display + QuoteEscape>(
        &self,
        node_type: KuzuNodeType,
        field: &str,
        values: &[T],
    ) -> QueryGeneratorResult {
        if values.is_empty() {
            return (QueryNoop::No, String::new());
        }
        let values_str = self.build_values_str(values);
        (QueryNoop::Yes, format!(
            "MATCH (n:{}) WHERE n.{field} IN [{values_str}] RETURN COUNT(n)",
            node_type.as_str()
        ))
    }

    pub fn get_all<R: FromKuzuNode>(
        &self,
        kuzu_node_type: KuzuNodeType,
    ) -> QueryGeneratorResult {
        (QueryNoop::Yes, format!("MATCH (n:{}) RETURN n", kuzu_node_type.as_str()))
    }

}

impl<'a> NodeDatabaseService<'a> {
    pub fn new(database: &'a Database) -> Self {
        let query_generator = QueryGenerator::new();
        Self { database, query_generator }
    }

    fn get_connection(&self) -> KuzuConnection {
        match KuzuConnection::new(self.database) {
            Ok(connection) => connection,
            Err(connection_error) => {
                panic!("Failed to create database connection: {connection_error}");
            }
        }
    }

    fn iter_query_result<R: FromKuzuNode>(&self, query_result: kuzu::QueryResult) -> Vec<R> {
        let mut nodes = Vec::new();
        for row in query_result {
            nodes.push(R::from_kuzu_node(row.first().unwrap()));
        }
        nodes
    }

    fn get_scalar_query_result(&self, mut result: kuzu::QueryResult) -> Option<u64> {
        result.next()?.first().and_then(|value| match value {
            kuzu::Value::Int64(v) => Some(*v as u64),
            kuzu::Value::UInt32(v) => Some(*v as u64),
            _ => None,
        })
    }

    /// Delete nodes from a table by a column value
    pub fn delete_by<T: std::fmt::Display + QuoteEscape>(
        &self,
        node_type: KuzuNodeType,
        column: &str,
        values: &[T],
    ) -> Result<(), DatabaseError> {
        match self.query_generator.delete_by(node_type, column, values) {
            (QueryNoop::No, query) => {
                self.get_connection().execute_ddl(&query)?;
                Ok(())
            }
            (QueryNoop::Yes, _) => Ok(()),
        }
    }

    pub fn get_by<T: std::fmt::Display + QuoteEscape, R: FromKuzuNode>(
        &self,
        node_type: KuzuNodeType,
        column: &str,
        values: &[T],
    ) -> Result<Vec<R>, DatabaseError> {
        match self.query_generator.get_by::<T, R>(node_type, column, values) {
            (QueryNoop::Yes, query) => {
                let connection = self.get_connection();
                let result = connection.query(&query)?;
                Ok(self.iter_query_result(result))
            }
            (QueryNoop::No, _) => Ok(Vec::new()),
        }
    }

    pub fn agg_node_by<R: FromKuzuNode>(
        &self,
        agg_func: &str,
        field: &str,
    ) -> Result<u64, Option<DatabaseError>> {
        let (_, query) = self.query_generator.agg_node_by::<R>(agg_func, field);
        let connection = self.get_connection();
        match connection.query(&query) {
            Ok(result) => {
                self.get_scalar_query_result(result)
                    .map(|v| v as u64)
                    .ok_or(None)
            }
            Err(e) => Err(Some(e)),
        }
    }

    pub fn count_nodes<R: FromKuzuNode>(&self) -> i64 {
        let (_, query) = self.query_generator.count_nodes::<R>();
        let connection = self.get_connection();
        match connection.query(&query) {
            Ok(result) => {
                self.get_scalar_query_result(result)
                    .map(|v| v as i64)
                    .unwrap_or(0)
            }
            Err(_) => 0,
        }
    }

    pub fn count_node_by<T: std::fmt::Display + QuoteEscape>(
        &self,
        node_type: KuzuNodeType,
        field: &str,
        values: &[T],
    ) -> Result<i64, Option<DatabaseError>> {
        match self.query_generator.count_nodes_by::<T>(node_type, field, values) {
            (QueryNoop::No, _) => Ok(0),
            (QueryNoop::Yes, query) => {
                let connection = self.get_connection();
                let result = connection.query(&query)?;
                self.get_scalar_query_result(result)
                    .map(|v| v as i64)
                    .ok_or(None)
            }
        }
    }

    pub fn get_all<R: FromKuzuNode>(
        &self,
        kuzu_node_type: KuzuNodeType,
    ) -> Result<Vec<R>, DatabaseError> {
        match self.query_generator.get_all::<R>(kuzu_node_type) {
            (QueryNoop::Yes, query) => {
                let connection = self.get_connection();
                let result = connection.query(&query)?;
                Ok(self.iter_query_result(result))
            }
            (QueryNoop::No, _) => Ok(Vec::new()),
        }
    }

    /// Get node counts (for database verification)
    pub fn get_node_counts(&self) -> Result<NodeCounts, DatabaseError> {
        let connection = self.get_connection();
        let mut directory_count = 0;
        let mut file_count = 0;
        let mut definition_count = 0;

        // Count directory nodes
        let query = "MATCH (n:DirectoryNode) RETURN count(n)";
        if let Ok(mut result) = connection.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    directory_count = *count as u32;
                }
            }
        }

        // Count file nodes
        let query = "MATCH (n:FileNode) RETURN count(n)";
        if let Ok(mut result) = connection.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    file_count = *count as u32;
                }
            }
        }

        // Count definition nodes
        let query = "MATCH (n:DefinitionNode) RETURN count(n)";
        if let Ok(mut result) = connection.query(query) {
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

    /// Get relationship counts (for database verification)
    pub fn get_relationship_counts(&self) -> Result<RelationshipCounts, DatabaseError> {
        let connection = self.get_connection();
        let mut directory_relationships = 0;
        let mut file_relationships = 0;
        let mut definition_relationships = 0;

        // Count directory relationships
        let query = "MATCH ()-[r:DIRECTORY_RELATIONSHIPS]->() RETURN count(r)";
        if let Ok(mut result) = connection.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    directory_relationships = *count as u32;
                }
            }
        }

        // Count file relationships
        let query = "MATCH ()-[r:FILE_RELATIONSHIPS]->() RETURN count(r)";
        if let Ok(mut result) = connection.query(query) {
            if let Some(row) = result.next() {
                if let Some(kuzu::Value::Int64(count)) = row.first() {
                    file_relationships = *count as u32;
                }
            }
        }

        // Count definition relationships
        let query = "MATCH ()-[r:DEFINITION_RELATIONSHIPS]->() RETURN count(r)";
        if let Ok(mut result) = connection.query(query) {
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

    /// Count relationships of a specific type
    pub fn count_relationships_of_type(&self, relationship_type: RelationshipType) -> i64 {
        let connection = self.get_connection();

        // Get the relationship label based on the type
        let (rel_label, _type_id) = match relationship_type {
            RelationshipType::DirContainsDir | RelationshipType::DirContainsFile => {
                ("DIRECTORY_RELATIONSHIPS", relationship_type.as_str())
            }
            RelationshipType::FileDefines => ("FILE_RELATIONSHIPS", relationship_type.as_str()),
            _ => {
                // All other types are definition relationships
                ("DEFINITION_RELATIONSHIPS", relationship_type.as_str())
            }
        };

        let query = format!(
            "MATCH (from)-[r:{}]->(to) WHERE r.type = {} RETURN COUNT(DISTINCT [from, to])",
            rel_label,
            RelationshipTypeMapping::new().get_type_id(relationship_type)
        );

        let mut result = match connection.query(&query) {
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

    /// Count relationships of a specific node type
    pub fn count_relationships_of_node_type(&self, node_type: KuzuNodeType) -> i64 {
        let connection = self.get_connection();

        // Get the relationship label based on the type
        let (rel_label, _type_id) = match node_type {
            KuzuNodeType::DirectoryNode => ("DIRECTORY_RELATIONSHIPS", node_type.as_str()),
            KuzuNodeType::FileNode => ("FILE_RELATIONSHIPS", node_type.as_str()),
            KuzuNodeType::DefinitionNode => ("DEFINITION_RELATIONSHIPS", node_type.as_str()),
        };

        let query = format!("MATCH (from)-[r:{rel_label}]->(to) RETURN COUNT(DISTINCT [from, to])");

        let mut result = match connection.query(&query) {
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
}
