use anyhow::Result;
use clap::{Parser, Subcommand};
use indexer::runner::run_indexing_core;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "gkg",
    author = "GitLab Inc.",
    version = "0.1.0",
    about = "GitLab Knowledge Graph CLI",
    long_about = "Creates a structured, queryable representation of code repositories."
)]
pub struct GkgCli {
    #[command(subcommand)]
    pub command: Commands,
}

impl GkgCli {
    pub fn parse_args() -> Self {
        Self::parse()
    }
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Index repositories in a workspace
    Index {
        /// Directory to scan for repositories
        #[arg(default_value = ".")]
        workspace_path: PathBuf,

        /// Number of worker threads (0 means auto-detect based on CPU cores)
        #[arg(short, long, default_value_t = 0)]
        threads: usize,

        /// Output directory for Parquet files
        #[arg(short, long, default_value = "./output")]
        output: PathBuf,

        /// Optional path to Kuzu database for loading graph data
        #[arg(short = 'd', long)]
        database: Option<PathBuf>,

        /// Enable verbose logging
        #[arg(short, long)]
        verbose: bool,
    },
    /// Start the gkg server
    Server {
        /// Register with MCP (Model Context Protocol) configuration
        #[arg(long)]
        register_mcp: bool,
    },
}

pub fn run_indexing(
    workspace_path: PathBuf,
    threads: usize,
    output_path: PathBuf,
    database_path: Option<PathBuf>,
) -> Result<()> {
    run_indexing_core(
        workspace_path,
        threads,
        output_path,
        database_path,
        &|msg| println!("{}", msg),
    )
}
