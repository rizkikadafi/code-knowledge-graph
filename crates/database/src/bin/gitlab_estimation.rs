use database::gitlab_estimation::{
    data_generator::{DatasetConfig, GitLabDataGenerator},
    performance_tests::{
        run_comprehensive_estimation, run_gitlab_estimation, run_quick_estimation,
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
            "Usage: {} <quick|comprehensive|generate|suite> [db_path]",
            args[0]
        );
        println!("  quick        - Run quick estimation test with small dataset");
        println!("  comprehensive - Run comprehensive test with large dataset");
        println!("  generate     - Just generate and export data to Parquet");
        println!("  suite        - Run a benchmark suite across sizes");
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
            info!("Generating GitLab test data");
            let config = DatasetConfig::default();
            let mut generator = GitLabDataGenerator::new();

            info!("Generating dataset with configuration: {:?}", config);
            generator.generate_dataset(&config);

            let output_dir = "gitlab_test_data";
            info!("Exporting to Parquet files in: {}", output_dir);
            generator
                .export_to_parquet(output_dir)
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
                // DatasetConfig {
                //     num_users: 100_000,
                //     num_groups: 10_000,
                //     num_projects: 20_000,
                //     num_issues_per_project: 500,
                //     num_mrs_per_project: 100,
                //     num_epics_per_group: 50,
                //     num_milestones_per_project: 5,
                //     long_description_ratio: 0.1,
                //     long_description_size_bytes: 2 * 1024 * 1024,
                // },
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
        _ => {
            println!("Unknown command: {}", command);
            println!("Use 'quick', 'comprehensive', 'generate', or 'suite'");
            return Ok(());
        }
    }

    Ok(())
}
