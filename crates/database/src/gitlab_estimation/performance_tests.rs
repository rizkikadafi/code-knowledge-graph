// use crate::gitlab_estimation::data_generator::{DatasetConfig, GitLabDataGenerator};
// use crate::gitlab_estimation::schema::GITLAB_RELATIONSHIP_TABLES;
// use crate::gitlab_estimation::schema::*;
// use crate::kuzu::{connection::KuzuConnection, database::KuzuDatabase};
// use crate::schema::types::{NodeTable, RelationshipTable};
// use anyhow::Result;
// use std::path::Path;
// use std::time::{Duration, Instant};
// use tracing::{error, info, warn};

// pub struct GitLabPerformanceTest {
//     database: KuzuDatabase,
//     db_path: String,
// }

// impl GitLabPerformanceTest {
//     pub fn new(db_path: &str) -> Result<Self> {
//         Ok(Self {
//             database: KuzuDatabase::new(),
//             db_path: db_path.to_string(),
//         })
//     }

//     /// Run a complete performance estimation test
//     pub fn run_estimation_test(
//         &self,
//         config: &DatasetConfig,
//         parquet_dir: &str,
//     ) -> Result<PerformanceResults> {
//         info!("Starting GitLab performance estimation test");
//         info!("Configuration: {:?}", config);
//         info!(
//             "Estimated total records: {}",
//             config.estimate_total_records()
//         );

//         let mut results = PerformanceResults::new();
//         results.parquet_dir = parquet_dir.to_string();
//         results.config = config.clone();

//         // Step 1+2: Stream generation directly to Parquet to keep memory bounded
//         let export_start = Instant::now();
//         println!("\n=== Phase: Streaming Export (Parquet) ===");
//         GitLabDataGenerator::export_dataset_streaming(config, parquet_dir)?;
//         results.data_generation_time = Duration::default();
//         results.parquet_export_time = export_start.elapsed();
//         println!("\n=== Streaming Export Summary ===");
//         println!(
//             "Parquet export completed in {:?}",
//             results.parquet_export_time
//         );

//         // Step 3: Initialize schema (create fresh DB once and reuse)
//         let schema_start = Instant::now();
//         println!("\n=== Phase: Schema Creation ===");
//         self.initialize_gitlab_schema()?;
//         results.schema_creation_time = schema_start.elapsed();
//         info!(
//             "Schema creation completed in {:?}",
//             results.schema_creation_time
//         );

//         // Step 4: Bulk import data (nodes and relationships)
//         let import_start = Instant::now();
//         println!("\n=== Phase: Bulk Import into Kuzu ===");
//         self.bulk_import_gitlab_data(parquet_dir)?;
//         results.bulk_import_time = import_start.elapsed();
//         info!("Bulk import completed in {:?}", results.bulk_import_time);

//         // Capture database size on disk if possible
//         results.database_size_mb = {
//             let db_path = Path::new(self.db_path.as_str());
//             let mut total: u64 = 0;
//             if db_path.exists() {
//                 if db_path.is_file() {
//                     total = std::fs::metadata(db_path).map(|m| m.len()).unwrap_or(0);
//                 } else if db_path.is_dir() {
//                     let mut stack = vec![db_path.to_path_buf()];
//                     while let Some(dir) = stack.pop() {
//                         if let Ok(read) = std::fs::read_dir(dir) {
//                             for entry in read.flatten() {
//                                 let p = entry.path();
//                                 if let Ok(meta) = entry.metadata() {
//                                     if meta.is_file() {
//                                         total = total.saturating_add(meta.len());
//                                     } else if meta.is_dir() {
//                                         stack.push(p);
//                                     }
//                                 }
//                             }
//                         }
//                     }
//                 }
//             }
//             (total as f64) / (1024.0 * 1024.0)
//         };

//         // Step 5: Run performance queries
//         let query_start = Instant::now();
//         results.query_results = self.run_performance_queries()?;
//         results.query_execution_time = query_start.elapsed();
//         info!(
//             "Query execution completed in {:?}",
//             results.query_execution_time
//         );

//         // Step 6: Calculate statistics
//         results.calculate_statistics(config);

//         info!("Performance test completed successfully");
//         Ok(results)
//     }

//     /// Initialize the GitLab schema in Kuzu
//     fn initialize_gitlab_schema(&self) -> Result<()> {
//         info!("Initializing GitLab schema");

