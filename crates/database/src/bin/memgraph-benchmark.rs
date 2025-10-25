use anyhow::{Context, Result};
use chrono::Local;
use database::gitlab_estimation::benchmark_results::{
    BenchmarkResultsAggregator, BenchmarkStatistics, MarkdownFormattable,
};
use database::gitlab_estimation::data_generator::{DatasetConfig, GitLabDataGenerator};
use database::gitlab_estimation::performance_tests::run_concurrent_query_benchmark;
use database::gitlab_estimation::schema::{GITLAB_NODE_TABLES, GITLAB_RELATIONSHIP_TABLES};
use database::memgraph::{MemgraphBenchmark, MemgraphConnection, MemgraphSchemaManager};
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};
use tracing::info;

const MEMGRAPH_HOST: &str = "localhost";
const MEMGRAPH_PORT: u16 = 7687;
const CONCURRENCY: usize = 4;
const RUNS_PER_QUERY: usize = 10;

#[derive(Debug)]
struct BenchmarkConfig {
    dataset_sizes: Vec<DatasetSize>,
    compare_kuzu: bool,
    kuzu_db_path: String,
    generate_only: bool,
    dry_run: bool,
    query_only: bool,
}

#[derive(Debug, Clone, Copy)]
enum DatasetSize {
    Small,
    Medium,
    Huge,
    Giant,
}

#[derive(Debug, Clone, Serialize)]
struct ImportMetrics {
    dataset_config: DatasetConfig,
    dataset_size_name: String,
    #[serde(serialize_with = "serialize_duration")]
    bulk_import_time: Duration,
    import_throughput: f64, // records per second
    final_db_size_mb: f64,
    storage_efficiency_ratio: f64,
    total_nodes: usize,
    total_relationships: usize,
}

fn serialize_duration<S>(duration: &Duration, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    serializer.serialize_f64(duration.as_secs_f64())
}

impl MarkdownFormattable for ImportMetrics {
    fn write_markdown_table(&self, writer: &mut dyn Write) -> std::io::Result<()> {
        writeln!(writer, "| Metric | Value | Description |")?;
        writeln!(writer, "|--------|-------|-------------|")?;
        writeln!(
            writer,
            "| Dataset Config | `{:?}` | Configuration parameters |",
            self.dataset_config
        )?;
        writeln!(
            writer,
            "| Bulk Import Time | {:.2}s | Time to import all data |",
            self.bulk_import_time.as_secs_f64()
        )?;
        writeln!(
            writer,
            "| Import Throughput | {:.0} records/s | Records imported per second |",
            self.import_throughput
        )?;
        writeln!(
            writer,
            "| Total Nodes | {} | Total number of nodes imported |",
            self.total_nodes
        )?;
        writeln!(
            writer,
            "| Total Relationships | {} | Total number of relationships imported |",
            self.total_relationships
        )?;

        if self.final_db_size_mb > 0.0 {
            writeln!(
                writer,
                "| Final Database Size | {:.2} MB | Size on disk |",
                self.final_db_size_mb
            )?;
            writeln!(
                writer,
                "| Storage Efficiency | {:.2} | Compression ratio |",
                self.storage_efficiency_ratio
            )?;
        }

        Ok(())
    }
}

impl DatasetSize {
    fn to_dataset_config(&self) -> DatasetConfig {
        match self {
            DatasetSize::Small => DatasetConfig::small(),
            DatasetSize::Medium => DatasetConfig::large(),
            DatasetSize::Huge => DatasetConfig::huge(),
            DatasetSize::Giant => DatasetConfig::giant(),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            DatasetSize::Small => "small",
            DatasetSize::Medium => "medium",
            DatasetSize::Huge => "huge",
            DatasetSize::Giant => "giant",
        }
    }

    fn from_str(s: &str) -> Result<Vec<Self>> {
        match s.to_lowercase().as_str() {
            "small" => Ok(vec![DatasetSize::Small]),
            "medium" => Ok(vec![DatasetSize::Medium]),
            "huge" => Ok(vec![DatasetSize::Huge]),
            "giant" => Ok(vec![DatasetSize::Giant]),
            "all" => Ok(vec![
                DatasetSize::Small,
                DatasetSize::Medium,
                DatasetSize::Huge,
                DatasetSize::Giant,
            ]),
            _ => Err(anyhow::anyhow!(
                "Invalid dataset size. Use: small, medium, huge, giant, or all"
            )),
        }
    }
}

