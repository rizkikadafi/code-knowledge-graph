//! Nebula Graph Dataset Import Script
//!
//! This script dynamically imports CSV datasets into Nebula Graph by:
//! 1. Creating a space with the dataset name
//! 2. Automatically detecting CSV schemas
//! 3. Creating tags (nodes) and edges (relationships) based on file names
//! 4. Batch importing data for efficiency
//!
//! # Usage
//!
//! ```bash
//! # Basic usage
//! cargo run --bin nebula_import -- \
//!   --dataset-path /path/to/dataset \
//!   --nebula-host localhost \
//!   --nebula-port 9669
//!
//! # Using environment variables (k8s-friendly)
//! export DATASET_PATH=/path/to/dataset
//! export DATASET_NAME=my_dataset
//! export NEBULA_HOST=nebula-graphd
//! export NEBULA_PORT=9669
//! export NEBULA_USER=root
//! export NEBULA_PASSWORD=password
//! cargo run --bin nebula_import
//! ```
//!
//! # Dataset Format
//!
//! - Node files: CSV files with first column as VID (vertex ID)
//! - Edge files: CSV files with first two columns as from_id and to_id
//! - Supports both .csv and .csv.gz formats
//! - Files containing "relationship" or "_to_" in name are treated as edges

use anyhow::{Context, Result};
use clap::Parser;
use csv::Reader;
use fbthrift_transport::{AsyncTransport, AsyncTransportConfiguration};
use flate2::read::GzDecoder;
use nebula_client::v3::{GraphClient, GraphTransportResponseHandler};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tracing::{error, info, warn};

// Type alias for the session type inferred from the transport
type SessionType = nebula_client::v3::GraphSession<
    AsyncTransport<
        async_compat::Compat<tokio::net::TcpStream>,
        tokio::time::Sleep,
        GraphTransportResponseHandler,
    >,
>;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Path to the dataset directory containing CSV files
    #[arg(long)]
    dataset_path: Option<String>,

    /// Name of the dataset (will be used as space name)
    /// If not provided, will be derived from dataset_path
    #[arg(long)]
    dataset_name: Option<String>,

    /// Nebula Graph GraphD host address
    #[arg(long, default_value = "localhost")]
    nebula_host: String,

    /// Nebula Graph GraphD port
    #[arg(long, default_value = "9669")]
    nebula_port: u16,

    /// Nebula Graph username
    #[arg(long, default_value = "root")]
    nebula_user: String,

    /// Nebula Graph password
    #[arg(long, default_value = "nebula")]
    nebula_password: String,

    /// Partition number for the space
    #[arg(long, default_value = "10")]
    partition_num: u32,

    /// Replica factor for the space
    #[arg(long, default_value = "1")]
    replica_factor: u32,

    /// Vid type for vertices (FIXED_STRING or INT64)
    #[arg(long, default_value = "FIXED_STRING")]
    vid_type: String,

    /// Vid length for FIXED_STRING type
    #[arg(long, default_value = "64")]
    vid_length: u32,

    /// Batch size for data insertion
    #[arg(long, default_value = "500000")]
    batch_size: usize,
}

struct NebulaClient {
    session: SessionType,
}

impl NebulaClient {
    async fn new(host: &str, port: u16, user: &str, password: &str) -> Result<Self> {
        let address = format!("{}:{}", host, port);
        info!("Connecting to Nebula Graph at {}", address);

        let transport = AsyncTransport::with_tokio_tcp_connect(
            address,
            AsyncTransportConfiguration::new(GraphTransportResponseHandler),
        )
        .await
        .context("Failed to create transport")?;

        let client = GraphClient::new(transport);

        let session = client
            .authenticate(&user.as_bytes().to_vec(), &password.as_bytes().to_vec())
            .await
            .context("Failed to authenticate")?;

        info!("Successfully connected to Nebula Graph");

        Ok(Self { session })
    }

    async fn execute(&mut self, query: &str) -> Result<()> {
        let query_bytes = query.as_bytes().to_vec();

        let result = self
            .session
            .execute(&query_bytes)
            .await
            .with_context(|| format!("Failed to execute query: {}", query))?;

        info!("Executed query: {}", query);
        info!(
            "Execution result: {:?}",
            str::from_utf8(&result.error_msg.unwrap_or_default())
        );

        Ok(())
    }

