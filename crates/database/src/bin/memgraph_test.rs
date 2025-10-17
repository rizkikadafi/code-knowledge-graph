use std::env;
use tracing::{info};
use database::gitlab_estimation::data_generator::{DatasetConfig, GitLabDataGenerator};
use database::falkor_test::graph_db_manager::{GraphDatabaseManager, MemgraphManager};

const OUTPUT_DIR: &str = "gitlab_test_data_large";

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
            eprintln!("Usage: memgraph_test [generate|load|all]");
            eprintln!("  generate - Only generate CSV files");
            eprintln!("  load     - Only load data into Memgraph and run tests");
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
    let config = DatasetConfig::huge();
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

    // Connect to Memgraph and load the data
    info!("Connecting to Memgraph...");
    let memgraph_manager = MemgraphManager::new("memgraph://127.0.0.1:7687")?;
    
    info!("Creating schema in Memgraph...");
    memgraph_manager.create_schema()?;
    
    info!("Loading data from CSV files...");
    memgraph_manager.load_data_from_csv(OUTPUT_DIR)?;
    
    info!("Running test query...");
    memgraph_manager.run_test_query()?;
    
    info!("Memgraph test completed successfully!");

    Ok(())
}

