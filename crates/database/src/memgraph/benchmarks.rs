use crate::memgraph::connection::MemgraphConnection;
use anyhow::Result;
use std::time::Duration;
use tracing::info;

/// Benchmark queries for Memgraph
pub struct MemgraphBenchmark {
    connection: MemgraphConnection,
}

impl MemgraphBenchmark {
    pub fn new(connection: MemgraphConnection) -> Self {
        Self { connection }
    }

    /// Run all benchmark queries (single-threaded)
    pub fn run_single_threaded_benchmarks(&mut self) -> Result<Vec<BenchmarkResult>> {
        info!("Running single-threaded benchmarks");

        let queries = self.get_benchmark_queries();
        let mut results = Vec::new();

        for (name, query, variant) in queries {
            let result = self.run_single_query(name, query, variant)?;
            results.push(result);
        }

        Ok(results)
    }

    /// Run a single query once
    fn run_single_query(
        &mut self,
        name: &str,
        query: &str,
        variant: QueryVariant,
    ) -> Result<BenchmarkResult> {
        info!("Running query: {} ({:?})", name, variant);

        let exec_result = self.connection.execute(query)?;

        Ok(BenchmarkResult {
            name: name.to_string(),
            query: query.to_string(),
            variant,
            durations: vec![exec_result.duration],
            row_counts: vec![exec_result.row_count],
            successes: 1,
            failures: 0,
        })
    }

    /// Run concurrent benchmarks with multiple threads
    pub fn run_concurrent_benchmarks(
        host: &str,
        port: u16,
        concurrency: usize,
        runs_per_query: usize,
    ) -> Result<Vec<BenchmarkResult>> {
        info!(
            "Running concurrent benchmarks with {} threads, {} runs per query",
            concurrency, runs_per_query
        );

        let queries = Self::get_benchmark_queries_static();
        let mut all_results = Vec::new();

        for (name, query, variant) in queries {
            let result = Self::run_query_concurrent(
                host,
                port,
                name,
                query,
                variant,
                concurrency,
                runs_per_query,
            )?;
            all_results.push(result);
        }

        Ok(all_results)
    }

    /// Run a single query concurrently across multiple threads
    fn run_query_concurrent(
        host: &str,
        port: u16,
        name: &str,
        query: &str,
        variant: QueryVariant,
        concurrency: usize,
        runs_per_query: usize,
    ) -> Result<BenchmarkResult> {
        use std::thread;

        let thread_count = std::cmp::max(1, std::cmp::min(concurrency, runs_per_query));
        let mut handles = Vec::with_capacity(thread_count);

        // Distribute runs across threads
        let mut base = vec![runs_per_query / thread_count; thread_count];
        for i in 0..(runs_per_query % thread_count) {
            base[i] += 1;
        }

        for runs in base {
            let host = host.to_string();
            let query = query.to_string();
            let name = name.to_string();

            handles.push(thread::spawn(move || {
                let mut conn =
                    MemgraphConnection::new(&host, port).expect("Failed to create connection");
                let mut durations = Vec::with_capacity(runs);
                let mut row_counts = Vec::with_capacity(runs);
                let mut successes = 0;
                let mut failures = 0;

                for i in 0..runs {
                    match conn.execute(&query) {
                        Ok(result) => {
                            durations.push(result.duration);
                            row_counts.push(result.row_count);
                            successes += 1;
                        }
                        Err(e) => {
                            tracing::error!("Query '{}' run {} failed: {}", name, i, e);
                            durations.push(Duration::default());
                            row_counts.push(0);
                            failures += 1;
                        }
                    }
                }

                (durations, row_counts, successes, failures)
            }));
        }

        // Collect results from all threads
        let mut all_durations = Vec::with_capacity(runs_per_query);
        let mut all_row_counts = Vec::with_capacity(runs_per_query);
        let mut total_successes = 0;
        let mut total_failures = 0;

        for handle in handles {
            let (mut durations, mut row_counts, successes, failures) =
                handle.join().expect("Thread panicked");
            all_durations.append(&mut durations);
            all_row_counts.append(&mut row_counts);
            total_successes += successes;
            total_failures += failures;
        }

        Ok(BenchmarkResult {
            name: name.to_string(),
            query: query.to_string(),
            variant,
            durations: all_durations,
            row_counts: all_row_counts,
            successes: total_successes,
            failures: total_failures,
        })
    }