    async fn create_space(
        &mut self,
        space_name: &str,
        partition_num: u32,
        replica_factor: u32,
        vid_type: &str,
        vid_length: u32,
    ) -> Result<()> {
        let vid_type_clause = if vid_type == "FIXED_STRING" {
            format!("FIXED_STRING({})", vid_length)
        } else {
            vid_type.to_string()
        };

        let query = format!(
            "CREATE SPACE IF NOT EXISTS {} (partition_num = {}, replica_factor = {}, vid_type = {})",
            space_name, partition_num, replica_factor, vid_type_clause
        );

        info!("Creating space: {}", space_name);
        self.execute(&query).await?;
        info!("Space '{}' created successfully", space_name);

        // Wait for space to be ready
        let use_query = format!("USE {}", space_name);
        let mut retries = 0;
        loop {
            match self.execute(&use_query).await {
                Ok(_) => break,
                Err(_e) if retries < 10 => {
                    retries += 1;
                    info!("Waiting for space to be ready (attempt {}/10)...", retries);
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
                Err(e) => return Err(e.context("Space did not become ready in time")),
            }
        }

        self.session
            .execute_with_parameter(&query.as_bytes().to_vec(), &BTreeMap::new())
            .await?;

        info!("Space '{}' is ready", space_name);
        Ok(())
    }

    async fn use_space(&mut self, space_name: &str) -> Result<()> {
        let query = format!("USE {}", space_name);
        self.execute(&query).await?;
        Ok(())
    }

    async fn create_tag(&mut self, tag_name: &str, properties: &[(String, String)]) -> Result<()> {
        let props: Vec<String> = properties
            .iter()
            .map(|(name, type_)| format!("{} {}", name, type_))
            .collect();

        let query = format!(
            "CREATE TAG IF NOT EXISTS {} ({})",
            tag_name,
            props.join(", ")
        );

        info!("Creating tag: {}", tag_name);
        self.execute(&query).await?;
        Ok(())
    }

    async fn create_edge(
        &mut self,
        edge_name: &str,
        properties: &[(String, String)],
    ) -> Result<()> {
        let props: Vec<String> = properties
            .iter()
            .map(|(name, type_)| format!("{} {}", name, type_))
            .collect();

        let prop_clause = if props.is_empty() {
            String::new()
        } else {
            format!("({})", props.join(", "))
        };

        let query = format!("CREATE EDGE IF NOT EXISTS {}{}", edge_name, prop_clause);

        info!("Creating edge: {}", edge_name);
        self.execute(&query).await?;
        Ok(())
    }
}

fn infer_nebula_type(csv_type: &str) -> String {
    // Infer Nebula Graph type from CSV column name or value
    match csv_type.to_lowercase().as_str() {
        s if s.contains("id") && !s.contains("_id") => "INT64".to_string(),
        s if s.contains("_id") => "INT64".to_string(),
        s if s.contains("count") => "INT64".to_string(),
        s if s.contains("num") => "INT64".to_string(),
        s if s.contains("is_") || s.contains("has_") => "BOOL".to_string(),
        s if s == "true" || s == "false" => "BOOL".to_string(),
        _ => "STRING".to_string(),
    }
}

fn detect_csv_schema(file_path: &Path) -> Result<Vec<(String, String)>> {
    let file = File::open(file_path)?;
    let reader: Box<dyn Read> = if file_path.extension().and_then(|s| s.to_str()) == Some("gz") {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    };

    let mut csv_reader = Reader::from_reader(BufReader::new(reader));
    let headers = csv_reader.headers()?.clone();

    let mut schema = Vec::new();
    for (idx, header) in headers.iter().enumerate() {
        // Sample first row to infer type
        let mut record_iter = csv_reader.records();
        let nebula_type = if let Some(Ok(record)) = record_iter.next() {
            if let Some(value) = record.get(idx) {
                if value.parse::<i64>().is_ok() {
                    "INT64".to_string()
                } else if value.parse::<bool>().is_ok() {
                    "BOOL".to_string()
                } else {
                    infer_nebula_type(header)
                }
            } else {
                infer_nebula_type(header)
            }
        } else {
            infer_nebula_type(header)
        };

        schema.push((header.to_string(), nebula_type));
    }

    Ok(schema)
}

async fn import_csv_nodes(
    client: &mut NebulaClient,
    file_path: &Path,
    tag_name: &str,
    batch_size: usize,
) -> Result<()> {
    info!("Importing nodes from: {}", file_path.display());

    let file = File::open(file_path)?;
    let reader: Box<dyn Read> = if file_path.extension().and_then(|s| s.to_str()) == Some("gz") {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    };

    let mut csv_reader = Reader::from_reader(BufReader::new(reader));
    let headers = csv_reader.headers()?.clone();

    let mut batch = Vec::new();
    let mut count = 0;

    for result in csv_reader.records() {
        let record = result?;

        // First column is VID (vertex ID)
        let vid = record.get(0).context("Missing VID column")?.to_string();

        // Build property names and values
        let mut prop_names = Vec::new();
        let mut prop_values = Vec::new();
        for (i, header) in headers.iter().enumerate().skip(1) {
            // Skip VID column
            let value = record.get(i).unwrap_or("");
            prop_names.push(header.to_string());

            // Format value based on inferred type
            let formatted_value = if value.is_empty() {
                "NULL".to_string()
            } else if value.parse::<i64>().is_ok() {
                value.to_string() // Numeric value without quotes
            } else if value.parse::<bool>().is_ok() {
                value.to_string() // Boolean value without quotes
            } else {
                // String value - escape quotes and wrap
                let escaped_value = value.replace('"', "\\\"").replace('\\', "\\\\");
                format!("\"{}\"", escaped_value)
            };
            prop_values.push(formatted_value);
        }

        let insert_query = if prop_names.is_empty() {
            format!("INSERT VERTEX {} VALUES \"{}\":();", tag_name, vid)
        } else {
            let names_clause = format!("({})", prop_names.join(", "));
            let values_clause = format!("({})", prop_values.join(", "));
            format!(
                "INSERT VERTEX {} {} VALUES \"{}\":{};",
                tag_name, names_clause, vid, values_clause
            )
        };

        batch.push(insert_query);

        if batch.len() >= batch_size {
            let query = batch.join("\n");
            match client.execute(&query).await {
                Ok(_) => {
                    count += batch.len();
                    info!("Imported {} nodes (total: {})", batch.len(), count);
                }
                Err(e) => {
                    error!("Failed to import batch: {}", e);
                    return Err(e);
                }
            }
            batch.clear();
        }
    }

    if !batch.is_empty() {
        let query = batch.join("\n");
        match client.execute(&query).await {
            Ok(_) => {
                count += batch.len();
                info!("Imported {} nodes (total: {})", batch.len(), count);
            }
            Err(e) => {
                error!("Failed to import final batch: {}", e);
                return Err(e);
            }
        }
    }

    info!("Finished importing nodes from {}", file_path.display());
    Ok(())
}

async fn import_csv_edges(
    client: &mut NebulaClient,
    file_path: &Path,
    edge_name: &str,
    batch_size: usize,
) -> Result<()> {
    info!("Importing edges from: {}", file_path.display());

    let file = File::open(file_path)?;
    let reader: Box<dyn Read> = if file_path.extension().and_then(|s| s.to_str()) == Some("gz") {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    };

    let mut csv_reader = Reader::from_reader(BufReader::new(reader));
    let headers = csv_reader.headers()?.clone();

    // Expect format: from_id, to_id, [properties...]
    let mut batch = Vec::new();
    let mut count = 0;

    for result in csv_reader.records() {
        let record = result?;

        let from_id = record.get(0).context("Missing from_id column")?;
        let to_id = record.get(1).context("Missing to_id column")?;

        // Build property names and values
        let mut prop_names = Vec::new();
        let mut prop_values = Vec::new();
        for (i, header) in headers.iter().enumerate().skip(2) {
            // Skip from_id and to_id columns
            let value = record.get(i).unwrap_or("");
            prop_names.push(header.to_string());

            // Format value based on inferred type
            let formatted_value = if value.is_empty() {
                "NULL".to_string()
            } else if value.parse::<i64>().is_ok() {
                value.to_string() // Numeric value without quotes
            } else if value.parse::<bool>().is_ok() {
                value.to_string() // Boolean value without quotes
            } else {
                // String value - escape quotes and wrap
                let escaped_value = value.replace('"', "\\\"").replace('\\', "\\\\");
                format!("\"{}\"", escaped_value)
            };
            prop_values.push(formatted_value);
        }

        let insert_query = if prop_names.is_empty() {
            format!(
                "INSERT EDGE {} VALUES \"{}\" -> \"{}\":();",
                edge_name, from_id, to_id
            )
        } else {
            let names_clause = format!("({})", prop_names.join(", "));
            let values_clause = format!("({})", prop_values.join(", "));
            format!(
                "INSERT EDGE {} {} VALUES \"{}\" -> \"{}\":{};",
                edge_name, names_clause, from_id, to_id, values_clause
            )
        };

        batch.push(insert_query);

        if batch.len() >= batch_size {
            let query = batch.join("\n");
            match client.execute(&query).await {
                Ok(_) => {
                    count += batch.len();
                    info!("Imported {} edges (total: {})", batch.len(), count);
                }
                Err(e) => {
                    error!("Failed to import batch: {}", e);
                    return Err(e);
                }
            }
            batch.clear();
        }
    }

    if !batch.is_empty() {
        let query = batch.join("\n");
        match client.execute(&query).await {
            Ok(_) => {
                count += batch.len();
                info!("Imported {} edges (total: {})", batch.len(), count);
            }
            Err(e) => {
                error!("Failed to import final batch: {}", e);
                return Err(e);
            }
        }
    }

    info!("Finished importing edges from {}", file_path.display());
    Ok(())
}

fn find_dataset_files(dataset_path: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let mut node_files = Vec::new();
    let mut edge_files = Vec::new();

    if !dataset_path.exists() {
        return Err(anyhow::anyhow!(
            "Dataset path does not exist: {}",
            dataset_path.display()
        ));
    }

    if dataset_path.is_file() {
        return Err(anyhow::anyhow!(
            "Dataset path must be a directory, not a file"
        ));
    }

    for entry in std::fs::read_dir(dataset_path)? {
        let entry = entry?;
        let path = entry.path();
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

        if file_name.ends_with(".csv") || file_name.ends_with(".csv.gz") {
            if file_name.contains("relationship") || file_name.contains("_to_") {
                edge_files.push(path);
            } else {
                node_files.push(path);
            }
        }
    }

    Ok((node_files, edge_files))
}

fn derive_space_name(dataset_path: &str, provided_name: Option<String>) -> String {
    if let Some(name) = provided_name {
        return name;
    }

    let path = Path::new(dataset_path);
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "default_dataset".to_string())
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    let args = Args::parse();

