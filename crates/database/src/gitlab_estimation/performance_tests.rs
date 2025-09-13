use crate::gitlab_estimation::data_generator::{DatasetConfig, GitLabDataGenerator};
use crate::gitlab_estimation::schema::GITLAB_RELATIONSHIP_TABLES;
use crate::gitlab_estimation::schema::*;
use crate::kuzu::{connection::KuzuConnection, database::KuzuDatabase};
use crate::schema::types::{NodeTable, RelationshipTable};
use anyhow::Result;
use std::path::Path;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

pub struct GitLabPerformanceTest {
    database: KuzuDatabase,
    db_path: String,
}

impl GitLabPerformanceTest {
    pub fn new(db_path: &str) -> Result<Self> {
        Ok(Self {
            database: KuzuDatabase::new(),
            db_path: db_path.to_string(),
        })
    }

    /// Run a complete performance estimation test
    pub fn run_estimation_test(
        &self,
        config: &DatasetConfig,
        parquet_dir: &str,
    ) -> Result<PerformanceResults> {
        info!("Starting GitLab performance estimation test");
        info!("Configuration: {:?}", config);
        info!(
            "Estimated total records: {}",
            config.estimate_total_records()
        );

        let mut results = PerformanceResults::new();

        // Step 1+2: Stream generation directly to Parquet to keep memory bounded
        let export_start = Instant::now();
        GitLabDataGenerator::export_dataset_streaming(config, parquet_dir)?;
        results.data_generation_time = Duration::default();
        results.parquet_export_time = export_start.elapsed();
        println!("\n=== Streaming Export Summary ===");
        println!(
            "Parquet export completed in {:?}",
            results.parquet_export_time
        );

        // Step 3: Initialize schema (create fresh DB once and reuse)
        let schema_start = Instant::now();
        self.initialize_gitlab_schema()?;
        results.schema_creation_time = schema_start.elapsed();
        info!(
            "Schema creation completed in {:?}",
            results.schema_creation_time
        );

        // Step 4: Bulk import data (nodes and relationships)
        let import_start = Instant::now();
        self.bulk_import_gitlab_data(parquet_dir)?;
        results.bulk_import_time = import_start.elapsed();
        info!("Bulk import completed in {:?}", results.bulk_import_time);

        // Step 5: Run performance queries
        let query_start = Instant::now();
        results.query_results = self.run_performance_queries()?;
        results.query_execution_time = query_start.elapsed();
        info!(
            "Query execution completed in {:?}",
            results.query_execution_time
        );

        // Step 6: Calculate statistics
        results.calculate_statistics(config);

        info!("Performance test completed successfully");
        Ok(results)
    }

    /// Initialize the GitLab schema in Kuzu
    fn initialize_gitlab_schema(&self) -> Result<()> {
        info!("Initializing GitLab schema");

        let database = self
            .database
            .force_new_database(self.db_path.as_str(), None)
            .ok_or_else(|| anyhow::anyhow!("failed to create database"))?;
        let connection = KuzuConnection::new(&database)?;

        // Create node tables
        for &table in GITLAB_NODE_TABLES.iter() {
            let create_query = self.generate_create_node_table_query(table);
            info!("Creating node table: {}", table.name);
            connection.execute_ddl(&create_query)?;
        }

        // Create relationship tables
        for &table in GITLAB_RELATIONSHIP_TABLES.iter() {
            let create_query = self.generate_create_relationship_table_query(table);
            info!("Creating relationship table: {}", table.name);
            connection.execute_ddl(&create_query)?;
        }

        info!("GitLab schema initialized successfully");
        Ok(())
    }

    /// Generate CREATE TABLE query for node tables
    fn generate_create_node_table_query(&self, table: &NodeTable) -> String {
        let mut columns = Vec::new();

        for column in &table.columns {
            let mut col_def = format!("{} {}", column.name, column.data_type);
            if column.is_primary_key {
                col_def.push_str(" PRIMARY KEY");
            }
            columns.push(col_def);
        }

        format!("CREATE NODE TABLE {}({})", table.name, columns.join(", "))
    }