    /// Get all benchmark queries
    fn get_benchmark_queries(&self) -> Vec<(&'static str, &'static str, QueryVariant)> {
        Self::get_benchmark_queries_static()
    }

    fn get_benchmark_queries_static() -> Vec<(&'static str, &'static str, QueryVariant)> {
        vec![
            // Simple node counts
            (
                "Count users",
                "MATCH (u:GitLabUser) RETURN count(u) as user_count",
                QueryVariant::SpecificProperties,
            ),
            (
                "Count projects",
                "MATCH (p:GitLabProject) RETURN count(p) as project_count",
                QueryVariant::SpecificProperties,
            ),
            (
                "Count issues",
                "MATCH (i:GitLabIssue) RETURN count(i) as issue_count",
                QueryVariant::SpecificProperties,
            ),
            (
                "Count merge requests",
                "MATCH (mr:GitLabMergeRequest) RETURN count(mr) as mr_count",
                QueryVariant::SpecificProperties,
            ),
            // Aggregations with ordering - specific properties
            (
                "Issues per project (top 10) - specific",
                "MATCH (i:GitLabIssue)-[:BELONGS_TO_PROJECT]->(p:GitLabProject) RETURN p.name, count(i) as issue_count ORDER BY issue_count DESC LIMIT 10",
                QueryVariant::SpecificProperties,
            ),
            // Aggregations with ordering - full nodes
            (
                "Issues per project (top 10) - full",
                "MATCH (i:GitLabIssue)-[:BELONGS_TO_PROJECT]->(p:GitLabProject) WITH p, count(i) as issue_count ORDER BY issue_count DESC LIMIT 10 RETURN p, issue_count",
                QueryVariant::FullNodes,
            ),
            // Most active users - specific properties
            (
                "Most active users by issues authored - specific",
                "MATCH (i:GitLabIssue)-[:AUTHORED_BY]->(u:GitLabUser) RETURN u.username, count(i) as issues_authored ORDER BY issues_authored DESC LIMIT 10",
                QueryVariant::SpecificProperties,
            ),
            // Most active users - full nodes
            (
                "Most active users by issues authored - full",
                "MATCH (i:GitLabIssue)-[:AUTHORED_BY]->(u:GitLabUser) WITH u, count(i) as issues_authored ORDER BY issues_authored DESC LIMIT 10 RETURN u, issues_authored",
                QueryVariant::FullNodes,
            ),
            // Relationship traversals - count
            (
                "Assigned issues count",
                "MATCH (i:GitLabIssue)-[:ASSIGNED_TO]->(u:GitLabUser) RETURN count(i) as assigned_issues_count",
                QueryVariant::SpecificProperties,
            ),
            (
                "Merge requests closing issues",
                "MATCH (mr:GitLabMergeRequest)-[:CLOSES_ISSUE]->(i:GitLabIssue) RETURN count(mr) as mrs_closing_issues",
                QueryVariant::SpecificProperties,
            ),
            // Multi-hop traversals - specific properties
            (
                "Project -> Issue -> Assignee (specific)",
                "MATCH (p:GitLabProject)<-[:BELONGS_TO_PROJECT]-(i:GitLabIssue)-[:ASSIGNED_TO]->(u:GitLabUser) WHERE p.id = 1 RETURN p.name, i.title, u.username LIMIT 100",
                QueryVariant::SpecificProperties,
            ),
            // Multi-hop traversals - full nodes
            (
                "Project -> Issue -> Assignee (full)",
                "MATCH (p:GitLabProject)<-[:BELONGS_TO_PROJECT]-(i:GitLabIssue)-[:ASSIGNED_TO]->(u:GitLabUser) WHERE p.id = 1 RETURN p, i, u LIMIT 100",
                QueryVariant::FullNodes,
            ),
            // Variable-length path queries - specific properties
            (
                "Issue neighbors within 2 hops (specific)",
                "MATCH (issue:GitLabIssue)-[*1..2]-(connectedNode) WHERE issue.id = 1 RETURN issue.id, issue.title, labels(connectedNode)[0] as neighbor_type, id(connectedNode) as neighbor_id LIMIT 100",
                QueryVariant::SpecificProperties,
            ),
            // Variable-length path queries - full nodes
            (
                "Issue neighbors within 2 hops (full)",
                "MATCH (issue:GitLabIssue)-[*1..2]-(connectedNode) WHERE issue.id = 1 RETURN issue, connectedNode LIMIT 100",
                QueryVariant::FullNodes,
            ),
            // Milestone queries - specific
            (
                "Issues in milestones (top 5) - specific",
                "MATCH (i:GitLabIssue)-[:IN_MILESTONE]->(m:GitLabMilestone) RETURN m.title, count(i) as issues_in_milestone ORDER BY issues_in_milestone DESC LIMIT 5",
                QueryVariant::SpecificProperties,
            ),
            // Milestone queries - full
            (
                "Issues in milestones (top 5) - full",
                "MATCH (i:GitLabIssue)-[:IN_MILESTONE]->(m:GitLabMilestone) WITH m, count(i) as issues_in_milestone ORDER BY issues_in_milestone DESC LIMIT 5 RETURN m, issues_in_milestone",
                QueryVariant::FullNodes,
            ),
            // Epic queries - specific
            (
                "Issues in epics (top 5) - specific",
                "MATCH (i:GitLabIssue)-[:IN_EPIC]->(e:GitLabEpic) RETURN e.title, count(i) as issues_in_epic ORDER BY issues_in_epic DESC LIMIT 5",
                QueryVariant::SpecificProperties,
            ),
            // Epic queries - full
            (
                "Issues in epics (top 5) - full",
                "MATCH (i:GitLabIssue)-[:IN_EPIC]->(e:GitLabEpic) WITH e, count(i) as issues_in_epic ORDER BY issues_in_epic DESC LIMIT 5 RETURN e, issues_in_epic",
                QueryVariant::FullNodes,
            ),
            // User project membership analysis
            (
                "Users by project membership (top 5)",
                "MATCH (u:GitLabUser)-[:MEMBER_OF_PROJECT]->(p:GitLabProject) RETURN u.username, count(p) as project_count ORDER BY project_count DESC LIMIT 5",
                QueryVariant::SpecificProperties,
            ),
            // Relationship type distribution
            (
                "Relationship type distribution",
                "MATCH ()-[r]->() RETURN type(r) as rel_type, count(r) as count",
                QueryVariant::SpecificProperties,
            ),
            // Project -> Issue -> Assignee chain
            (
                "Project -> Issue -> Assignee chain",
                "MATCH (p:GitLabProject)<-[:BELONGS_TO_PROJECT]-(i:GitLabIssue)-[:ASSIGNED_TO]->(u:GitLabUser) RETURN p.name, i.title, u.username LIMIT 10",
                QueryVariant::SpecificProperties,
            ),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryVariant {
    FullNodes,
    SpecificProperties,
}

#[derive(Debug, Clone)]
pub struct BenchmarkResult {
    pub name: String,
    pub query: String,
    pub variant: QueryVariant,
    pub durations: Vec<Duration>,
    pub row_counts: Vec<usize>,
    pub successes: usize,
    pub failures: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore] // Requires running Memgraph instance with data
    fn test_single_query() -> Result<()> {
        let connection = MemgraphConnection::new("localhost", 7687)?;
        let mut benchmark = MemgraphBenchmark::new(connection);
        let results = benchmark.run_single_threaded_benchmarks()?;
        assert!(!results.is_empty());
        Ok(())
    }
}