    // Handle environment variables and defaults
    // Command-line args take precedence over environment variables
    let dataset_path_str = args
        .dataset_path
        .or_else(|| std::env::var("DATASET_PATH").ok())
        .context("DATASET_PATH must be provided either as argument or environment variable")?;

    // Use command-line args directly (they already have defaults)
    // Only override with env vars if explicitly set and command-line uses default
    let nebula_host = args.nebula_host;
    let nebula_port = args.nebula_port;
    let nebula_user = args.nebula_user;
    let nebula_password = args.nebula_password;

    let dataset_path = Path::new(&dataset_path_str);
    let space_name = derive_space_name(&dataset_path_str, args.dataset_name);

    info!("Starting Nebula Graph import");
    info!("Dataset path: {}", dataset_path.display());
    info!("Space name: {}", space_name);
    info!("Nebula host: {}", nebula_host);
    info!("Nebula port: {}", nebula_port);
    info!(
        "Connecting to Nebula Graph at {}:{}",
        nebula_host, nebula_port
    );

    // Initialize Nebula client
    let mut client =
        NebulaClient::new(&nebula_host, nebula_port, &nebula_user, &nebula_password).await?;

    // Create space
    client
        .create_space(
            &space_name,
            args.partition_num,
            args.replica_factor,
            &args.vid_type,
            args.vid_length,
        )
        .await?;

