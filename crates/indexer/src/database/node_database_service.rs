use crate::database::types::{
    FromKuzuNode, KuzuNodeType, NodeCounts, Query, QueryGeneratorResult, QueryNoop, QuoteEscape,
    RelationshipCounts,
};
use anyhow::Error;
use database::graph::{RelationshipType, RelationshipTypeMapping};
use database::kuzu::{connection::KuzuConnection, types::DatabaseError};
use kuzu::Database;
use std::collections::HashMap;

pub struct NodeDatabaseService<'a> {
    database: &'a Database,
    query_generator: QueryGenerator,
}

pub struct QueryGenerator {
    log_queries: bool,
}

impl QueryGenerator {
    pub fn new() -> Self {
        Self { log_queries: false }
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

    pub fn log_query(&self, query: &str) {
        if self.log_queries {
            println!("Query: {}", query);
        }
    }

    pub fn delete_by<T: std::fmt::Display + QuoteEscape>(
        &self,
        node_type: KuzuNodeType,
        column: &str,
        values: &[T],
    ) -> QueryGeneratorResult {
        if values.is_empty() {
            return (QueryNoop::Yes, String::new());
        }
        let values_str = self.build_values_str(values);
        (
            QueryNoop::No,
            format!(
                "MATCH (n:{}) WHERE n.{column} IN [{values_str}] DETACH DELETE n",
                node_type.as_str(),
            ),
        )
    }

    pub fn get_by<T: std::fmt::Display + QuoteEscape, R: FromKuzuNode>(
        &self,
        node_type: KuzuNodeType,
        column: &str,
        values: &[T],
    ) -> QueryGeneratorResult {
        if values.is_empty() {
            return (QueryNoop::Yes, String::new());
        }
        let values_str = self.build_values_str(values);
        (
            QueryNoop::No,
            format!(
                "MATCH (n:{}) WHERE n.{column} IN [{values_str}] RETURN n",
                node_type.as_str(),
            ),
        )
    }

    pub fn agg_node_by<R: FromKuzuNode>(
        &self,
        agg_func: &str,
        field: &str,
    ) -> QueryGeneratorResult {
        (
            QueryNoop::No,
            format!("MATCH (n:{}) RETURN {}(n.{})", R::name(), agg_func, field),
        )
    }

    pub fn count_nodes<R: FromKuzuNode>(&self) -> QueryGeneratorResult {
        (
            QueryNoop::No,
            format!("MATCH (n:{}) RETURN COUNT(n)", R::name()),
        )
    }

    pub fn count_nodes_by<T: std::fmt::Display + QuoteEscape>(
        &self,
        node_type: KuzuNodeType,
        field: &str,
        values: &[T],
    ) -> QueryGeneratorResult {
        if values.is_empty() {
            return (QueryNoop::Yes, String::new());
        }
        let values_str = self.build_values_str(values);
        (
            QueryNoop::No,
            format!(
                "MATCH (n:{}) WHERE n.{field} IN [{values_str}] RETURN COUNT(n)",
                node_type.as_str()
            ),
        )
    }

    pub fn get_all<R: FromKuzuNode>(&self, kuzu_node_type: KuzuNodeType) -> QueryGeneratorResult {
        (
            QueryNoop::No,
            format!("MATCH (n:{}) RETURN n", kuzu_node_type.as_str()),
        )
    }

    pub fn get_node_counts(&self) -> QueryGeneratorResult {
        (
            QueryNoop::No,
            "
            OPTIONAL MATCH (d:DirectoryNode) 
            WITH count(d) as dir_count
            OPTIONAL MATCH (f:FileNode) 
            WITH dir_count, count(f) as file_count
            OPTIONAL MATCH (def:DefinitionNode)
            RETURN dir_count, file_count, count(def) as def_count
        "
            .to_string(),
        )
    }

    pub fn get_relationship_counts(&self) -> QueryGeneratorResult {
        (
            QueryNoop::No,
            "
            OPTIONAL MATCH ()-[d:DIRECTORY_RELATIONSHIPS]->()
            WITH count(d) as dir_rel_count
            OPTIONAL MATCH ()-[f:FILE_RELATIONSHIPS]->()
            WITH dir_rel_count, count(f) as file_rel_count
            OPTIONAL MATCH ()-[def:DEFINITION_RELATIONSHIPS]->()
            RETURN dir_rel_count, file_rel_count, count(def) as def_rel_count
        "
            .to_string(),
        )
    }

    pub fn count_relationships_of_type(
        &self,
        relationship_type: RelationshipType,
    ) -> QueryGeneratorResult {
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

        (
            QueryNoop::No,
            format!(
                "MATCH (from)-[r:{}]->(to) WHERE r.type = {} RETURN COUNT(DISTINCT [from, to])",
                rel_label,
                RelationshipTypeMapping::new().get_type_id(relationship_type)
            ),
        )
    }

    pub fn count_relationships_of_node_type(
        &self,
        node_type: KuzuNodeType,
    ) -> QueryGeneratorResult {
        // Get the relationship label based on the type
        let (rel_label, _type_id) = match node_type {
            KuzuNodeType::DirectoryNode => ("DIRECTORY_RELATIONSHIPS", node_type.as_str()),
            KuzuNodeType::FileNode => ("FILE_RELATIONSHIPS", node_type.as_str()),
            KuzuNodeType::DefinitionNode => ("DEFINITION_RELATIONSHIPS", node_type.as_str()),
        };
        (
            QueryNoop::No,
            format!("MATCH (from)-[r:{rel_label}]->(to) RETURN COUNT(DISTINCT [from, to])"),
        )
    }
}

impl<'a> NodeDatabaseService<'a> {
    pub fn new(database: &'a Database) -> Self {
        let query_generator = QueryGenerator::new();
        Self {
            database,
            query_generator,
        }
    }