//         let database = self
//             .database
//             .force_new_database(self.db_path.as_str(), None)
//             .ok_or_else(|| anyhow::anyhow!("failed to create database"))?;
//         let connection = KuzuConnection::new(&database)?;

//         // Create node tables
//         for &table in GITLAB_NODE_TABLES.iter() {
//             let create_query = self.generate_create_node_table_query(table);
//             info!("Creating node table: {}", table.name);
//             let start = Instant::now();
//             connection.execute_ddl(&create_query)?;
//             println!(
//                 "[Schema][Node] Created {} in {:?}",
//                 table.name,
//                 start.elapsed()
//             );
//         }

//         // Create relationship tables
//         for &table in GITLAB_RELATIONSHIP_TABLES.iter() {
//             let create_query = self.generate_create_relationship_table_query(table);
//             info!("Creating relationship table: {}", table.name);
//             let start = Instant::now();
//             connection.execute_ddl(&create_query)?;
//             println!(
//                 "[Schema][Rel ] Created {} in {:?}",
//                 table.name,
//                 start.elapsed()
//             );
//         }

//         info!("GitLab schema initialized successfully");
//         Ok(())
//     }

//     /// Generate CREATE TABLE query for node tables
//     fn generate_create_node_table_query(&self, table: &NodeTable) -> String {
//         let mut columns = Vec::new();

//         for column in &table.columns {
//             let mut col_def = format!("{} {}", column.name, column.data_type);
//             if column.is_primary_key {
//                 col_def.push_str(" PRIMARY KEY");
//             }
//             columns.push(col_def);
//         }

//         format!("CREATE NODE TABLE {}({})", table.name, columns.join(", "))
//     }

//     /// Generate CREATE TABLE query for relationship tables
//     fn generate_create_relationship_table_query(&self, table: &RelationshipTable) -> String {
//         let mut parts: Vec<String> = Vec::new();
//         for (from, to) in &table.from_to_pairs {
//             parts.push(format!("FROM {} TO {}", from.name, to.name));
//         }

//         let mut query = format!("CREATE REL TABLE {} ({}", table.name, parts.join(", "));
//         if !table.columns.is_empty() {
//             let cols = table
//                 .columns
//                 .iter()
//                 .map(|c| format!("{} {}", c.name, c.data_type))
//                 .collect::<Vec<_>>()
//                 .join(", ");
//             query.push_str(&format!(", {}", cols));
//         }
//         query.push(')');
//         query
//     }

//     /// Bulk import GitLab data from Parquet files
//     fn bulk_import_gitlab_data(&self, parquet_dir: &str) -> Result<()> {
//         info!("Starting bulk import of GitLab data");

//         // Reuse the same database created during schema init
//         let database = self
//             .database
//             .get_or_create_database(self.db_path.as_str(), None)
//             .ok_or_else(|| anyhow::anyhow!("failed to open database"))?;
//         let connection = KuzuConnection::new(&database)?;

//         // Import node tables
//         for &table in GITLAB_NODE_TABLES.iter() {
//             let file_path = Path::new(parquet_dir).join(table.parquet_filename);
//             if file_path.exists() {
//                 info!("Importing {} from {}", table.name, file_path.display());
//                 let size = std::fs::metadata(&file_path).map(|m| m.len()).unwrap_or(0);
//                 let start = Instant::now();
//                 let canonical_path = dunce::canonicalize(&file_path)?;
//                 connection.copy_nodes_from_parquet(table.name, canonical_path.to_str().unwrap())?;
//                 println!(
//                     "[Import][Node] {} | {} | {:?}",
//                     table.name,
//                     super::performance_tests::PerformanceResults::format_bytes(size),
//                     start.elapsed()
//                 );
//             } else {
//                 warn!("Parquet file not found: {}, skipping", file_path.display());
//             }
//         }