fn main() -> Result<()> {
    // Initialize basic logging using the tracing crate
    tracing::subscriber::set_global_default(
        tracing_subscriber::FmtSubscriber::builder()
            .with_max_level(tracing::Level::DEBUG)
            .finish(),
    )
    .expect("Failed to set subscriber");

    // Parse command line arguments
    let args: Vec<String> = std::env::args().collect();
    let config = parse_args(&args)?;

    info!("Starting Memgraph benchmark with config: {:?}", config);

    // Run the benchmark
    run_benchmark(&config)?;

    Ok(())
}

fn parse_args(args: &[String]) -> Result<BenchmarkConfig> {
    let mut dataset_sizes = vec![
        DatasetSize::Small,
        DatasetSize::Medium,
        DatasetSize::Huge,
        DatasetSize::Giant,
    ]; // Default: all sizes
    let mut compare_kuzu = false;
    let mut kuzu_db_path = "kuzu_benchmark_db".to_string();
    let mut generate_only = false;
    let mut dry_run = false;
    let mut query_only = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--dataset-size" => {
                i += 1;
                if i < args.len() {
                    dataset_sizes = DatasetSize::from_str(&args[i])?;
                }
            }
            "--compare-kuzu" => {
                compare_kuzu = true;
            }
            "--kuzu-db-path" => {
                i += 1;
                if i < args.len() {
                    kuzu_db_path = args[i].clone();
                }
            }
            "--generate-only" => {
                generate_only = true;
            }
            "--dry-run" => {
                dry_run = true;
            }
            "--query-only" => {
                query_only = true;
            }
            "--help" | "-h" => {
                print_help();
                std::process::exit(0);
            }
            _ => {
                eprintln!("Unknown argument: {}", args[i]);
                print_help();
                std::process::exit(1);
            }
        }
        i += 1;
    }

    Ok(BenchmarkConfig {
        dataset_sizes,
        compare_kuzu,
        kuzu_db_path,
        generate_only,
        dry_run,
        query_only,
    })
}

fn print_help() {
    println!("Memgraph Performance Benchmark");
    println!();
    println!("Usage: memgraph-benchmark [OPTIONS]");
    println!();
    println!("Options:");
    println!("  --dataset-size <SIZE>        Dataset size: small, medium, huge, giant, or all");
    println!("                               (default: all - runs all dataset sizes)");
    println!("  --compare-kuzu               Also run benchmarks on Kuzu for comparison");
    println!("  --kuzu-db-path <PATH>        Kuzu database path (default: kuzu_benchmark_db)");
    println!("  --generate-only              Only generate dataset, skip Memgraph benchmarks");
    println!("  --dry-run                    Dry run: only parse arguments and print help");
    println!(
        "  --query-only                 Only run query benchmarks, skip Memgraph setup and data import"
    );
    println!("  --help, -h                   Show this help message");
    println!();
    println!(
        "Results are exported to benches/ directory with timestamp in CSV, JSON, and Markdown formats."
    );
}

fn run_benchmark(config: &BenchmarkConfig) -> Result<()> {
    // Create benches directory if it doesn't exist
    fs::create_dir_all("benches").context("Failed to create benches directory")?;

    // Handle dry-run mode
    if config.dry_run {
        info!("=== DRY RUN MODE ===");
        info!("Generating import queries without executing them");
        info!("");

        let parquet_dir = "gitlab_test_data".to_string();
        MemgraphSchemaManager::print_import_queries(&parquet_dir)?;
        return Ok(());
    }

    // Run benchmarks for each dataset size
    for dataset_size in &config.dataset_sizes {
        info!("\n========================================");
        info!("Starting benchmark for {} dataset", dataset_size.name());
        info!("========================================\n");

        // Create size-specific subdirectory
        let size_dir = format!("benches/{}", dataset_size.name());
        fs::create_dir_all(&size_dir)
            .context(format!("Failed to create {} directory", size_dir))?;

        if config.generate_only {
            info!(
                "Skipping Memgraph setup and benchmarks for {} (generate-only mode)",
                dataset_size.name()
            );
            info!("Phase 1: Generating dataset");
            let gen_start = Instant::now();
            let size_name = dataset_size.name();
            let parquet_dir = format!("gitlab_benchmark_data/{}", size_name);
            fs::create_dir_all(&parquet_dir).context("Failed to create parquet directory")?;
            GitLabDataGenerator::export_dataset_streaming(
                &dataset_size.to_dataset_config(),
                &parquet_dir,
            )?;
            info!("Dataset generation completed in {:?}", gen_start.elapsed());
        } else {
            run_single_dataset_benchmark(*dataset_size, config)?;
        }
    }

    info!("\n========================================");
    info!("All benchmarks completed successfully!");
    info!("========================================");
    Ok(())
}

