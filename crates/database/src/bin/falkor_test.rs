use std::env;
use tracing::info;
use database::gitlab_estimation::data_generator::{DatasetConfig, GitLabDataGenerator};
use database::falkor_test::manager::FalkorSchemaManager;

const GRAPH_NAME: &str = "gitlab_estimation";
const FALKOR_URL: &str = "falkor://127.0.0.1:6379";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    tracing_subscriber::fmt()
    .with_max_level(tracing::Level::INFO)
    .init();
    let args: Vec<String> = env::args().collect();

    // Check for mode flag
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("all");
    
    // Check for dataset size (default: large)
    let dataset_size = args.get(2).map(|s| s.as_str()).unwrap_or("large");

    match mode {
        "generate" => generate_data(dataset_size)?,
        "load" => load_data(dataset_size)?,
        "query" => run_queries()?,
        _ => {
            eprintln!("Usage: falkor_test [generate|load|query] [size]");
            eprintln!("  generate [size] - Generate Parquet files");
            eprintln!("  load [size]     - Load Parquet data into FalkorDB (converts to CSV temporarily)");
            eprintln!("  query [size]    - Run performance test queries against loaded data");
            eprintln!();
            eprintln!("Dataset sizes:");
            eprintln!("  small  - 50 users, 20 projects, ~500 items");
            eprintln!("  large  - 1K users, 500 projects, ~50K items (default)");
            eprintln!("  huge   - 10K users, 6K projects, ~600K items");
            eprintln!("  giant  - 100K users, 60K projects, ~60M items");
            std::process::exit(1);
        }
    }

    Ok(())
}

fn generate_data(size: &str) -> Result<(), Box<dyn std::error::Error>> {
    let config = match size {
        "small" => DatasetConfig::small(),
        "large" => DatasetConfig::large(),
        "huge" => DatasetConfig::huge(),
        "giant" => DatasetConfig::giant(),
        _ => {
            eprintln!("Invalid size: {}. Must be one of: small, large, huge, giant", size);
            std::process::exit(1);
        }
    };
    
    info!("Generating GitLab test data (size: {})", size);
    let output_dir = &config.dir_name;
    
    // Delete old output directory
    if std::path::Path::new(output_dir).exists() {
        std::fs::remove_dir_all(output_dir)?;
    }

    GitLabDataGenerator::export_dataset_streaming(&config, output_dir)?;

    Ok(())
}

fn load_data(size: &str) -> Result<(), Box<dyn std::error::Error>> {
    let config = match size {
        "small" => DatasetConfig::small(),
        "large" => DatasetConfig::large(),
        "huge" => DatasetConfig::huge(),
        "giant" => DatasetConfig::giant(),
        _ => {
            eprintln!("Invalid size: {}. Must be one of: small, large, huge, giant", size);
            std::process::exit(1);
        }
    };
    
    let output_dir = &config.dir_name;
    
    // Verify Parquet files exist
    if !std::path::Path::new(output_dir).exists() {
        return Err(format!("Data directory '{}' does not exist. Run with 'generate {}' first.", output_dir, size).into());
    }

    info!("Loading data from {} dataset", size);
    
    // Connect to FalkorDB and load the data
    info!("Connecting to FalkorDB...");
    let falkor_manager = FalkorSchemaManager::new(FALKOR_URL, GRAPH_NAME)?;
    
    info!("Creating indexes first (required for efficient relationship loading)...");
    falkor_manager.create_indexes()?;
    
    info!("Loading data from Parquet files (will convert to CSV temporarily)...");
    falkor_manager.load_data_from_parquet(output_dir)?;
    
    info!("Data loading completed successfully!");

    falkor_manager.run_test_query()?;

    Ok(())
}

fn run_queries() -> Result<(), Box<dyn std::error::Error>> {
    // Connect to FalkorDB
    info!("Connecting to FalkorDB...");
    let falkor_manager = FalkorSchemaManager::new(FALKOR_URL, GRAPH_NAME)?;
    
    info!("Running performance test queries...");
    falkor_manager.run_test_query()?;
    
    info!("All queries completed successfully!");

    Ok(())
}