//         // Import relationship tables from per-pair parquet files
//         for &rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
//             for (from_to, filename) in rel_table.get_parquet_filenames_from_pairs() {
//                 let (from_table, to_table) = from_to;
//                 let file_path = Path::new(parquet_dir).join(filename);
//                 if file_path.exists() {
//                     info!(
//                         "Importing {} ({} -> {}) from {}",
//                         rel_table.name,
//                         from_table.name,
//                         to_table.name,
//                         file_path.display()
//                     );
//                     let size = std::fs::metadata(&file_path).map(|m| m.len()).unwrap_or(0);
//                     let start = Instant::now();
//                     let canonical_path = dunce::canonicalize(&file_path)?;
//                     connection.copy_relationships_from_parquet(
//                         rel_table.name,
//                         canonical_path.to_str().unwrap(),
//                         from_table.name,
//                         to_table.name,
//                     )?;
//                     println!(
//                         "[Import][Rel ] {} ({} -> {}) | {} | {:?}",
//                         rel_table.name,
//                         from_table.name,
//                         to_table.name,
//                         super::performance_tests::PerformanceResults::format_bytes(size),
//                         start.elapsed()
//                     );
//                 } else {
//                     warn!(
//                         "Relationship parquet not found: {} ({} -> {}), skipping",
//                         file_path.display(),
//                         from_table.name,
//                         to_table.name
//                     );
//                 }
//             }
//         }

//         info!("All GitLab nodes and relationships imported successfully");
//         Ok(())
//     }

//     /// Run performance queries to test database performance
//     fn run_performance_queries(&self) -> Result<Vec<QueryResult>> {
//         info!("Running performance queries");

//         // Reuse existing database with imported data
//         let database = self
//             .database
//             .get_or_create_database(self.db_path.as_str(), None)
//             .ok_or_else(|| anyhow::anyhow!("failed to open database"))?;
//         let connection = KuzuConnection::new(&database)?;
//         let results = vec![
//             // Query 1: Count all nodes
//             self.run_timed_query(
//                 &connection,
//                 "Count all users",
//                 "MATCH (u:GitLabUser) RETURN count(u) as user_count",
//             )?,
//             self.run_timed_query(
//                 &connection,
//                 "Count all projects",
//                 "MATCH (p:GitLabProject) RETURN count(p) as project_count",
//             )?,
//             self.run_timed_query(
//                 &connection,
//                 "Count all issues",
//                 "MATCH (i:GitLabIssue) RETURN count(i) as issue_count",
//             )?,
//             self.run_timed_query(
//                 &connection,
//                 "Count all merge requests",
//                 "MATCH (mr:GitLabMergeRequest) RETURN count(mr) as mr_count",
//             )?,
//             // Query 2: Complex aggregations
//             self.run_timed_query(
//                 &connection,
//                 "Issues per project",
//                 "MATCH (i:GitLabIssue)-[:BELONGS_TO_PROJECT]->(p:GitLabProject)
//                  RETURN p.name, count(i) as issue_count
//                  ORDER BY issue_count DESC
//                  LIMIT 10",
//             )?,
//             self.run_timed_query(
//                 &connection,
//                 "Most active users by issues authored",
//                 "MATCH (i:GitLabIssue)-[:AUTHORED_BY]->(u:GitLabUser)
//                  RETURN u.username, count(i) as issues_authored
//                  ORDER BY issues_authored DESC
//                  LIMIT 10",
//             )?,
//             // Query 3: Join queries
//             self.run_timed_query(
//                 &connection,
//                 "Issues with assignees",
//                 "MATCH (i:GitLabIssue)-[:ASSIGNED_TO]->(u:GitLabUser)
//                  RETURN count(i) as assigned_issues_count",
//             )?,
//             self.run_timed_query(
//                 &connection,
//                 "Merge requests that close issues",
//                 "MATCH (mr:GitLabMergeRequest)-[:CLOSES_ISSUE]->(i:GitLabIssue)
//                  RETURN count(mr) as mrs_closing_issues",
//             )?,
//             // Query 4: Complex path queries
//             self.run_timed_query(
//                 &connection,
//                 "Issues in milestones",
//                 "MATCH (i:GitLabIssue)-[:IN_MILESTONE]->(m:GitLabMilestone)
//                  RETURN m.title, count(i) as issues_in_milestone
//                  ORDER BY issues_in_milestone DESC
//                  LIMIT 5",
//             )?,
//             self.run_timed_query(
//                 &connection,
//                 "Epic to issues relationship",
//                 "MATCH (i:GitLabIssue)-[:IN_EPIC]->(e:GitLabEpic)
//                  RETURN e.title, count(i) as issues_in_epic
//                  ORDER BY issues_in_epic DESC
//                  LIMIT 5",
//             )?,
//         ];

//         info!("Performance queries completed");
//         Ok(results)
//     }

//     /// Run a single query and measure its execution time
//     fn run_timed_query(
//         &self,
//         connection: &KuzuConnection,
//         name: &str,
//         query: &str,
//     ) -> Result<QueryResult> {
//         info!("Running query: {}", name);

