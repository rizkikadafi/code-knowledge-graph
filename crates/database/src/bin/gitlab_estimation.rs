use database::gitlab_estimation::{
    data_generator::{DatasetConfig, GitLabDataGenerator},
    performance_tests::{
        run_comprehensive_estimation, run_concurrent_query_benchmark, run_gitlab_estimation,
        run_quick_estimation,
    },
};
use std::env;
use tracing::{error, info};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    tracing_subscriber::fmt::init();

    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        println!(
            "Usage: {} <quick|comprehensive|generate|suite|query> [db_path] [concurrency] [runs]",
            args[0]
        );
        println!("  quick        - Run quick estimation test with small dataset");
        println!("  comprehensive - Run comprehensive test with large dataset");
        println!("  generate     - Generate and export data to compressed CSV");
        println!("                 Usage: generate [small|medium|large|huge|giant] [output_dir]");
        println!("                 Default: medium size, output to 'gitlab_test_data'");
        println!("  suite        - Run a benchmark suite across sizes");
        println!("  query        - Run query benchmarks concurrently (reuse connections)");
        return Ok(());
    }

    let command = &args[1];
    let db_path = if args.len() > 2 {
        &args[2]
    } else {
        "gitlab_estimation.db"
    };

    match command.as_str() {
        "quick" => {
            info!("Running quick GitLab estimation test");
            match run_quick_estimation(db_path) {
                Ok(results) => {
                    results.print_summary();
                }
                Err(e) => {
                    error!("Quick estimation test failed: {}", e);
                    return Err(e.into());
                }
            }
        }
        "comprehensive" => {
            info!("Running comprehensive GitLab estimation test");
            match run_comprehensive_estimation(db_path) {
                Ok(results) => {
                    results.print_summary();
                }
                Err(e) => {
                    error!("Comprehensive estimation test failed: {}", e);
                    return Err(e.into());
                }
            }
        }
        "generate" => {
            // Parse arguments: generate [size] [output_dir]
            // size can be: small, medium (default), large, huge, giant
            let size_arg = if args.len() > 2 {
                Some(args[2].as_str())
            } else {
                None
            };

            let base_output_dir = if args.len() > 3 {
                &args[3]
            } else if args.len() > 2
                && !matches!(
                    args[2].as_str(),
                    "small" | "medium" | "large" | "huge" | "giant"
                )
            {
                // If arg 2 is not a size, treat it as output dir
                &args[2]
            } else {
                "gitlab_test_data"
            };

            let (config, size_name) = match size_arg {
                Some("small") => {
                    info!("Using small dataset configuration");
                    (DatasetConfig::small(), "small")
                }
                Some("large") => {
                    info!("Using large dataset configuration");
                    (DatasetConfig::large(), "large")
                }
                Some("huge") => {
                    info!("Using huge dataset configuration");
                    (DatasetConfig::huge(), "huge")
                }
                Some("giant") => {
                    info!("Using giant dataset configuration");
                    (DatasetConfig::giant(), "giant")
                }
                Some("medium") | None => {
                    info!("Using medium dataset configuration (default)");
                    (DatasetConfig::default(), "medium")
                }
                Some(invalid) => {
                    eprintln!(
                        "Invalid size '{}'. Use 'small', 'medium', 'large', 'huge', or 'giant'",
                        invalid
                    );
                    eprintln!("Usage: generate [small|medium|large|huge|giant] [output_dir]");
                    return Ok(());
                }
            };

            // Create output directory with size subdirectory
            let output_dir = format!("{}/{}", base_output_dir, size_name);

            info!("Generating GitLab test data using streaming export");
            info!("Configuration: {:?}", config);
            info!("Exporting to compressed CSV files in: {}", output_dir);

            GitLabDataGenerator::export_dataset_streaming(&config, &output_dir)
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

            info!("Data generation completed successfully");
            println!(
                "Generated {} total records",
                config.estimate_total_records()
            );
            println!("Data exported to: {}", output_dir);
        }
        "suite" => {
            info!("Running benchmark suite");
            // Define scales: ~100K, 1M, 5M nodes/edges; adjust ratios
            let scales: Vec<DatasetConfig> = vec![
                // DatasetConfig {
                //     num_users: 10_000,
                //     num_groups: 1_000,
                //     num_projects: 2_000,
                //     num_issues_per_project: 20,
                //     num_mrs_per_project: 10,
                //     num_epics_per_group: 5,
                //     num_milestones_per_project: 3,
                //     long_description_ratio: 0.0,
                //     long_description_size_bytes: 0,
                // },
                DatasetConfig {
                    num_users: 100_000,
                    num_groups: 2_000,
                    num_projects: 60_000,
                    num_issues_per_project: 200,
                    num_mrs_per_project: 1000,
                    num_epics_per_group: 100,
                    num_milestones_per_project: 4,
                    long_description_ratio: 0.05,
                    long_description_size_bytes: 1 * 512 * 1024,
                },
            ];
            for (i, cfg) in scales.into_iter().enumerate() {
                let db = format!("{}_suite_{}.db", db_path, i);
                match run_gitlab_estimation(&db, cfg) {
                    Ok(results) => {
                        println!("\n--- Suite run {} ---", i);
                        results.print_summary();
                    }
                    Err(e) => {
                        error!("Suite run {} failed: {}", i, e);
                        return Err(e.into());
                    }
                }
            }
        }
        "query" => {
            let db_path = if args.len() > 2 {
                &args[2]
            } else {
                "gitlab_estimation.db"
            };
            println!("db_path: {}", db_path);
            let concurrency: usize = if args.len() > 3 {
                args[3].parse().unwrap_or(4)
            } else {
                4
            };
            let runs: usize = if args.len() > 4 {
                args[4].parse().unwrap_or(20)
            } else {
                3
            };

            info!(
                "Running concurrent query benchmark on {} with concurrency={} runs_per_query={}",
                db_path, concurrency, runs
            );
            match run_concurrent_query_benchmark(db_path, concurrency, runs) {
                Ok(summaries) => {
                    println!("\n=== Concurrent Query Benchmark Results ===");
                    for s in summaries {
                        let total_ns: u128 = s.durations.iter().map(|d| d.as_nanos()).sum();
                        let avg_ms: f64 = if s.durations.is_empty() {
                            0.0
                        } else {
                            (total_ns as f64) / (s.durations.len() as f64) / 1_000_000.0
                        };
                        let mut sorted = s.durations.clone();
                        sorted.sort();
                        let min_ms = sorted
                            .first()
                            .map(|d| d.as_secs_f64() * 1000.0)
                            .unwrap_or(0.0);
                        let max_ms = sorted
                            .last()
                            .map(|d| d.as_secs_f64() * 1000.0)
                            .unwrap_or(0.0);
                        let p50_ms = if sorted.is_empty() {
                            0.0
                        } else {
                            sorted[sorted.len() / 2].as_secs_f64() * 1000.0
                        };
                        let p95_index = if sorted.is_empty() {
                            0
                        } else {
                            (sorted.len() as f64 * 0.95)
                                .ceil()
                                .clamp(1.0, sorted.len() as f64)
                                as usize
                                - 1
                        };
                        let p95_ms = if sorted.is_empty() {
                            0.0
                        } else {
                            sorted[p95_index].as_secs_f64() * 1000.0
                        };
                        let rows_min = s.row_counts.iter().copied().min().unwrap_or(0);
                        let rows_max = s.row_counts.iter().copied().max().unwrap_or(0);
                        println!(
                            "- {}\n  Query: {}\n  Runs: {} (ok {}, fail {})\n  Rows: min {}, max {}\n  Latency (ms): min {:.2}, p50 {:.2}, avg {:.2}, p95 {:.2}, max {:.2}",
                            s.name,
                            s.query.replace('\n', " "),
                            s.runs,
                            s.successes,
                            s.failures,
                            rows_min,
                            rows_max,
                            min_ms,
                            p50_ms,
                            avg_ms,
                            p95_ms,
                            max_ms
                        );
                    }
                }
                Err(e) => {
                    error!("Concurrent query benchmark failed: {}", e);
                    return Err(e.into());
                }
            }
        }
        _ => {
            println!("Unknown command: {}", command);
            println!("Use 'quick', 'comprehensive', 'generate', 'suite', or 'query'");
            return Ok(());
        }
    }

    Ok(())
}
