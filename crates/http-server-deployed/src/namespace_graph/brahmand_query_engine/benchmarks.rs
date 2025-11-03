/// Performance benchmarks for the Brahmand Query Engine with ClickHouse
///
/// Comprehensive load testing under high concurrency using the actual QueryingService
/// and brahmand query planner.

#[cfg(test)]
mod tests {
    use crate::namespace_graph::{
        brahmand_query_engine::{explore_neighborhood, NeighborhoodRequest},
        querying::service::QueryingService,
        tools::schema::{
            AggFunction, Aggregation, Direction, Filter, FilterValue, GraphToolCall, NodeLabel,
            NodeSelector, OrderBy, OrderDirection, QueryType, RelationshipSelector,
            RelationshipType,
        },
    };
    use database::{kuzu::database::KuzuDatabase, querying::service::DatabaseQueryingService};
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    // ============================================================================
    // HELPER FUNCTIONS
    // ============================================================================

    fn create_querying_service() -> (QueryingService, PathBuf) {
        let kuzu_db = Arc::new(KuzuDatabase::new());
        let db_service = Box::new(DatabaseQueryingService::new(kuzu_db));
        let service = QueryingService::new(db_service);
        let db_path = PathBuf::from("clickhouse://");
        (service, db_path)
    }

    fn is_clickhouse_available() -> bool {
        std::env::var("NAMESPACE_GRAPH_CLICKHOUSE_URL").is_ok()
    }

    fn skip_if_no_clickhouse() {
        if !is_clickhouse_available() {
            println!("⚠️  Skipping: ClickHouse not configured");
            println!("   Set NAMESPACE_GRAPH_CLICKHOUSE_URL environment variable");
            panic!("Test skipped - ClickHouse not available");
        }
    }