//         let start = Instant::now();
//         let result = connection.query(query);
//         let duration = start.elapsed();

//         match result {
//             Ok(query_result) => {
//                 let row_count = query_result.count();
//                 info!(
//                     "Query '{}' completed in {:?}, returned {} rows",
//                     name, duration, row_count
//                 );

//                 Ok(QueryResult {
//                     name: name.to_string(),
//                     query: query.to_string(),
//                     execution_time: duration,
//                     row_count,
//                     success: true,
//                     error_message: None,
//                 })
//             }
//             Err(e) => {
//                 error!("Query '{}' failed: {}", name, e);
//                 Ok(QueryResult {
//                     name: name.to_string(),
//                     query: query.to_string(),
//                     execution_time: duration,
//                     row_count: 0,
//                     success: false,
//                     error_message: Some(e.to_string()),
//                 })
//             }
//         }
//     }

//     /// Run a quick test with small dataset
//     pub fn run_quick_test(&self) -> Result<PerformanceResults> {
//         let config = DatasetConfig::small();
//         let parquet_dir = "gitlab_test_data_small";
//         self.run_estimation_test(&config, parquet_dir)
//     }

//     /// Run a comprehensive test with large dataset
//     pub fn run_comprehensive_test(&self) -> Result<PerformanceResults> {
//         let config = DatasetConfig::large();
//         let parquet_dir = "gitlab_test_data_large";
//         self.run_estimation_test(&config, parquet_dir)
//     }
// }

// #[derive(Debug, Clone)]
// pub struct ConcurrentQuerySummary {
//     pub name: String,
//     pub query: String,
//     pub runs: usize,
//     pub successes: usize,
//     pub failures: usize,
//     pub row_counts: Vec<usize>,
//     pub durations: Vec<Duration>,
// }

// fn benchmark_queries() -> Vec<(&'static str, &'static str)> {
//     vec![

//         (
//             "Issues per project (top 10)",
//             "MATCH (i:GitLabIssue)-[:BELONGS_TO_PROJECT]->(p:GitLabProject) RETURN p.name, count(i) as issue_count ORDER BY issue_count DESC LIMIT 10",
//         ),
//         (
//             "Most active users by authored issues",
//             "MATCH (i:GitLabIssue)-[:AUTHORED_BY]->(u:GitLabUser) RETURN u.username, count(i) as issues_authored ORDER BY issues_authored DESC LIMIT 10",
//         ),
//         (
//             "Assigned issues count",
//             "MATCH (i:GitLabIssue)-[:ASSIGNED_TO]->(u:GitLabUser) RETURN count(i) as assigned_issues_count",
//         ),
//         (
//             "Merge requests closing issues",
//             "MATCH (mr:GitLabMergeRequest)-[:CLOSES_ISSUE]->(i:GitLabIssue) RETURN count(mr) as mrs_closing_issues",
//         ),
//         (
//             "Issues in milestones (top 5)",
//             "MATCH (i:GitLabIssue)-[:IN_MILESTONE]->(m:GitLabMilestone) RETURN m.title, count(i) as issues_in_milestone ORDER BY issues_in_milestone DESC LIMIT 5",
//         ),
//         (
//             "Epic to issues relationship (top 5)",
//             "MATCH (i:GitLabIssue)-[:IN_EPIC]->(e:GitLabEpic) RETURN e.title, count(i) as issues_in_epic ORDER BY issues_in_epic DESC LIMIT 5",
//         ),
//         (
//             "Project -> Issue -> Assignee chain",
//             "MATCH (p:GitLabProject {id: 100})<-[btp:BELONGS_TO_PROJECT]-(i:GitLabIssue)-[at:ASSIGNED_TO]->(u:GitLabUser) RETURN p, btp, i, at, u",
//         ),
//         (
//           "Issue neighbors within 2 hops",
//           "MATCH (issue:GitLabIssue {id: 100})-[r*1..2]-(connectedNode) RETURN issue.id, issue.title, r, connectedNode.id LIMIT 100",
//       ),
//       (
//         "Issue -> Issue -> Assignee -> Group chain",
//         "MATCH (issue:GitLabIssue {id: 1000})-[r1:RELATED_TO_ISSUE]-(issue2:GitLabIssue)-[r2:ASSIGNED_TO]-(user:GitLabUser)-[r3:MEMBER_OF_GROUP]-(g:GitlabGroup) RETURN 
//         issue.title, issue2.title, user.username, g.name",
//       ),
//     ]
// }