    /// Generate CREATE TABLE query for relationship tables
    fn generate_create_relationship_table_query(&self, table: &RelationshipTable) -> String {
        let mut parts: Vec<String> = Vec::new();
        for (from, to) in &table.from_to_pairs {
            parts.push(format!("FROM {} TO {}", from.name, to.name));
        }

        let mut query = format!("CREATE REL TABLE {} ({}", table.name, parts.join(", "));
        if !table.columns.is_empty() {
            let cols = table
                .columns
                .iter()
                .map(|c| format!("{} {}", c.name, c.data_type))
                .collect::<Vec<_>>()
                .join(", ");
            query.push_str(&format!(", {}", cols));
        }
        query.push(')');
        query
    }

    /// Bulk import GitLab data from Parquet files
    fn bulk_import_gitlab_data(&self, parquet_dir: &str) -> Result<()> {
        info!("Starting bulk import of GitLab data");

        // Reuse the same database created during schema init
        let database = self
            .database
            .get_or_create_database(self.db_path.as_str(), None)
            .ok_or_else(|| anyhow::anyhow!("failed to open database"))?;
        let connection = KuzuConnection::new(&database)?;

        // Import node tables
        for &table in GITLAB_NODE_TABLES.iter() {
            let file_path = Path::new(parquet_dir).join(table.parquet_filename);
            if file_path.exists() {
                info!("Importing {} from {}", table.name, file_path.display());
                let canonical_path = dunce::canonicalize(&file_path)?;
                connection.copy_nodes_from_parquet(table.name, canonical_path.to_str().unwrap())?;
            } else {
                warn!("Parquet file not found: {}, skipping", file_path.display());
            }
        }

        // Import relationship tables from per-pair parquet files
        for &rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
            for (from_to, filename) in rel_table.get_parquet_filenames_from_pairs() {
                let (from_table, to_table) = from_to;
                let file_path = Path::new(parquet_dir).join(filename);
                if file_path.exists() {
                    info!(
                        "Importing {} ({} -> {}) from {}",
                        rel_table.name,
                        from_table.name,
                        to_table.name,
                        file_path.display()
                    );
                    let canonical_path = dunce::canonicalize(&file_path)?;
                    connection.copy_relationships_from_parquet(
                        rel_table.name,
                        canonical_path.to_str().unwrap(),
                        from_table.name,
                        to_table.name,
                    )?;
                } else {
                    warn!(
                        "Relationship parquet not found: {} ({} -> {}), skipping",
                        file_path.display(),
                        from_table.name,
                        to_table.name
                    );
                }
            }
        }