fn run_single_dataset_benchmark(dataset_size: DatasetSize, config: &BenchmarkConfig) -> Result<()> {
    let dataset_config = dataset_size.to_dataset_config();
    let size_name = dataset_size.name();

    // Use size-specific directories for data
    let parquet_dir = "gitlab_test_data".to_string();

    // Handle query-only mode: skip data import and run only benchmarks
    if config.query_only {
        info!("Query-only mode: Skipping data import and schema setup");
        info!("Running query benchmarks against existing database");

        // Phase 3: Run Memgraph benchmarks directly
        let memgraph_results = run_memgraph_benchmarks()?;

        // Phase 4: Optionally run Kuzu benchmarks
        let kuzu_results = if config.compare_kuzu {
            info!("Running Kuzu benchmarks for comparison");
            Some(run_kuzu_benchmarks(
                &config.kuzu_db_path,
                &parquet_dir,
                &dataset_config,
            )?)
        } else {
            None
        };

        // Phase 5: Write results (use placeholder import metrics)
        let placeholder_metrics = ImportMetrics {
            dataset_config: dataset_config.clone(),
            dataset_size_name: dataset_size.name().to_string(),
            bulk_import_time: Duration::ZERO,
            import_throughput: 0.0,
            final_db_size_mb: 0.0,
            storage_efficiency_ratio: 0.0,
            total_nodes: 0,
            total_relationships: 0,
        };
        write_results(
            dataset_size,
            placeholder_metrics,
            memgraph_results,
            kuzu_results,
        )?;

        info!(
            "Query-only benchmark for {} dataset completed successfully!",
            size_name
        );
        return Ok(());
    }

    // Phase 1: Generate or reuse data
    info!("Phase 1: Checking for existing dataset or generating new one");
    let gen_start = Instant::now();

    // Check if parquet data already exists
    let data_already_exists = Path::new(&parquet_dir).exists()
        && fs::read_dir(&parquet_dir)
            .map(|mut dir| dir.next().is_some())
            .unwrap_or(false);

    if data_already_exists {
        info!("Reusing existing dataset at {}", parquet_dir);
    } else {
        info!("Generating new dataset");
        fs::create_dir_all(&parquet_dir).context("Failed to create parquet directory")?;
        GitLabDataGenerator::export_dataset_streaming(&dataset_config, &parquet_dir)?;
    }
    info!("Dataset phase completed in {:?}", gen_start.elapsed());

    // Phase 2: Prepare Memgraph
    info!("Phase 2: Setting up Memgraph");
    let connection = MemgraphConnection::new(MEMGRAPH_HOST, MEMGRAPH_PORT)
        .context("Failed to connect to Memgraph")?;

    let mut schema_manager = MemgraphSchemaManager::new(connection);

    // Initialize schema
    schema_manager.initialize_schema()?;

    // Import data directly from Parquet using DuckDB
    info!("Importing data from Parquet files using DuckDB");
    let import_start = Instant::now();
    schema_manager.import_data_from_parquet(&parquet_dir)?;
    let import_duration = import_start.elapsed();
    info!("Data import completed in {:?}", import_duration);

    // Validate data and collect metrics
    let import_metrics = collect_import_metrics(
        &mut schema_manager,
        &dataset_config,
        dataset_size,
        import_duration,
    )?;

    // Phase 3: Run Memgraph benchmarks
    info!("Phase 3: Running Memgraph benchmarks");
    let memgraph_results = run_memgraph_benchmarks()?;

    // Phase 4: Optionally run Kuzu benchmarks
    let kuzu_results = if config.compare_kuzu {
        info!("Phase 4: Running Kuzu benchmarks for comparison");
        Some(run_kuzu_benchmarks(
            &config.kuzu_db_path,
            &parquet_dir,
            &dataset_config,
        )?)
    } else {
        None
    };

    // Phase 5: Write results with timestamp
    info!("Phase 5: Writing results");
    write_results(dataset_size, import_metrics, memgraph_results, kuzu_results)?;

    info!(
        "Benchmark for {} dataset completed successfully!",
        size_name
    );
    Ok(())
}