// pub fn run_concurrent_query_benchmark(
//     db_path: &str,
//     concurrency: usize,
//     runs_per_query: usize,
// ) -> Result<Vec<ConcurrentQuerySummary>> {
//     let kuzu_db = KuzuDatabase::new();
//     let database = kuzu_db
//         .get_or_create_database(db_path, None)
//         .ok_or_else(|| anyhow::anyhow!("failed to open database"))?;

//     let queries = benchmark_queries();
//     let mut all_summaries = Vec::with_capacity(queries.len());

//     for (name, query) in queries.into_iter() {
//         println!("Running query: {}", name);
//         let thread_count = std::cmp::max(1, std::cmp::min(concurrency, runs_per_query));
//         let mut handles = Vec::with_capacity(thread_count);

//         let mut base = vec![runs_per_query / thread_count; thread_count];
//         for i in 0..(runs_per_query % thread_count) {
//             base[i] += 1;
//         }

//         for runs in base.into_iter() {
//             let database_clone = database.clone();
//             let query_str = query.to_string();
//             handles.push(std::thread::spawn(move || {
//                 let conn = KuzuConnection::new(&database_clone).expect("connection");
//                 let mut durations = Vec::with_capacity(runs);
//                 let mut row_counts = Vec::with_capacity(runs);
//                 let mut successes = 0usize;
//                 let mut failures = 0usize;
//                 let mut run = 0;
//                 for _ in 0..runs {
//                     println!("Running query: {}, run: {}", name, run);
//                     let start = Instant::now();
//                     match conn.query(&query_str) {
//                         Ok(result) => {
//                             let dur = start.elapsed();
//                             let rows = result.count();
//                             durations.push(dur);
//                             row_counts.push(rows);
//                             successes += 1;
//                         }
//                         Err(e) => {
//                             error!("Query '{}' failed: {}", name, e);
//                             let dur = start.elapsed();
//                             durations.push(dur);
//                             row_counts.push(0);
//                             failures += 1;
//                         }
//                     }
//                     run += 1;
//                 }
//                 (durations, row_counts, successes, failures)
//             }));
//         }

//         let mut durations = Vec::with_capacity(runs_per_query);
//         let mut row_counts = Vec::with_capacity(runs_per_query);
//         let mut successes = 0usize;
//         let mut failures = 0usize;
//         for h in handles {
//             let (mut d, mut rc, s, f) = h.join().expect("thread join");
//             durations.append(&mut d);
//             row_counts.append(&mut rc);
//             successes += s;
//             failures += f;
//         }

//         all_summaries.push(ConcurrentQuerySummary {
//             name: name.to_string(),
//             query: query.to_string(),
//             runs: runs_per_query,
//             successes,
//             failures,
//             row_counts,
//             durations,
//         });
//     }

//     Ok(all_summaries)
// }

// #[derive(Debug, Clone, Default)]
// pub struct PerformanceResults {
//     pub data_generation_time: Duration,
//     pub parquet_export_time: Duration,
//     pub schema_creation_time: Duration,
//     pub bulk_import_time: Duration,
//     pub query_execution_time: Duration,
//     pub query_results: Vec<QueryResult>,
//     pub total_records: usize,
//     pub records_per_second_generation: f64,
//     pub records_per_second_import: f64,
//     pub database_size_mb: f64,
//     pub parquet_dir: String,
//     pub config: crate::gitlab_estimation::data_generator::DatasetConfig,
// }

// impl PerformanceResults {
//     pub fn new() -> Self {
//         Self {
//             data_generation_time: Duration::default(),
//             parquet_export_time: Duration::default(),
//             schema_creation_time: Duration::default(),
//             bulk_import_time: Duration::default(),
//             query_execution_time: Duration::default(),
//             query_results: Vec::new(),
//             total_records: 0,
//             records_per_second_generation: 0.0,
//             records_per_second_import: 0.0,
//             database_size_mb: 0.0,
//             parquet_dir: String::new(),
//             config: crate::gitlab_estimation::data_generator::DatasetConfig::default(),
//         }
//     }

//     pub fn calculate_statistics(&mut self, config: &DatasetConfig) {
//         self.total_records = config.estimate_total_records();

