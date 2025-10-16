
use std::env;
use tracing::{error, info};
use database::gitlab_estimation::data_generator::{DatasetConfig, GitLabDataGenerator};

const OUTPUT_DIR: &str = "gitlab_test_data";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    tracing_subscriber::fmt::init();
    let args: Vec<String> = env::args().collect();

    // Delete old output directory
    if std::path::Path::new(OUTPUT_DIR).exists() {
        std::fs::remove_dir_all(OUTPUT_DIR)?;
    }

    info!("Generating GitLab test data");
    let config = DatasetConfig::large();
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
