use std::env;
use std::path::Path;
use std::fs;
use tracing::{error, info};
use database::gitlab_estimation::data_generator::{DatasetConfig, GitLabDataGenerator};
use database::falkor_test::manager::FalkorSchemaManager;

const OUTPUT_DIR: &str = "gitlab_test_data_large";
const GRAPH_NAME: &str = "gitlab_estimation";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    tracing_subscriber::fmt::init();
    let args: Vec<String> = env::args().collect();

    // Check for mode flag
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("all");

    match mode {
        "generate" => generate_data()?,
        "load" => load_and_test()?,
        "all" => {
            generate_data()?;
            load_and_test()?;
        }
        _ => {
            eprintln!("Usage: falkor_test [generate|load|all]");
            eprintln!("  generate - Only generate CSV files");
            eprintln!("  load     - Only load data into FalkorDB and run tests");
            eprintln!("  all      - Do both (default)");
            std::process::exit(1);
        }
    }

    Ok(())
}

fn generate_data() -> Result<(), Box<dyn std::error::Error>> {
    // Delete old output directory
    if std::path::Path::new(OUTPUT_DIR).exists() {
        std::fs::remove_dir_all(OUTPUT_DIR)?;
    }

    info!("Generating GitLab test data");
    // let config = DatasetConfig::large();
    let config = DatasetConfig {
        num_users: 100_000,
        num_groups: 2_000,
        num_projects: 60_000,
        num_issues_per_project: 200,
        num_mrs_per_project: 1000,
        num_epics_per_group: 100,
        num_milestones_per_project: 4,
        long_description_ratio: 0.05,
        long_description_size_bytes: 1 * 512 * 1024,
    };
    let mut generator = GitLabDataGenerator::new();

    info!("Generating dataset with configuration: {:?}", config);
    generator.generate_dataset(&config);

    info!("Exporting to CSV files in: {}", OUTPUT_DIR);
    generator
        .export_to_csv(OUTPUT_DIR)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

    info!("Data generation completed successfully");
    println!(
        "Generated {} total records",
        config.estimate_total_records()
    );
    println!("Data exported to: {}", OUTPUT_DIR);

    Ok(())
}

fn load_and_test() -> Result<(), Box<dyn std::error::Error>> {
    // Verify CSV files exist
    if !std::path::Path::new(OUTPUT_DIR).exists() {
        return Err(format!("CSV directory '{}' does not exist. Run with 'generate' first.", OUTPUT_DIR).into());
    }

    // Connect to FalkorDB and load the data
    info!("Connecting to FalkorDB...");
    let falkor_manager = FalkorSchemaManager::new("falkor://127.0.0.1:6379", GRAPH_NAME)?;
    
    info!("Creating schema in FalkorDB...");
    falkor_manager.create_schema()?;
    
    info!("Loading data from CSV files...");
    falkor_manager.load_data_from_csv(OUTPUT_DIR)?;
    
    info!("Running test query...");
    falkor_manager.run_test_query()?;
    
    info!("FalkorDB test completed successfully!");

    Ok(())
}