    // Wait 10 seconds before using the space, to allow meta changes to propagate
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Use the space
    client.use_space(&space_name).await?;

    // Find dataset files
    let (node_files, edge_files) = find_dataset_files(dataset_path)?;
    info!(
        "Found {} node files and {} edge files",
        node_files.len(),
        edge_files.len()
    );

    // Import node files
    for node_file in &node_files {
        let file_name = node_file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");

        // Remove .csv or .csv.gz extension
        let tag_name = file_name.replace(".csv", "").replace(".gz", "");

        // Create tag schema
        match detect_csv_schema(node_file) {
            Ok(schema) => {
                let properties: Vec<(String, String)> = schema
                    .iter()
                    .skip(1) // Skip VID column
                    .map(|(name, type_)| (name.clone(), type_.clone()))
                    .collect();

                client.create_tag(&tag_name, &properties).await?;
                import_csv_nodes(&mut client, node_file, &tag_name, args.batch_size).await?;
            }
            Err(e) => {
                warn!("Failed to detect schema for {}: {}", node_file.display(), e);
                warn!("Skipping file");
            }
        }
    }

    // Import edge files
    // for edge_file in &edge_files {
    //     let file_name = edge_file
    //         .file_stem()
    //         .and_then(|s| s.to_str())
    //         .unwrap_or("unknown");

    //     // Remove .csv or .csv.gz extension and extract edge name
    //     let edge_name = file_name
    //         .replace(".csv", "")
    //         .replace(".gz", "")
    //         .replace("_relationships", "")
    //         .replace("_to_", "_");

    //     // Create edge schema
    //     match detect_csv_schema(edge_file) {
    //         Ok(schema) => {
    //             let properties: Vec<(String, String)> = schema
    //                 .iter()
    //                 .skip(2) // Skip from_id and to_id columns
    //                 .map(|(name, type_)| (name.clone(), type_.clone()))
    //                 .collect();

    //             client.create_edge(&edge_name, &properties).await?;
    //             import_csv_edges(&mut client, edge_file, &edge_name, args.batch_size).await?;
    //         }
    //         Err(e) => {
    //             warn!("Failed to detect schema for {}: {}", edge_file.display(), e);
    //             warn!("Skipping file");
    //         }
    //     }
    // }

    info!("Import completed successfully!");
    Ok(())
}