//         if self.data_generation_time.as_secs_f64() > 0.0 {
//             self.records_per_second_generation =
//                 self.total_records as f64 / self.data_generation_time.as_secs_f64();
//         }

//         if self.bulk_import_time.as_secs_f64() > 0.0 {
//             self.records_per_second_import =
//                 self.total_records as f64 / self.bulk_import_time.as_secs_f64();
//         }
//     }

//     fn format_bytes(bytes: u64) -> String {
//         const UNITS: [&str; 7] = ["B", "KB", "MB", "GB", "TB", "PB", "EB"];
//         if bytes == 0 {
//             return "0 B".to_string();
//         }
//         let mut size = bytes as f64;
//         let mut unit = 0usize;
//         while size >= 1024.0 && unit < UNITS.len() - 1 {
//             size /= 1024.0;
//             unit += 1;
//         }
//         if size >= 100.0 {
//             format!("{:.0} {}", size, UNITS[unit])
//         } else {
//             format!("{:.1} {}", size, UNITS[unit])
//         }
//     }

//     fn format_num(n: usize) -> String {
//         let s = n.to_string();
//         let mut out = String::with_capacity(s.len() + s.len() / 3);
//         let mut count = 0;
//         for ch in s.chars().rev() {
//             if count == 3 {
//                 out.push(',');
//                 count = 0;
//             }
//             out.push(ch);
//             count += 1;
//         }
//         out.chars().rev().collect()
//     }

//     fn safe_metadata_len(path: &Path) -> u64 {
//         std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
//     }

//     fn node_expected_rows(&self, table_name: &str) -> usize {
//         match table_name {
//             "GitLabUser" => self.config.num_users,
//             "GitLabGroup" => self.config.num_groups,
//             "GitLabProject" => self.config.num_projects,
//             "GitLabIssue" => self.config.num_projects * self.config.num_issues_per_project,
//             "GitLabMergeRequest" => self.config.num_projects * self.config.num_mrs_per_project,
//             "GitLabEpic" => self.config.num_groups * self.config.num_epics_per_group,
//             "GitLabMilestone" => self.config.num_projects * self.config.num_milestones_per_project,
//             _ => 0,
//         }
//     }

//     fn rel_expected_rows(&self, rel_name: &str, from: &str, to: &str) -> usize {
//         match (from, to, rel_name) {
//             ("GitLabUser", "GitLabGroup", "MEMBER_OF_GROUP") => {
//                 let mut base = self.config.num_users * usize::from(self.config.num_groups > 0);
//                 if self.config.num_groups > 1 {
//                     base += self.config.num_users / 4;
//                 }
//                 base
//             }
//             ("GitLabUser", "GitLabProject", "OWNS_PROJECT") => {
//                 self.config.num_projects * usize::from(self.config.num_users > 0)
//             }
//             ("GitLabUser", "GitLabProject", "MEMBER_OF_PROJECT") => {
//                 if self.config.num_users == 0 {
//                     0
//                 } else {
//                     self.config.num_projects * 2
//                 }
//             }
//             ("GitLabGroup", "GitLabProject", "CONTAINS_PROJECT") => {
//                 self.config.num_projects * usize::from(self.config.num_groups > 0)
//             }
//             ("GitLabIssue", "GitLabProject", "BELONGS_TO_PROJECT") => {
//                 self.config.num_projects * self.config.num_issues_per_project
//             }
//             ("GitLabMergeRequest", "GitLabProject", "BELONGS_TO_PROJECT") => {
//                 self.config.num_projects * self.config.num_mrs_per_project
//             }
//             ("GitLabMilestone", "GitLabProject", "BELONGS_TO_PROJECT") => {
//                 self.config.num_projects * self.config.num_milestones_per_project
//             }
//             ("GitLabIssue", "GitLabUser", "AUTHORED_BY") => {
//                 self.config.num_projects * self.config.num_issues_per_project
//             }
//             ("GitLabIssue", "GitLabUser", "ASSIGNED_TO") => {
//                 if self.config.num_users == 0 {
//                     0
//                 } else {
//                     self.config.num_projects * ((self.config.num_issues_per_project + 2) / 3)
//                 }
//             }
//             ("GitLabMergeRequest", "GitLabUser", "AUTHORED_BY") => {
//                 self.config.num_projects * self.config.num_mrs_per_project
//             }
//             ("GitLabMergeRequest", "GitLabUser", "ASSIGNED_TO") => {
//                 if self.config.num_users == 0 {
//                     0
//                 } else {
//                     self.config.num_projects * ((self.config.num_mrs_per_project + 1) / 2)
//                 }
//             }
//             ("GitLabEpic", "GitLabUser", "AUTHORED_BY") => {
//                 self.config.num_groups * self.config.num_epics_per_group
//             }
//             ("GitLabIssue", "GitLabMilestone", "IN_MILESTONE") => {
//                 if self.config.num_milestones_per_project == 0 {
//                     0
//                 } else {
//                     self.config.num_projects * ((self.config.num_issues_per_project + 3) / 4)
//                 }
//             }
//             ("GitLabIssue", "GitLabEpic", "IN_EPIC") => {
//                 if self.config.num_groups == 0 || self.config.num_epics_per_group == 0 {
//                     0
//                 } else {
//                     self.config.num_projects * ((self.config.num_issues_per_project + 4) / 5)
//                 }
//             }
//             ("GitLabMergeRequest", "GitLabIssue", "CLOSES_ISSUE") => {
//                 self.config.num_projects
//                     * std::cmp::min(
//                         self.config.num_mrs_per_project,
//                         self.config.num_issues_per_project,
//                     )
//             }
//             ("GitLabIssue", "GitLabIssue", "RELATED_TO_ISSUE") => {
//                 self.config.num_projects * self.config.num_issues_per_project
//             }
//             ("GitLabMergeRequest", "GitLabMergeRequest", "RELATED_TO_MERGE_REQUEST") => {
//                 self.config.num_projects * self.config.num_mrs_per_project
//             }
//             ("GitLabEpic", "GitLabGroup", "BELONGS_TO_GROUP") => {
//                 self.config.num_groups * self.config.num_epics_per_group
//             }
//             _ => 0,
//         }
//     }