        info!("All GitLab nodes and relationships imported successfully");
        Ok(())
    }

    /// Run performance queries to test database performance
    fn run_performance_queries(&self) -> Result<Vec<QueryResult>> {
        info!("Running performance queries");

        // Reuse existing database with imported data
        let database = self
            .database
            .get_or_create_database(self.db_path.as_str(), None)
            .ok_or_else(|| anyhow::anyhow!("failed to open database"))?;
        let connection = KuzuConnection::new(&database)?;
        let results = vec![
            // Query 1: Count all nodes
            self.run_timed_query(
                &connection,
                "Count all users",
                "MATCH (u:GitLabUser) RETURN count(u) as user_count",
            )?,
            self.run_timed_query(
                &connection,
                "Count all projects",
                "MATCH (p:GitLabProject) RETURN count(p) as project_count",
            )?,
            self.run_timed_query(
                &connection,
                "Count all issues",
                "MATCH (i:GitLabIssue) RETURN count(i) as issue_count",
            )?,
            self.run_timed_query(
                &connection,
                "Count all merge requests",
                "MATCH (mr:GitLabMergeRequest) RETURN count(mr) as mr_count",
            )?,
            // Query 2: Complex aggregations
            self.run_timed_query(
                &connection,
                "Issues per project",
                "MATCH (i:GitLabIssue)-[:BELONGS_TO_PROJECT]->(p:GitLabProject)
                 RETURN p.name, count(i) as issue_count
                 ORDER BY issue_count DESC
                 LIMIT 10",
            )?,
            self.run_timed_query(
                &connection,
                "Most active users by issues authored",
                "MATCH (i:GitLabIssue)-[:AUTHORED_BY]->(u:GitLabUser)
                 RETURN u.username, count(i) as issues_authored
                 ORDER BY issues_authored DESC
                 LIMIT 10",
            )?,
            // Query 3: Join queries
            self.run_timed_query(
                &connection,
                "Issues with assignees",
                "MATCH (i:GitLabIssue)-[:ASSIGNED_TO]->(u:GitLabUser)
                 RETURN count(i) as assigned_issues_count",
            )?,
            self.run_timed_query(
                &connection,
                "Merge requests that close issues",
                "MATCH (mr:GitLabMergeRequest)-[:CLOSES_ISSUE]->(i:GitLabIssue)
                 RETURN count(mr) as mrs_closing_issues",
            )?,
            // Query 4: Complex path queries
            self.run_timed_query(
                &connection,
                "Issues in milestones",
                "MATCH (i:GitLabIssue)-[:IN_MILESTONE]->(m:GitLabMilestone)
                 RETURN m.title, count(i) as issues_in_milestone
                 ORDER BY issues_in_milestone DESC
                 LIMIT 5",
            )?,
            self.run_timed_query(
                &connection,
                "Epic to issues relationship",
                "MATCH (i:GitLabIssue)-[:IN_EPIC]->(e:GitLabEpic)
                 RETURN e.title, count(i) as issues_in_epic
                 ORDER BY issues_in_epic DESC
                 LIMIT 5",
            )?,
        ];

        info!("Performance queries completed");
        Ok(results)
    }

    /// Run a single query and measure its execution time
    fn run_timed_query(
        &self,
        connection: &KuzuConnection,
        name: &str,
        query: &str,
    ) -> Result<QueryResult> {
        info!("Running query: {}", name);

        let start = Instant::now();
        let result = connection.query(query);
        let duration = start.elapsed();

        match result {
            Ok(query_result) => {
                let row_count = query_result.count();
                info!(
                    "Query '{}' completed in {:?}, returned {} rows",
                    name, duration, row_count
                );

                Ok(QueryResult {
                    name: name.to_string(),
                    query: query.to_string(),
                    execution_time: duration,
                    row_count,
                    success: true,
                    error_message: None,
                })
            }
            Err(e) => {
                error!("Query '{}' failed: {}", name, e);
                Ok(QueryResult {
                    name: name.to_string(),
                    query: query.to_string(),
                    execution_time: duration,
                    row_count: 0,
                    success: false,
                    error_message: Some(e.to_string()),
                })
            }
        }
    }

    /// Run a quick test with small dataset
    pub fn run_quick_test(&self) -> Result<PerformanceResults> {
        let config = DatasetConfig::small();
        let parquet_dir = "gitlab_test_data_small";
        self.run_estimation_test(&config, parquet_dir)
    }

    /// Run a comprehensive test with large dataset
    pub fn run_comprehensive_test(&self) -> Result<PerformanceResults> {
        let config = DatasetConfig::large();
        let parquet_dir = "gitlab_test_data_large";
        self.run_estimation_test(&config, parquet_dir)
    }
}

#[derive(Debug, Clone, Default)]
pub struct PerformanceResults {
    pub data_generation_time: Duration,
    pub parquet_export_time: Duration,
    pub schema_creation_time: Duration,
    pub bulk_import_time: Duration,
    pub query_execution_time: Duration,
    pub query_results: Vec<QueryResult>,
    pub total_records: usize,
    pub records_per_second_generation: f64,
    pub records_per_second_import: f64,
    pub database_size_mb: f64,
}

impl PerformanceResults {
    pub fn new() -> Self {
        Self {
            data_generation_time: Duration::default(),
            parquet_export_time: Duration::default(),
            schema_creation_time: Duration::default(),
            bulk_import_time: Duration::default(),
            query_execution_time: Duration::default(),
            query_results: Vec::new(),
            total_records: 0,
            records_per_second_generation: 0.0,
            records_per_second_import: 0.0,
            database_size_mb: 0.0,
        }
    }