    /// Create a simple traversal query (issues in a project)
    fn create_simple_traversal_query(project_id: i64) -> GraphToolCall {
        GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    node_ids: Some(vec![project_id]),
                    filters: HashMap::new(),
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![RelationshipSelector {
                rel_type: RelationshipType::Single("ISSUE_IN_PROJECT".to_string()),
                from: "i".to_string(),
                to: "p".to_string(),
                min_hops: 1,
                max_hops: 1,
                direction: Direction::Outgoing,
                filters: HashMap::new(),
            }],
            aggregations: vec![],
            path: None,
            limit: Some(30),
            order_by: None,
            aggregation_sort: None,
        }
    }

    /// Create an aggregation query (count issues per project)
    fn create_aggregation_query() -> GraphToolCall {
        GraphToolCall {
            query_type: QueryType::Aggregation,
            nodes: vec![
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![RelationshipSelector {
                rel_type: RelationshipType::Single("ISSUE_IN_PROJECT".to_string()),
                from: "i".to_string(),
                to: "p".to_string(),
                min_hops: 1,
                max_hops: 1,
                direction: Direction::Outgoing,
                filters: HashMap::new(),
            }],
            aggregations: vec![Aggregation {
                function: AggFunction::Count,
                target: Some("i".to_string()),
                property: None,
                group_by: Some("p".to_string()),
                alias: Some("issue_count".to_string()),
            }],
            path: None,
            limit: Some(30),
            order_by: None,
            aggregation_sort: Some(crate::namespace_graph::tools::schema::AggregationSort {
                agg_index: 0,
                direction: OrderDirection::DESC,
            }),
        }
    }

    /// Create a filtered query (open issues only)
    fn create_filtered_query(project_id: i64) -> GraphToolCall {
        let mut filters = HashMap::new();
        filters.insert(
            "state_id".to_string(),
            Filter::Simple(FilterValue::String("1".to_string())),
        );

        GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    node_ids: Some(vec![project_id]),
                    filters: HashMap::new(),
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters,
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![RelationshipSelector {
                rel_type: RelationshipType::Single("ISSUE_IN_PROJECT".to_string()),
                from: "i".to_string(),
                to: "p".to_string(),
                min_hops: 1,
                max_hops: 1,
                direction: Direction::Outgoing,
                filters: HashMap::new(),
            }],
            aggregations: vec![],
            path: None,
            limit: Some(30),
            order_by: None,
            aggregation_sort: None,
        }
    }

    // ============================================================================
    // METRICS COLLECTION
    // ============================================================================

    #[derive(Debug)]
    struct LoadTestMetrics {
        successful_requests: AtomicUsize,
        failed_requests: AtomicUsize,
        durations: Mutex<Vec<Duration>>,
    }

    impl LoadTestMetrics {
        fn new() -> Self {
            Self {
                successful_requests: AtomicUsize::new(0),
                failed_requests: AtomicUsize::new(0),
                durations: Mutex::new(Vec::new()),
            }
        }

        fn record_success(&self, duration: Duration) {
            self.successful_requests.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut durations) = self.durations.lock() {
                durations.push(duration);
            }
        }

        fn record_failure(&self) {
            self.failed_requests.fetch_add(1, Ordering::Relaxed);
        }

        fn print_report(&self, test_name: &str, total_duration: Duration) {
            let successes = self.successful_requests.load(Ordering::Relaxed);
            let failures = self.failed_requests.load(Ordering::Relaxed);
            let total = successes + failures;

            println!("\n╔════════════════════════════════════════════════════════════════╗");
            println!("║  {} Load Test Results", test_name);
            println!("╚════════════════════════════════════════════════════════════════╝");
            println!("Total requests:    {}", total);
            println!(
                "Successful:        {} ({:.1}%)",
                successes,
                (successes as f64 / total as f64) * 100.0
            );
            println!(
                "Failed:            {} ({:.1}%)",
                failures,
                (failures as f64 / total as f64) * 100.0
            );
            println!("Test duration:     {:.2}s", total_duration.as_secs_f64());
            println!(
                "Throughput:        {:.2} req/s",
                successes as f64 / total_duration.as_secs_f64()
            );

            if let Ok(mut durations) = self.durations.lock() {
                if !durations.is_empty() {
                    durations.sort();
                    let min = durations[0].as_secs_f64() * 1000.0;
                    let max = durations[durations.len() - 1].as_secs_f64() * 1000.0;
                    let p50 = durations[durations.len() / 2].as_secs_f64() * 1000.0;
                    let p95 =
                        durations[(durations.len() as f64 * 0.95) as usize].as_secs_f64() * 1000.0;
                    let p99 =
                        durations[(durations.len() as f64 * 0.99) as usize].as_secs_f64() * 1000.0;
                    let avg: f64 = durations.iter().map(|d| d.as_secs_f64() * 1000.0).sum::<f64>()
                        / durations.len() as f64;

                    println!("\nLatency (ms):");
                    println!("  Min:  {:.2}", min);
                    println!("  p50:  {:.2}", p50);
                    println!("  Avg:  {:.2}", avg);
                    println!("  p95:  {:.2}", p95);
                    println!("  p99:  {:.2}", p99);
                    println!("  Max:  {:.2}", max);
                }
            }
        }
    }

    // ============================================================================
    // SINGLE QUERY BENCHMARKS
    // ============================================================================

    #[test]
    #[ignore]
    fn benchmark_01_neighborhood_1hop() {
        skip_if_no_clickhouse();

        let (service, db_path) = create_querying_service();

        let request = NeighborhoodRequest {
            start_label: NodeLabel::Issue,
            start_id: 1,
            max_hops: 1,
            limit: Some(30),
            include_labels: None,
            exclude_labels: None,
            relationship_types: None,
        };

        println!("\n=== Benchmark: 1-hop Neighborhood ===");
        let start = Instant::now();
        let result = explore_neighborhood(&service, &db_path, request);
        let duration = start.elapsed();

        match result {
            Ok(neighborhood) => {
                println!("✓ Duration: {:.2}ms", duration.as_secs_f64() * 1000.0);
                println!("  Nodes: {}", neighborhood.nodes.len());
                println!("  Relationships: {}", neighborhood.relationships.len());
                println!("  SQL queries: {}", neighborhood.sql.len());

                // Print generated SQL
                println!("\n📝 Generated SQL:");
                for (i, sql) in neighborhood.sql.iter().enumerate() {
                    println!("  Query {}:", i + 1);
                    println!("  {}", sql.replace('\n', "\n  "));
                    println!();
                }

                assert!(!neighborhood.nodes.is_empty());
            }
            Err(e) => panic!("Query failed: {:?}", e),
        }
    }

    #[test]
    #[ignore]
    fn benchmark_02_neighborhood_2hop() {
        skip_if_no_clickhouse();

        let (service, db_path) = create_querying_service();

        let request = NeighborhoodRequest {
            start_label: NodeLabel::Issue,
            start_id: 1,
            max_hops: 2,
            limit: Some(30),
            include_labels: None,
            exclude_labels: None,
            relationship_types: None,
        };

        println!("\n=== Benchmark: 2-hop Neighborhood ===");
        let start = Instant::now();
        let result = explore_neighborhood(&service, &db_path, request);
        let duration = start.elapsed();

        match result {
            Ok(neighborhood) => {
                println!("✓ Duration: {:.2}ms", duration.as_secs_f64() * 1000.0);
                println!("  Nodes: {}", neighborhood.nodes.len());
                println!("  Relationships: {}", neighborhood.relationships.len());

                println!("\n📝 Generated SQL:");
                for (i, sql) in neighborhood.sql.iter().enumerate() {
                    println!("  Query {}:", i + 1);
                    println!("  {}", sql.replace('\n', "\n  "));
                    println!();
                }

                assert!(!neighborhood.nodes.is_empty());
            }
            Err(e) => panic!("Query failed: {:?}", e),
        }
    }

    #[test]
    #[ignore]
    fn benchmark_03_neighborhood_3hop() {
        skip_if_no_clickhouse();

        let (service, db_path) = create_querying_service();

        let request = NeighborhoodRequest {
            start_label: NodeLabel::Issue,
            start_id: 1,
            max_hops: 3,
            limit: Some(30),
            include_labels: None,
            exclude_labels: None,
            relationship_types: None,
        };

        println!("\n=== Benchmark: 3-hop Neighborhood (Max) ===");
        let start = Instant::now();
        let result = explore_neighborhood(&service, &db_path, request);
        let duration = start.elapsed();

        match result {
            Ok(neighborhood) => {
                println!("✓ Duration: {:.2}ms", duration.as_secs_f64() * 1000.0);
                println!("  Nodes: {}", neighborhood.nodes.len());
                println!("  Relationships: {}", neighborhood.relationships.len());
                assert!(!neighborhood.nodes.is_empty());
            }
            Err(e) => panic!("Query failed: {:?}", e),
        }
    }

    #[test]
    #[ignore]
    fn benchmark_04_simple_traversal() {
        skip_if_no_clickhouse();

        let (mut service, db_path) = create_querying_service();
        let tool_call = create_simple_traversal_query(10);

        println!("\n=== Benchmark: Simple Traversal (Issues in Project) ===");
        let start = Instant::now();
        let result = service.execute_tool_call(db_path, &tool_call);
        let duration = start.elapsed();

        match result {
            Ok(response) => {
                println!("✓ Duration: {:.2}ms", duration.as_secs_f64() * 1000.0);
                println!("  Rows: {}", response.row_count);

                println!("\n📝 Generated SQL:");
                println!("  {}", response.sql.replace('\n', "\n  "));

                assert!(response.row_count > 0);
            }
            Err(e) => panic!("Query failed: {:?}", e),
        }
    }

    #[test]
    #[ignore]
    fn benchmark_05_filtered_traversal() {
        skip_if_no_clickhouse();

        let (mut service, db_path) = create_querying_service();
        let tool_call = create_filtered_query(10);

        println!("\n=== Benchmark: Filtered Traversal (Open Issues) ===");
        let start = Instant::now();
        let result = service.execute_tool_call(db_path, &tool_call);
        let duration = start.elapsed();

        match result {
            Ok(response) => {
                println!("✓ Duration: {:.2}ms", duration.as_secs_f64() * 1000.0);
                println!("  Rows: {}", response.row_count);

                println!("\n📝 Generated SQL:");
                println!("  {}", response.sql.replace('\n', "\n  "));

                // row_count can be 0 if no open issues
            }
            Err(e) => panic!("Query failed: {:?}", e),
        }
    }

    #[test]
    #[ignore]
    fn benchmark_06_aggregation() {
        skip_if_no_clickhouse();

        let (mut service, db_path) = create_querying_service();
        let tool_call = create_aggregation_query();

        println!("\n=== Benchmark: Aggregation (Issues per Project) ===");
        let start = Instant::now();
        let result = service.execute_tool_call(db_path, &tool_call);
        let duration = start.elapsed();

        match result {
            Ok(response) => {
                println!("✓ Duration: {:.2}ms", duration.as_secs_f64() * 1000.0);
                println!("  Rows: {}", response.row_count);

                println!("\n📝 Generated SQL:");
                println!("  {}", response.sql.replace('\n', "\n  "));

                assert!(response.row_count > 0);
            }
            Err(e) => panic!("Query failed: {:?}", e),
        }
    }

    #[test]
    #[ignore]
    fn benchmark_07_neighborhood_with_filters() {
        skip_if_no_clickhouse();

        let (service, db_path) = create_querying_service();

        let mut include_labels = HashSet::new();
        include_labels.insert(NodeLabel::Project);
        include_labels.insert(NodeLabel::User);

        let request = NeighborhoodRequest {
            start_label: NodeLabel::Issue,
            start_id: 1,
            max_hops: 2,
            limit: Some(30),
            include_labels: Some(include_labels),
            exclude_labels: None,
            relationship_types: None,
        };

        println!("\n=== Benchmark: Filtered Neighborhood (Project+User only) ===");
        let start = Instant::now();
        let result = explore_neighborhood(&service, &db_path, request);
        let duration = start.elapsed();

        match result {
            Ok(neighborhood) => {
                println!("✓ Duration: {:.2}ms", duration.as_secs_f64() * 1000.0);
                println!("  Nodes: {}", neighborhood.nodes.len());
                println!("  Relationships: {}", neighborhood.relationships.len());
                assert!(!neighborhood.nodes.is_empty());
            }
            Err(e) => panic!("Query failed: {:?}", e),
        }
    }

    // ============================================================================
    // CONCURRENT LOAD TESTS
    // ============================================================================

    fn run_neighborhood_load_test(
        test_name: &str,
        concurrency: usize,
        requests_per_thread: usize,
    ) {
        skip_if_no_clickhouse();

        println!("\n╔════════════════════════════════════════════════════════════════╗");
        println!("║  Load Test: {} ({} threads)", test_name, concurrency);
        println!("╚════════════════════════════════════════════════════════════════╝");

        let total_requests = concurrency * requests_per_thread;
        let metrics = Arc::new(LoadTestMetrics::new());
        let test_start = Instant::now();

        let handles: Vec<_> = (0..concurrency)
            .map(|thread_id| {
                let metrics = Arc::clone(&metrics);
                thread::spawn(move || {
                    let (service, db_path) = create_querying_service();

                    for i in 0..requests_per_thread {
                        let issue_id = ((thread_id * requests_per_thread + i) % 100 + 1) as i64;

                        let request = NeighborhoodRequest {
                            start_label: NodeLabel::Issue,
                            start_id: issue_id,
                            max_hops: 2,
                            limit: Some(30),
                            include_labels: None,
                            exclude_labels: None,
                            relationship_types: None,
                        };

                        let start = Instant::now();
                        match explore_neighborhood(&service, &db_path, request) {
                            Ok(_) => metrics.record_success(start.elapsed()),
                            Err(_) => metrics.record_failure(),
                        }
                    }
                })
            })
            .collect();

        for handle in handles {
            handle.join().unwrap();
        }

        let total_duration = test_start.elapsed();
        metrics.print_report(test_name, total_duration);
    }

    fn run_tool_call_load_test(
        test_name: &str,
        concurrency: usize,
        requests_per_thread: usize,
    ) {
        skip_if_no_clickhouse();

        println!("\n╔════════════════════════════════════════════════════════════════╗");
        println!("║  Load Test: {} ({} threads)", test_name, concurrency);
        println!("╚════════════════════════════════════════════════════════════════╝");

        let total_requests = concurrency * requests_per_thread;
        let metrics = Arc::new(LoadTestMetrics::new());
        let test_start = Instant::now();

        let handles: Vec<_> = (0..concurrency)
            .map(|thread_id| {
                let metrics = Arc::clone(&metrics);
                thread::spawn(move || {
                    let (mut service, db_path) = create_querying_service();

                    for i in 0..requests_per_thread {
                        let project_id = ((thread_id * requests_per_thread + i) % 50 + 10) as i64;
                        let tool_call = create_simple_traversal_query(project_id);

                        let start = Instant::now();
                        match service.execute_tool_call(db_path.clone(), &tool_call) {
                            Ok(_) => metrics.record_success(start.elapsed()),
                            Err(_) => metrics.record_failure(),
                        }
                    }
                })
            })
            .collect();

        for handle in handles {
            handle.join().unwrap();
        }

        let total_duration = test_start.elapsed();
        metrics.print_report(test_name, total_duration);
    }

    fn run_mixed_workload_test(
        test_name: &str,
        concurrency: usize,
        requests_per_thread: usize,
    ) {
        skip_if_no_clickhouse();

        println!("\n╔════════════════════════════════════════════════════════════════╗");
        println!("║  Load Test: {} ({} threads)", test_name, concurrency);
        println!("╚════════════════════════════════════════════════════════════════╝");

        let total_requests = concurrency * requests_per_thread;
        let metrics = Arc::new(LoadTestMetrics::new());
        let test_start = Instant::now();

        let handles: Vec<_> = (0..concurrency)
            .map(|thread_id| {
                let metrics = Arc::clone(&metrics);
                thread::spawn(move || {
                    let (mut service, db_path) = create_querying_service();

                    for i in 0..requests_per_thread {
                        let start = Instant::now();

                        // Mix different query types
                        let result = match i % 4 {
                            0 => {
                                // 1-hop neighborhood
                                let request = NeighborhoodRequest {
                                    start_label: NodeLabel::Issue,
                                    start_id: ((thread_id * requests_per_thread + i) % 100 + 1)
                                        as i64,
                                    max_hops: 1,
                                    limit: Some(30),
                                    include_labels: None,
                                    exclude_labels: None,
                                    relationship_types: None,
                                };
                                explore_neighborhood(&service, &db_path, request).map(|_| ())
                            }
                            1 => {
                                // 2-hop neighborhood
                                let request = NeighborhoodRequest {
                                    start_label: NodeLabel::Project,
                                    start_id: ((thread_id * requests_per_thread + i) % 50 + 10)
                                        as i64,
                                    max_hops: 2,
                                    limit: Some(30),
                                    include_labels: None,
                                    exclude_labels: None,
                                    relationship_types: None,
                                };
                                explore_neighborhood(&service, &db_path, request).map(|_| ())
                            }
                            2 => {
                                // Simple traversal via tool call
                                let project_id =
                                    ((thread_id * requests_per_thread + i) % 50 + 10) as i64;
                                let tool_call = create_simple_traversal_query(project_id);
                                service
                                    .execute_tool_call(db_path.clone(), &tool_call)
                                    .map(|_| ())
                            }
                            _ => {
                                // Aggregation via tool call
                                let tool_call = create_aggregation_query();
                                service
                                    .execute_tool_call(db_path.clone(), &tool_call)
                                    .map(|_| ())
                            }
                        };

                        match result {
                            Ok(_) => metrics.record_success(start.elapsed()),
                            Err(_) => metrics.record_failure(),
                        }
                    }
                })
            })
            .collect();

        for handle in handles {
            handle.join().unwrap();
        }

        let total_duration = test_start.elapsed();
        metrics.print_report(test_name, total_duration);
    }

    #[test]
    #[ignore]
    fn load_test_10_low_concurrency_neighborhood() {
        run_neighborhood_load_test("Neighborhood 2-hop", 4, 25);
    }

    #[test]
    #[ignore]
    fn load_test_11_medium_concurrency_neighborhood() {
        run_neighborhood_load_test("Neighborhood 2-hop", 8, 25);
    }

    #[test]
    #[ignore]
    fn load_test_12_high_concurrency_neighborhood() {
        run_neighborhood_load_test("Neighborhood 2-hop", 16, 25);
    }

    #[test]
    #[ignore]
    fn load_test_13_extreme_concurrency_neighborhood() {
        run_neighborhood_load_test("Neighborhood 2-hop", 32, 20);
    }

    #[test]
    #[ignore]
    fn load_test_14_tool_call_traversal() {
        run_tool_call_load_test("Tool Call Traversal", 8, 25);
    }

    #[test]
    #[ignore]
    fn load_test_15_mixed_workload() {
        run_mixed_workload_test("Mixed Workload", 12, 20);
    }

    #[test]
    #[ignore]
    fn load_test_16_sustained_load() {
        skip_if_no_clickhouse();

        println!("\n╔════════════════════════════════════════════════════════════════╗");
        println!("║  Load Test: Sustained Load (8 threads, 30 seconds)            ║");
        println!("╚════════════════════════════════════════════════════════════════╝");

        let concurrency = 8;
        let test_duration_secs = 30;
        let metrics = Arc::new(LoadTestMetrics::new());
        let test_start = Instant::now();
        let stop_flag = Arc::new(AtomicUsize::new(0));

        let handles: Vec<_> = (0..concurrency)
            .map(|thread_id| {
                let metrics = Arc::clone(&metrics);
                let stop_flag = Arc::clone(&stop_flag);
                thread::spawn(move || {
                    let (service, db_path) = create_querying_service();
                    let mut request_count = 0;

                    while stop_flag.load(Ordering::Relaxed) == 0 {
                        let issue_id = ((thread_id * 1000 + request_count) % 100 + 1) as i64;

                        let request = NeighborhoodRequest {
                            start_label: NodeLabel::Issue,
                            start_id: issue_id,
                            max_hops: 2,
                            limit: Some(30),
                            include_labels: None,
                            exclude_labels: None,
                            relationship_types: None,
                        };

                        let start = Instant::now();
                        match explore_neighborhood(&service, &db_path, request) {
                            Ok(_) => metrics.record_success(start.elapsed()),
                            Err(_) => metrics.record_failure(),
                        }

                        request_count += 1;
                        thread::sleep(Duration::from_millis(10));
                    }
                })
            })
            .collect();

        thread::sleep(Duration::from_secs(test_duration_secs));
        stop_flag.store(1, Ordering::Relaxed);

        for handle in handles {
            handle.join().unwrap();
        }

        let total_duration = test_start.elapsed();
        metrics.print_report(
            &format!("Sustained ({} seconds)", test_duration_secs),
            total_duration,
        );
    }

    #[test]
    #[ignore]
    fn load_test_99_comprehensive_suite() {
        skip_if_no_clickhouse();

        println!("\n╔════════════════════════════════════════════════════════════════╗");
        println!("║         Brahmand Query Engine - Comprehensive Suite          ║");
        println!("╚════════════════════════════════════════════════════════════════╝");

        // Test different concurrency levels
        for &concurrency in &[4, 8, 16, 32] {
            run_neighborhood_load_test(
                &format!("Suite: {} threads", concurrency),
                concurrency,
                20,
            );
        }

        println!("\n╔════════════════════════════════════════════════════════════════╗");
        println!("║                   Suite Complete                               ║");
        println!("╚════════════════════════════════════════════════════════════════╝");
    }
}