//     pub fn print_summary(&self) {
//         println!("\n=== GitLab Performance Test Results ===");
//         println!("Total Records: {}", self.total_records);
//         println!(
//             "Data Generation: {:?} ({:.0} records/sec)",
//             self.data_generation_time, self.records_per_second_generation
//         );
//         println!("Parquet Export: {:?}", self.parquet_export_time);
//         println!("Schema Creation: {:?}", self.schema_creation_time);
//         println!(
//             "Bulk Import: {:?} ({:.0} records/sec)",
//             self.bulk_import_time, self.records_per_second_import
//         );
//         println!("Query Execution: {:?}", self.query_execution_time);

//         // Detailed Parquet breakdown
//         use crate::gitlab_estimation::schema::{GITLAB_NODE_TABLES, GITLAB_RELATIONSHIP_TABLES};
//         let pdir = Path::new(&self.parquet_dir);
//         let mut total_parquet_bytes_nodes: u64 = 0;
//         let mut total_parquet_bytes_rels: u64 = 0;
//         let mut total_node_rows: usize = 0;
//         let mut total_rel_rows: usize = 0;

//         println!("\n=== Parquet Files: Nodes ===");
//         for &table in GITLAB_NODE_TABLES.iter() {
//             let path = pdir.join(table.parquet_filename);
//             let size = Self::safe_metadata_len(&path);
//             let rows = self.node_expected_rows(table.name);
//             let bpr = if rows > 0 { size / rows as u64 } else { 0 };
//             println!(
//                 "{}: rows {} | size {} | ~{}/row | {}",
//                 table.name,
//                 Self::format_num(rows),
//                 Self::format_bytes(size),
//                 Self::format_bytes(bpr),
//                 path.display()
//             );
//             total_parquet_bytes_nodes += size;
//             total_node_rows += rows;
//         }

//         println!("\n=== Parquet Files: Relationships ===");
//         for &rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
//             for (from_to, filename) in rel_table.get_parquet_filenames_from_pairs() {
//                 let (from_table, to_table) = from_to;
//                 let path = pdir.join(filename);
//                 let size = Self::safe_metadata_len(&path);
//                 let rows = self.rel_expected_rows(rel_table.name, from_table.name, to_table.name);
//                 let bpr = if rows > 0 { size / rows as u64 } else { 0 };
//                 println!(
//                     "{} ({} -> {}): rows {} | size {} | ~{}/row | {}",
//                     rel_table.name,
//                     from_table.name,
//                     to_table.name,
//                     Self::format_num(rows),
//                     Self::format_bytes(size),
//                     Self::format_bytes(bpr),
//                     path.display()
//                 );
//                 total_parquet_bytes_rels += size;
//                 total_rel_rows += rows;
//             }
//         }