fn collect_import_metrics(
    schema_manager: &mut MemgraphSchemaManager,
    dataset_config: &DatasetConfig,
    dataset_size: DatasetSize,
    import_duration: Duration,
) -> Result<ImportMetrics> {
    info!("Collecting import metrics");

    // Check node counts
    let mut total_nodes = 0;
    for &table in GITLAB_NODE_TABLES.iter() {
        let count = schema_manager.get_node_count(table.name)?;
        info!("Node count for {}: {}", table.name, count);
        total_nodes += count;
    }

    // Check relationship counts
    let mut total_relationships = 0;
    for &rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
        let count = schema_manager.get_relationship_count(rel_table.name)?;
        info!("Relationship count for {}: {}", rel_table.name, count);
        total_relationships += count;
    }

    // Calculate throughput (records per second)
    let total_records = total_nodes + total_relationships;
    let import_throughput = if import_duration.as_secs_f64() > 0.0 {
        total_records as f64 / import_duration.as_secs_f64()
    } else {
        0.0
    };

    // For Memgraph, database size and storage efficiency would require
    // querying storage stats. For now, we'll use placeholder values
    // TODO: Query Memgraph for actual storage stats if available
    let final_db_size_mb = 0.0;
    let storage_efficiency_ratio = 0.0;

    Ok(ImportMetrics {
        dataset_config: dataset_config.clone(),
        dataset_size_name: dataset_size.name().to_string(),
        bulk_import_time: import_duration,
        import_throughput,
        final_db_size_mb,
        storage_efficiency_ratio,
        total_nodes,
        total_relationships,
    })
}

fn run_memgraph_benchmarks() -> Result<BenchmarkResultsAggregator> {
    let results = MemgraphBenchmark::run_concurrent_benchmarks(
        MEMGRAPH_HOST,
        MEMGRAPH_PORT,
        CONCURRENCY,
        RUNS_PER_QUERY,
    )?;

    let mut aggregator = BenchmarkResultsAggregator::new();

    for result in results {
        let variant_suffix = match result.variant {
            database::memgraph::QueryVariant::FullNodes => " [full]",
            database::memgraph::QueryVariant::SpecificProperties => " [specific]",
        };

        let stats = BenchmarkStatistics::from_measurements(
            format!("{}{}", result.name, variant_suffix),
            result.query,
            &result.durations,
            &result.row_counts,
            result.successes,
            result.failures,
        );
        aggregator.add(stats);
    }

    aggregator.print_summary("Memgraph");
    Ok(aggregator)
}

fn run_kuzu_benchmarks(
    db_path: &str,
    _parquet_dir: &str,
    _config: &DatasetConfig,
) -> Result<BenchmarkResultsAggregator> {
    // Use existing Kuzu benchmark infrastructure
    let kuzu_results = run_concurrent_query_benchmark(db_path, CONCURRENCY, RUNS_PER_QUERY)
        .context("Failed to run Kuzu benchmarks")?;

    let mut aggregator = BenchmarkResultsAggregator::new();

    for result in kuzu_results {
        let stats = BenchmarkStatistics::from_measurements(
            result.name,
            result.query,
            &result.durations,
            &result.row_counts,
            result.successes,
            result.failures,
        );
        aggregator.add(stats);
    }

    aggregator.print_summary("Kuzu");
    Ok(aggregator)
}

fn write_results(
    dataset_size: DatasetSize,
    import_metrics: ImportMetrics,
    memgraph_results: BenchmarkResultsAggregator,
    kuzu_results: Option<BenchmarkResultsAggregator>,
) -> Result<()> {
    // Generate timestamp
    let timestamp = Local::now().format("%Y-%m-%dT%H-%M-%S").to_string();
    let size_name = dataset_size.name();

    // Generate file paths with size-specific subdirectory
    let csv_path = format!("benches/{}/benchmark_{}.csv", size_name, timestamp);
    let json_path = format!("benches/{}/benchmark_{}.json", size_name, timestamp);
    let md_path = format!("benches/{}/benchmark_{}.md", size_name, timestamp);

    // Write CSV
    memgraph_results.write_to_csv(&csv_path, "memgraph")?;
    if let Some(ref kuzu_results) = kuzu_results {
        kuzu_results.append_to_csv(&csv_path, "kuzu")?;
    }
    info!("CSV results written to {}", csv_path);

    // Write JSON
    memgraph_results.write_to_json(
        &json_path,
        "memgraph",
        &import_metrics,
        kuzu_results.as_ref(),
    )?;
    info!("JSON results written to {}", json_path);

    // Write Markdown
    memgraph_results.write_to_markdown(
        &md_path,
        "memgraph",
        &import_metrics,
        kuzu_results.as_ref(),
    )?;
    info!("Markdown results written to {}", md_path);

    Ok(())
}
