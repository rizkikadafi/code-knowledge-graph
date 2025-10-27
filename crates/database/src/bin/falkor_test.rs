use std::env;
// use std::path::Path;
// use std::fs;
// use tracing::{error, info};
use tracing::info;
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
        _ => {
            eprintln!("Usage: falkor_test [generate|load]");
            eprintln!("  generate - Generate Parquet files");
            eprintln!("  load     - Load Parquet data into FalkorDB (converts to CSV temporarily) and run tests");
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
    // Start with 'large' to verify the loading system works
    // Then scale up to 'huge' once stable
    let config = DatasetConfig::large();
    // let config = DatasetConfig::huge(); // 600K MRs - FalkorDB may run out of memory
    GitLabDataGenerator::export_dataset_streaming(&config, OUTPUT_DIR)?;

    // info!("Generating dataset with configuration: {:?}", config);
    // generator.generate_dataset(&config);

    // info!("Exporting to CSV files in: {}", OUTPUT_DIR);
    // generator
    //     .export_to_csv(OUTPUT_DIR)
    //     .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

    // info!("Data generation completed successfully");
    // println!(
    //     "Generated {} total records",
    //     config.estimate_total_records()
    // );
    // println!("Data exported to: {}", OUTPUT_DIR);

    Ok(())
}

fn load_and_test() -> Result<(), Box<dyn std::error::Error>> {
    // Verify Parquet files exist
    if !std::path::Path::new(OUTPUT_DIR).exists() {
        return Err(format!("Data directory '{}' does not exist. Run with 'generate' first.", OUTPUT_DIR).into());
    }

    // Connect to FalkorDB and load the data
    info!("Connecting to FalkorDB...");
    let falkor_manager = FalkorSchemaManager::new("falkor://127.0.0.1:6379", GRAPH_NAME)?;
    
    info!("Creating schema in FalkorDB...");
    falkor_manager.create_schema()?;
    
    info!("Loading data from Parquet files (will convert to CSV temporarily)...");
    falkor_manager.load_data_from_parquet(OUTPUT_DIR)?;
    
    info!("Running test query...");
    falkor_manager.run_test_query()?;
    
    info!("FalkorDB test completed successfully!");

    Ok(())
}
