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
    tracing_subscriber::fmt()
    .with_max_level(tracing::Level::INFO)
    .init();
    let args: Vec<String> = env::args().collect();

    // Check for mode flag
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("all");

    match mode {
        "generate" => generate_data()?,
        "load" => load_data()?,
        "query" => run_queries()?,
        _ => {
            eprintln!("Usage: falkor_test [generate|load|query] [--merge]");
            eprintln!("  generate        - Generate Parquet files");
            eprintln!("  load [--merge]  - Load Parquet data into FalkorDB (converts to CSV temporarily)");
            eprintln!("  query           - Run performance test queries against loaded data");
            eprintln!();
            eprintln!("Options:");
            eprintln!("  --merge         - Use MERGE instead of CREATE (slower but idempotent)");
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

    Ok(())
}

fn load_data() -> Result<(), Box<dyn std::error::Error>> {
    // Verify Parquet files exist
    if !std::path::Path::new(OUTPUT_DIR).exists() {
        return Err(format!("Data directory '{}' does not exist. Run with 'generate' first.", OUTPUT_DIR).into());
    }

    // Connect to FalkorDB and load the data
    info!("Connecting to FalkorDB...");
    let falkor_manager = FalkorSchemaManager::new("falkor://127.0.0.1:6379", GRAPH_NAME)?;
    
    info!("Creating indexes first (required for efficient relationship loading)...");
    falkor_manager.create_indexes()?;
    
    info!("Loading data from Parquet files (will convert to CSV temporarily)...");
    falkor_manager.load_data_from_parquet(OUTPUT_DIR)?;
    
    info!("Data loading completed successfully!");

    falkor_manager.run_test_query()?;

    Ok(())
}

fn run_queries() -> Result<(), Box<dyn std::error::Error>> {
    // Connect to FalkorDB
    info!("Connecting to FalkorDB...");
    let falkor_manager = FalkorSchemaManager::new("falkor://127.0.0.1:6379", GRAPH_NAME)?;
    
    info!("Running performance test queries...");
    falkor_manager.run_test_query()?;
    
    info!("All queries completed successfully!");

    Ok(())
}
