use anyhow::{Context, Result};
use database::gitlab_estimation::benchmark_results::{
    BenchmarkResultsAggregator, BenchmarkStatistics,
};
use database::gitlab_estimation::data_generator::{DatasetConfig, GitLabDataGenerator};
use database::gitlab_estimation::performance_tests::run_concurrent_query_benchmark;
use database::gitlab_estimation::schema::{GITLAB_NODE_TABLES, GITLAB_RELATIONSHIP_TABLES};
use database::memgraph::{MemgraphBenchmark, MemgraphConnection, MemgraphSchemaManager};
use std::time::Instant;
use tracing::info;

#[derive(Debug)]
struct BenchmarkConfig {
    memgraph_host: String,
    memgraph_port: u16,
    dataset_size: DatasetSize,
    concurrency: usize,
    runs_per_query: usize,
    output_file: String,
    compare_kuzu: bool,
    kuzu_db_path: String,
}

#[derive(Debug, Clone, Copy)]
enum DatasetSize {
    Small,
    Medium,
    Large,
}

impl DatasetSize {
    fn to_dataset_config(&self) -> DatasetConfig {
        match self {
            DatasetSize::Small => DatasetConfig::small(),
            DatasetSize::Medium => DatasetConfig::large(), // Use 'large' as medium size
            DatasetSize::Large => DatasetConfig::huge(),
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "small" => Some(DatasetSize::Small),
            "medium" => Some(DatasetSize::Medium),
            "large" => Some(DatasetSize::Large),
            _ => None,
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
    let mut memgraph_host = "localhost".to_string();
    let mut memgraph_port = 7687;
    let mut dataset_size = DatasetSize::Medium;
    let mut concurrency = 4;
    let mut runs_per_query = 10;
    let mut output_file = "benchmark_results.csv".to_string();
    let mut compare_kuzu = false;
    let mut kuzu_db_path = "kuzu_benchmark_db".to_string();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--memgraph-host" => {
                i += 1;
                if i < args.len() {
                    memgraph_host = args[i].clone();
                }
            }
            "--memgraph-port" => {
                i += 1;
                if i < args.len() {
                    memgraph_port = args[i].parse().context("Invalid port number")?;
                }
            }
            "--dataset-size" => {
                i += 1;
                if i < args.len() {
                    dataset_size = DatasetSize::from_str(&args[i])
                        .context("Invalid dataset size. Use: small, medium, or large")?;
                }
            }
            "--concurrency" => {
                i += 1;
                if i < args.len() {
                    concurrency = args[i].parse().context("Invalid concurrency value")?;
                }
            }
            "--runs-per-query" => {
                i += 1;
                if i < args.len() {
                    runs_per_query = args[i].parse().context("Invalid runs per query value")?;
                }
            }
            "--output-file" => {
                i += 1;
                if i < args.len() {
                    output_file = args[i].clone();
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
        memgraph_host,
        memgraph_port,
        dataset_size,
        concurrency,
        runs_per_query,
        output_file,
        compare_kuzu,
        kuzu_db_path,
    })
}

fn print_help() {
    println!("Memgraph Performance Benchmark");
    println!();
    println!("Usage: memgraph-benchmark [OPTIONS]");
    println!();
    println!("Options:");
    println!("  --memgraph-host <HOST>       Memgraph host (default: localhost)");
    println!("  --memgraph-port <PORT>       Memgraph port (default: 7687)");
    println!("  --dataset-size <SIZE>        Dataset size: small, medium, large (default: medium)");
    println!("  --concurrency <NUM>          Number of concurrent threads (default: 4)");
    println!("  --runs-per-query <NUM>       Number of runs per query (default: 10)");
    println!("  --output-file <FILE>         Output CSV file (default: benchmark_results.csv)");
    println!("  --compare-kuzu               Also run benchmarks on Kuzu for comparison");
    println!("  --kuzu-db-path <PATH>        Kuzu database path (default: kuzu_benchmark_db)");
    println!("  --help, -h                   Show this help message");
}

fn run_benchmark(config: &BenchmarkConfig) -> Result<()> {
    let dataset_config = config.dataset_size.to_dataset_config();
    let parquet_dir = "gitlab_benchmark_data";
    let csv_dir = "gitlab_benchmark_csv";

    // Phase 1: Generate data
    info!("Phase 1: Generating dataset");
    let gen_start = Instant::now();
    GitLabDataGenerator::export_dataset_streaming(&dataset_config, parquet_dir)?;
    info!("Dataset generation completed in {:?}", gen_start.elapsed());

    // Phase 2: Prepare Memgraph
    info!("Phase 2: Setting up Memgraph");
    let connection = MemgraphConnection::new(&config.memgraph_host, config.memgraph_port)
        .context("Failed to connect to Memgraph")?;

    let mut schema_manager = MemgraphSchemaManager::new(connection);

    // Initialize schema
    schema_manager.initialize_schema()?;

    // Convert Parquet to CSV
    info!("Converting Parquet to CSV for Memgraph import");
    schema_manager.export_parquet_to_csv(parquet_dir, csv_dir)?;

    // Import data
    info!("Importing data into Memgraph");
    let import_start = Instant::now();
    schema_manager.import_data_from_csv(csv_dir)?;
    info!("Data import completed in {:?}", import_start.elapsed());

    // Validate data
    validate_data(&mut schema_manager, &dataset_config)?;

    // Phase 3: Run Memgraph benchmarks
    info!("Phase 3: Running Memgraph benchmarks");
    let memgraph_results = run_memgraph_benchmarks(
        &config.memgraph_host,
        config.memgraph_port,
        config.concurrency,
        config.runs_per_query,
    )?;

    // Phase 4: Optionally run Kuzu benchmarks
    let kuzu_results = if config.compare_kuzu {
        info!("Phase 4: Running Kuzu benchmarks for comparison");
        Some(run_kuzu_benchmarks(
            &config.kuzu_db_path,
            parquet_dir,
            &dataset_config,
            config.concurrency,
            config.runs_per_query,
        )?)
    } else {
        None
    };

    // Phase 5: Write results
    info!("Phase 5: Writing results to {}", config.output_file);
    write_results(&config.output_file, memgraph_results, kuzu_results)?;

    info!("Benchmark completed successfully!");
    Ok(())
}

fn validate_data(
    schema_manager: &mut MemgraphSchemaManager,
    _config: &DatasetConfig,
) -> Result<()> {
    info!("Validating imported data");

    // Check node counts
    for &table in GITLAB_NODE_TABLES.iter() {
        let count = schema_manager.get_node_count(table.name)?;
        info!("Node count for {}: {}", table.name, count);
    }

    // Check relationship counts
    for &rel_table in GITLAB_RELATIONSHIP_TABLES.iter() {
        let count = schema_manager.get_relationship_count(rel_table.name)?;
        info!("Relationship count for {}: {}", rel_table.name, count);
    }

    Ok(())
}

fn run_memgraph_benchmarks(
    host: &str,
    port: u16,
    concurrency: usize,
    runs_per_query: usize,
) -> Result<BenchmarkResultsAggregator> {
    let results =
        MemgraphBenchmark::run_concurrent_benchmarks(host, port, concurrency, runs_per_query)?;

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
    concurrency: usize,
    runs_per_query: usize,
) -> Result<BenchmarkResultsAggregator> {
    // Use existing Kuzu benchmark infrastructure
    let kuzu_results = run_concurrent_query_benchmark(db_path, concurrency, runs_per_query)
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
    output_file: &str,
    memgraph_results: BenchmarkResultsAggregator,
    kuzu_results: Option<BenchmarkResultsAggregator>,
) -> Result<()> {
    use std::fs::File;
    use std::io::Write;

    let mut file = File::create(output_file)?;

    // Write header
    writeln!(file, "{}", BenchmarkStatistics::csv_header())?;

    // Write Memgraph results
    for stat in memgraph_results.stats() {
        writeln!(file, "{}", stat.to_csv_row("memgraph"))?;
    }

    // Write Kuzu results if available
    if let Some(kuzu_results) = kuzu_results {
        for stat in kuzu_results.stats() {
            writeln!(file, "{}", stat.to_csv_row("kuzu"))?;
        }
    }

    info!("Results written to {}", output_file);
    Ok(())
}