//         let total_parquet_bytes = total_parquet_bytes_nodes + total_parquet_bytes_rels;
//         let export_secs = self.parquet_export_time.as_secs_f64().max(0.000001);
//         let export_mb = total_parquet_bytes as f64 / (1024.0 * 1024.0);
//         let export_mbps = export_mb / export_secs;

//         println!(
//             "\nParquet Totals: nodes {} rows, rels {} rows, size {} (nodes {} + rels {})",
//             Self::format_num(total_node_rows),
//             Self::format_num(total_rel_rows),
//             Self::format_bytes(total_parquet_bytes),
//             Self::format_bytes(total_parquet_bytes_nodes),
//             Self::format_bytes(total_parquet_bytes_rels)
//         );
//         println!(
//             "Export Throughput: {:.1} MB in {:?} ({:.1} MB/s)",
//             export_mb, self.parquet_export_time, export_mbps
//         );
//         if self.database_size_mb > 0.0 {
//             println!("Database Size: {:.1} MB", self.database_size_mb);
//         }

//         println!("\n=== Query Results ===");
//         for result in &self.query_results {
//             if result.success {
//                 println!(
//                     "{}: {:?} ({} rows)",
//                     result.name, result.execution_time, result.row_count
//                 );
//             } else {
//                 println!(
//                     "{}: FAILED - {}",
//                     result.name,
//                     result
//                         .error_message
//                         .as_ref()
//                         .unwrap_or(&"Unknown error".to_string())
//                 );
//             }
//         }

//         let total_time = self.data_generation_time
//             + self.parquet_export_time
//             + self.schema_creation_time
//             + self.bulk_import_time
//             + self.query_execution_time;
//         println!("\nTotal Test Time: {:?}", total_time);
//     }
// }

// #[derive(Debug, Clone)]
// pub struct QueryResult {
//     pub name: String,
//     pub query: String,
//     pub execution_time: Duration,
//     pub row_count: usize,
//     pub success: bool,
//     pub error_message: Option<String>,
// }

// /// Utility function to run a complete estimation test
// pub fn run_gitlab_estimation(db_path: &str, config: DatasetConfig) -> Result<PerformanceResults> {
//     let test = GitLabPerformanceTest::new(db_path)?;
//     let parquet_dir = "gitlab_estimation_data";
//     test.run_estimation_test(&config, parquet_dir)
// }

// /// Run a quick estimation test with small dataset
// pub fn run_quick_estimation(db_path: &str) -> Result<PerformanceResults> {
//     let test = GitLabPerformanceTest::new(db_path)?;
//     test.run_quick_test()
// }

// /// Run a comprehensive estimation test with large dataset
// pub fn run_comprehensive_estimation(db_path: &str) -> Result<PerformanceResults> {
//     let test = GitLabPerformanceTest::new(db_path)?;
//     test.run_comprehensive_test()
// }

// #[cfg(test)]
// mod tests {
//     use super::*;
//     use tempfile::TempDir;

//     #[test]
//     fn test_small_dataset_generation() {
//         let config = DatasetConfig::small();
//         let mut generator = GitLabDataGenerator::new();
//         generator.generate_dataset(&config);

//         assert_eq!(generator.users.len(), config.num_users);
//         assert_eq!(generator.groups.len(), config.num_groups);
//         assert_eq!(generator.projects.len(), config.num_projects);
//         assert_eq!(
//             generator.issues.len(),
//             config.num_projects * config.num_issues_per_project
//         );
//         assert_eq!(
//             generator.merge_requests.len(),
//             config.num_projects * config.num_mrs_per_project
//         );
//     }

//     #[test]
//     fn test_parquet_export() -> Result<()> {
//         let config = DatasetConfig::small();
//         let mut generator = GitLabDataGenerator::new();
//         generator.generate_dataset(&config);

//         let temp_dir = TempDir::new()?;
//         let output_dir = temp_dir.path().to_str().unwrap();

//         generator.export_to_parquet(output_dir)?;

//         // Verify files were created
//         for table in GITLAB_NODE_TABLES.iter() {
//             let file_path = temp_dir.path().join(table.parquet_filename);
//             assert!(
//                 file_path.exists(),
//                 "Parquet file should exist: {}",
//                 file_path.display()
//             );
//         }

//         Ok(())
//     }
// }