    pub fn calculate_statistics(&mut self, config: &DatasetConfig) {
        self.total_records = config.estimate_total_records();

        if self.data_generation_time.as_secs_f64() > 0.0 {
            self.records_per_second_generation =
                self.total_records as f64 / self.data_generation_time.as_secs_f64();
        }

        if self.bulk_import_time.as_secs_f64() > 0.0 {
            self.records_per_second_import =
                self.total_records as f64 / self.bulk_import_time.as_secs_f64();
        }
    }

    pub fn print_summary(&self) {
        println!("\n=== GitLab Performance Test Results ===");
        println!("Total Records: {}", self.total_records);
        println!(
            "Data Generation: {:?} ({:.0} records/sec)",
            self.data_generation_time, self.records_per_second_generation
        );
        println!("Parquet Export: {:?}", self.parquet_export_time);
        println!("Schema Creation: {:?}", self.schema_creation_time);
        println!(
            "Bulk Import: {:?} ({:.0} records/sec)",
            self.bulk_import_time, self.records_per_second_import
        );
        println!("Query Execution: {:?}", self.query_execution_time);

        println!("\n=== Query Results ===");
        for result in &self.query_results {
            if result.success {
                println!(
                    "{}: {:?} ({} rows)",
                    result.name, result.execution_time, result.row_count
                );
            } else {
                println!(
                    "{}: FAILED - {}",
                    result.name,
                    result
                        .error_message
                        .as_ref()
                        .unwrap_or(&"Unknown error".to_string())
                );
            }
        }

        let total_time = self.data_generation_time
            + self.parquet_export_time
            + self.schema_creation_time
            + self.bulk_import_time
            + self.query_execution_time;
        println!("\nTotal Test Time: {:?}", total_time);
    }
}

#[derive(Debug, Clone)]
pub struct QueryResult {
    pub name: String,
    pub query: String,
    pub execution_time: Duration,
    pub row_count: usize,
    pub success: bool,
    pub error_message: Option<String>,
}

/// Utility function to run a complete estimation test
pub fn run_gitlab_estimation(db_path: &str, config: DatasetConfig) -> Result<PerformanceResults> {
    let test = GitLabPerformanceTest::new(db_path)?;
    let parquet_dir = "gitlab_estimation_data";
    test.run_estimation_test(&config, parquet_dir)
}

/// Run a quick estimation test with small dataset
pub fn run_quick_estimation(db_path: &str) -> Result<PerformanceResults> {
    let test = GitLabPerformanceTest::new(db_path)?;
    test.run_quick_test()
}

/// Run a comprehensive estimation test with large dataset
pub fn run_comprehensive_estimation(db_path: &str) -> Result<PerformanceResults> {
    let test = GitLabPerformanceTest::new(db_path)?;
    test.run_comprehensive_test()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_small_dataset_generation() {
        let config = DatasetConfig::small();
        let mut generator = GitLabDataGenerator::new();
        generator.generate_dataset(&config);

        assert_eq!(generator.users.len(), config.num_users);
        assert_eq!(generator.groups.len(), config.num_groups);
        assert_eq!(generator.projects.len(), config.num_projects);
        assert_eq!(
            generator.issues.len(),
            config.num_projects * config.num_issues_per_project
        );
        assert_eq!(
            generator.merge_requests.len(),
            config.num_projects * config.num_mrs_per_project
        );
    }

    #[test]
    fn test_parquet_export() -> Result<()> {
        let config = DatasetConfig::small();
        let mut generator = GitLabDataGenerator::new();
        generator.generate_dataset(&config);

        let temp_dir = TempDir::new()?;
        let output_dir = temp_dir.path().to_str().unwrap();

        generator.export_to_parquet(output_dir)?;

        // Verify files were created
        for table in GITLAB_NODE_TABLES.iter() {
            let file_path = temp_dir.path().join(table.parquet_filename);
            assert!(
                file_path.exists(),
                "Parquet file should exist: {}",
                file_path.display()
            );
        }

        Ok(())
    }
}
