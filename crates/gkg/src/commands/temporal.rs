use indexer::temporal::{TemporalConfig, TemporalRunner};
use clap::Args;
use database::kuzu::database::KuzuDatabase;
use gitalisk_core::repository::gitalisk_repository::CoreGitaliskRepository;
use std::path::PathBuf;
use std::sync::Arc;

/// Run temporal analysis on a repository
#[derive(Args, Debug)]
pub struct TemporalArgs {
    /// Path to the repository to analyze
    #[arg(default_value = ".")]
    pub repository_path: PathBuf,

    /// Name of the repository (used for identification)
    #[arg(short, long)]
    pub repository_name: Option<String>,

    /// Output directory for temporal data
    #[arg(short, long, default_value = "./temporal_output")]
    pub output_directory: PathBuf,

    /// Maximum number of commits to analyze (0 = unlimited)
    #[arg(short, long, default_value_t = 100)]
    pub max_commits: usize,

    /// Enable verbose logging
    #[arg(short, long)]
    pub verbose: bool,


}

pub async fn run_temporal_analysis(args: TemporalArgs) -> anyhow::Result<()> {
    // Validate repository path
    if !args.repository_path.exists() {
        return Err(anyhow::anyhow!("Repository path does not exist: {}", args.repository_path.display()));
    }

    if !args.repository_path.is_dir() {
        return Err(anyhow::anyhow!("Repository path is not a directory: {}", args.repository_path.display()));
    }

    // Check if it's a git repository
    let git_dir = args.repository_path.join(".git");
    if !git_dir.exists() {
        return Err(anyhow::anyhow!("Not a git repository: {}", args.repository_path.display()));
    }

    // Determine repository name
    let repository_name = args.repository_name.unwrap_or_else(|| {
        args.repository_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown-repo")
            .to_string()
    });

    // Set up logging
    if args.verbose {
        let _ = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .try_init();
    }

    println!("Starting temporal analysis for repository: {}", repository_name);
    println!("Repository path: {}", args.repository_path.display());
    println!("Output directory: {}", args.output_directory.display());
    println!("Max commits: {}", if args.max_commits == 0 { "unlimited".to_string() } else { args.max_commits.to_string() });

    // Create repository connection
    let repository = CoreGitaliskRepository::new(
        args.repository_path.to_string_lossy().to_string(),
        args.repository_path.to_string_lossy().to_string(),
    );

    // Set up temporal configuration
    let config = TemporalConfig {
        repository_name,
        repository_path: args.repository_path.to_string_lossy().to_string(),
        output_directory: args.output_directory.to_string_lossy().to_string(),
        max_commits: if args.max_commits == 0 { None } else { Some(args.max_commits) },
        database_path: Some(
            args.output_directory
                .join("temporal_db.kz")
                .to_string_lossy()
                .to_string(),
        ),
    };

    // Create temporal runner with database and bulk import (always enabled)
    let database = Arc::new(KuzuDatabase::new());
    let mut runner = TemporalRunner::new(config, repository)
        .map_err(|e| anyhow::anyhow!("Failed to create temporal runner: {}", e))?
        .with_database(database)
        .with_bulk_import();

    println!("Database writing enabled - temporal data will be written to Kuzu database");
    println!("Bulk import enabled - using efficient Kuzu bulk operations");

    // Run the analysis
    let result = runner.run_temporal_analysis().await
        .map_err(|e| anyhow::anyhow!("Temporal analysis failed: {}", e))?;

    // Print results
    println!("\n{}", "=".repeat(60));
    println!("TEMPORAL ANALYSIS COMPLETE");
    println!("{}", "=".repeat(60));
    println!("{}", result.summary());

    if let Some(write_result) = &result.write_result {
        println!("\nGenerated Parquet files:");
        for file in &write_result.files_written {
            println!("  • {} ({} records, {:.1} MB)",
                file.file_path.file_name().unwrap_or_default().to_string_lossy(),
                file.record_count,
                file.file_size_bytes as f64 / 1024.0 / 1024.0
            );
        }
    }

    println!("\nYou can now query the temporal data using:");
    println!("   - Parquet files in: {}", args.output_directory.display());
    println!("   - Use temporal query builder for business questions");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn test_temporal_args_validation() {
        // Test with valid arguments
        let args = TemporalArgs {
            repository_path: PathBuf::from("/tmp/test-repo"),
            repository_name: Some("test-repo".to_string()),
            output_directory: PathBuf::from("/tmp/output"),
            max_commits: 50,
            verbose: false,
        };

        assert_eq!(args.repository_path, PathBuf::from("/tmp/test-repo"));
        assert_eq!(args.repository_name, Some("test-repo".to_string()));
        assert_eq!(args.output_directory, PathBuf::from("/tmp/output"));
        assert_eq!(args.max_commits, 50);
        assert!(!args.verbose);
    }
}
