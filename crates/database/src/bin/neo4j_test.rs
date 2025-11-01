use std::env;
use tracing::info;
use database::gitlab_estimation::data_generator::{DatasetConfig, GitLabDataGenerator};
use database::neo4j_test::manager::Neo4jSchemaManager;

const NEO4J_URL: &str = "bolt://127.0.0.1:7687";
const NEO4J_USER: &str = "neo4j";
const NEO4J_PASSWORD: &str = "password";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    
    let args: Vec<String> = env::args().collect();

    // Check for mode flag
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    
    // Check for dataset size (default: large)
    let dataset_size = args.get(2).map(|s| s.as_str()).unwrap_or("large");

    match mode {
        "generate" => generate_data(dataset_size)?,
        "load" => load_data(dataset_size).await?,
        "query" => run_queries(dataset_size).await?,
        "help" | _ => {
            eprintln!("Usage: neo4j_test [generate|load|query] [size]");
            eprintln!("  generate [size] - Generate Parquet files");
            eprintln!("  load [size]     - Load Parquet data into Neo4j");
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

async fn load_data(size: &str) -> Result<(), Box<dyn std::error::Error>> {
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
    
    // Connect to Neo4j and load the data
    info!("Connecting to Neo4j...");
    let neo4j_manager = Neo4jSchemaManager::new(NEO4J_URL, NEO4J_USER, NEO4J_PASSWORD).await?;
    
    info!("Creating indexes first (required for efficient relationship loading)...");
    neo4j_manager.create_indexes().await?;
    
    info!("Loading data from Parquet files (will convert to CSV temporarily)...");
    let loading_summary = neo4j_manager.load_data_from_parquet(output_dir).await?;
    
    info!("Data loading completed successfully!");

    // Create results directory based on dataset config
    let results_dir = format!("neo4j_results_{}", size);
    std::fs::create_dir_all(&results_dir)?;
    info!("Results will be written to: {}/", results_dir);

    // Print and write loading summary
    let total_items = loading_summary.total_nodes_loaded + loading_summary.total_relationships_loaded;
    
    let loading_json = serde_json::to_string_pretty(&loading_summary)?;
    let loading_output_file = format!("{}/loading_stats.json", results_dir);
    std::fs::write(&loading_output_file, &loading_json)?;
    println!("✅ Loading stats written to: {}", loading_output_file);
    
    println!("\n{}", "=".repeat(80));
    println!("DATA LOADING SUMMARY (JSON)");
    println!("{}", "=".repeat(80));
    println!("{}", loading_json);
    println!("{}\n", "=".repeat(80));
    
    println!("📊 Import Statistics:");
    println!("   Total Nodes:          {}", loading_summary.total_nodes_loaded);
    println!("   Total Relationships:  {}", loading_summary.total_relationships_loaded);
    println!("   Total Items:          {}", total_items);
    println!("   Total Time:           {:.2}s", loading_summary.total_duration);
    println!("   Overall Throughput:   {:.2} items/sec", loading_summary.import_throughput_items_per_sec);
    println!("   Nodes Throughput:     {:.2} nodes/sec", loading_summary.avg_nodes_per_sec);
    println!("   Rels Throughput:      {:.2} rels/sec", loading_summary.avg_relationships_per_sec);
    println!();

    Ok(())
}

async fn run_queries(size: &str) -> Result<(), Box<dyn std::error::Error>> {
    // Connect to Neo4j
    info!("Connecting to Neo4j...");
    let neo4j_manager = Neo4jSchemaManager::new(NEO4J_URL, NEO4J_USER, NEO4J_PASSWORD).await?;
    
    info!("Running performance test queries...");
    let query_summary = neo4j_manager.run_test_query().await?;
    
    info!("All queries completed successfully!");

    // Create results directory based on dataset config (same as loading stats)
    let results_dir = format!("neo4j_results_{}", size);
    std::fs::create_dir_all(&results_dir)?;
    info!("Results will be written to: {}/", results_dir);

    // Print and write query summary
    let query_json = serde_json::to_string_pretty(&query_summary)?;
    let query_output_file = format!("{}/query_stats.json", results_dir);
    std::fs::write(&query_output_file, &query_json)?;
    println!("✅ Query stats written to: {}", query_output_file);
    
    println!("\n{}", "=".repeat(80));
    println!("QUERY PERFORMANCE SUMMARY (JSON)");
    println!("{}", "=".repeat(80));
    println!("{}", query_json);
    println!("{}\n", "=".repeat(80));

    Ok(())
}