    // HELPERS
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

    fn get_scalar_query_results(
        &self,
        mut result: kuzu::QueryResult,
        columns: Vec<&str>,
    ) -> Option<HashMap<String, u64>> {
        result.next().map(|row| {
            println!("get_scalar_query_results::row: {:?}", row);
            columns
                .into_iter()
                .enumerate()
                .filter_map(|(i, name)| {
                    row.get(i).and_then(|value| match value {
                        kuzu::Value::Int64(v) => Some((name.to_string(), *v as u64)),
                        kuzu::Value::UInt32(v) => Some((name.to_string(), *v as u64)),
                        _ => None,
                    })
                })
                .collect()
        })
    }

    // COMMANDS

    /// Delete nodes from a table by a column value
    pub fn delete_by<T: std::fmt::Display + QuoteEscape>(
        &self,
        node_type: KuzuNodeType,
        column: &str,
        values: &[T],
    ) -> Result<(), DatabaseError> {
        match self.query_generator.delete_by(node_type, column, values) {
            (QueryNoop::No, query) => {
                self.query_generator.log_query(&query);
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
        match self
            .query_generator
            .get_by::<T, R>(node_type, column, values)
        {
            (QueryNoop::No, query) => {
                let connection = self.get_connection();
                self.query_generator.log_query(&query);
                let result = connection.query(&query)?;
                Ok(self.iter_query_result(result))
            }
            (QueryNoop::Yes, _) => Ok(Vec::new()),
        }
    }

    pub fn agg_node_by<R: FromKuzuNode>(
        &self,
        agg_func: &str,
        field: &str,
    ) -> Result<u64, Option<DatabaseError>> {
        let (_, query) = self.query_generator.agg_node_by::<R>(agg_func, field);
        let connection = self.get_connection();
        self.query_generator.log_query(&query);
        match connection.query(&query) {
            Ok(result) => self
                .get_scalar_query_result(result)
                .map(|v| v as u64)
                .ok_or(None),
            Err(e) => Err(Some(e)),
        }
    }

    pub fn count_nodes<R: FromKuzuNode>(&self) -> i64 {
        let (_, query) = self.query_generator.count_nodes::<R>();
        let connection = self.get_connection();
        self.query_generator.log_query(&query);
        match connection.query(&query) {
            Ok(result) => self
                .get_scalar_query_result(result)
                .map(|v| v as i64)
                .unwrap_or(0),
            Err(_) => 0,
        }
    }

    pub fn count_node_by<T: std::fmt::Display + QuoteEscape>(
        &self,
        node_type: KuzuNodeType,
        field: &str,
        values: &[T],
    ) -> Result<i64, Option<DatabaseError>> {
        match self
            .query_generator
            .count_nodes_by::<T>(node_type, field, values)
        {
            (QueryNoop::Yes, _) => Ok(0),
            (QueryNoop::No, query) => {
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
            (QueryNoop::Yes, _) => Ok(Vec::new()),
            (QueryNoop::No, query) => {
                let connection = self.get_connection();
                self.query_generator.log_query(&query);
                let result = connection.query(&query)?;
                Ok(self.iter_query_result(result))
            }
        }
    }

    /// Get node counts (for database verification)
    pub fn get_node_counts(&self) -> Result<NodeCounts, Error> {
        let connection = self.get_connection();
        let (_, query) = self.query_generator.get_node_counts();
        self.query_generator.log_query(&query);
        match connection.query(&query) {
            Ok(result) => {
                match self
                    .get_scalar_query_results(result, vec!["dir_count", "file_count", "def_count"])
                {
                    Some(counts) => Ok(NodeCounts {
                        directory_count: counts["dir_count"] as u32,
                        file_count: counts["file_count"] as u32,
                        definition_count: counts["def_count"] as u32,
                    }),
                    None => Err(Error::msg("No node counts found")),
                }
            }
            Err(_) => Err(Error::msg("No node counts found")),
        }
    }

    /// Get relationship counts (for database verification)
    pub fn get_relationship_counts(&self) -> Result<RelationshipCounts, Error> {
        let connection = self.get_connection();
        let (_, query) = self.query_generator.get_relationship_counts();
        self.query_generator.log_query(&query);
        match connection.query(&query) {
            Ok(result) => {
                match self.get_scalar_query_results(
                    result,
                    vec!["dir_rel_count", "file_rel_count", "def_rel_count"],
                ) {
                    Some(counts) => Ok(RelationshipCounts {
                        directory_relationships: counts["dir_rel_count"] as u32,
                        file_relationships: counts["file_rel_count"] as u32,
                        definition_relationships: counts["def_rel_count"] as u32,
                    }),
                    None => Err(Error::msg("No relationship counts found")),
                }
            }
            Err(_) => Err(Error::msg("No relationship counts found")),
        }
    }

    /// Count relationships of a specific type
    pub fn count_relationships_of_type(&self, relationship_type: RelationshipType) -> i64 {
        let connection = self.get_connection();
        let (_, query) = self
            .query_generator
            .count_relationships_of_type(relationship_type);
        self.query_generator.log_query(&query);
        match connection.query(&query) {
            Ok(result) => self
                .get_scalar_query_result(result)
                .map(|v| v as i64)
                .unwrap_or(0),
            Err(_) => 0,
        }
    }

    /// Count relationships of a specific node type
    pub fn count_relationships_of_node_type(&self, node_type: KuzuNodeType) -> i64 {
        let connection = self.get_connection();
        let (_, query) = self
            .query_generator
            .count_relationships_of_node_type(node_type);
        self.query_generator.log_query(&query);
        match connection.query(&query) {
            Ok(result) => self
                .get_scalar_query_result(result)
                .map(|v| v as i64)
                .unwrap_or(0),
            Err(_) => 0,
        }
    }
}
