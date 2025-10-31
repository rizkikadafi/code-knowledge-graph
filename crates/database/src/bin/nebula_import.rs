//! Nebula Graph Dataset Import Script
//!
//! This script dynamically imports CSV datasets into Nebula Graph by:
//! 1. Creating a space with the dataset name and waiting until it is accessible
//! 2. Detecting all CSV schemas for nodes and edges
//! 3. Creating all tag (node) and edge schemas in parallel, waiting until all are accessible
//! 4. Creating indexes for tags and edges (tag index, id property index if exists, edge index)
//! 5. Batch importing data for efficiency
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
use futures::future::join_all;
use nebula_client::v3::common::NullType;
use nebula_client::v3::{GraphClient, GraphTransportResponseHandler, Value};
use std::collections::{BTreeMap, HashMap};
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

    /// Execute a query and check if it succeeded (empty error message)
    async fn execute_and_check(&mut self, query: &str) -> Result<bool> {
        let query_bytes = query.as_bytes().to_vec();

        let result = self
            .session
            .execute(&query_bytes)
            .await
            .with_context(|| format!("Failed to execute query: {}", query))?;

        // Query succeeds if error_msg is None or empty
        let success = result
            .error_msg
            .as_ref()
            .map(|msg| msg.is_empty())
            .unwrap_or(true);

        if !success {
            let error_msg = result
                .error_msg
                .as_ref()
                .and_then(|msg| str::from_utf8(msg).ok())
                .unwrap_or("Unknown error");
            info!("Query failed: {}", error_msg);
        }

        Ok(success)
    }

    /// Wait until a query succeeds, retrying with exponential backoff
    /// Returns Ok(()) when the query succeeds, or Err if max retries exceeded
    async fn wait_until(&mut self, query: &str, max_retries: u32) -> Result<()> {
        let mut retries = 0;
        let mut delay = Duration::from_millis(100); // Start with 100ms

        while retries < max_retries {
            match self.execute_and_check(query).await {
                Ok(true) => {
                    info!("Query succeeded after {} retries", retries);
                    return Ok(());
                }
                Ok(false) => {
                    retries += 1;
                    if retries < max_retries {
                        info!(
                            "Query failed, retrying in {:?} (attempt {}/{})",
                            delay, retries, max_retries
                        );
                        tokio::time::sleep(delay).await;
                        // Exponential backoff: cap at 2 seconds
                        delay = (delay * 2).min(Duration::from_secs(2));
                    }
                }
                Err(e) => {
                    // If execution itself fails (network error, etc.), retry
                    retries += 1;
                    if retries < max_retries {
                        info!(
                            "Query execution error, retrying in {:?} (attempt {}/{})",
                            delay, retries, max_retries
                        );
                        tokio::time::sleep(delay).await;
                        delay = (delay * 2).min(Duration::from_secs(2));
                    } else {
                        return Err(e.context("Query execution failed after max retries"));
                    }
                }
            }
        }

        Err(anyhow::anyhow!(
            "Query did not succeed after {} retries: {}",
            max_retries,
            query
        ))
    }

    async fn execute_with_parameter(
        &mut self,
        query: &str,
        parameters: BTreeMap<Vec<u8>, Value>,
    ) -> Result<()> {
        let query_bytes = query.as_bytes().to_vec();

        let result = self
            .session
            .execute_with_parameter(&query_bytes, &parameters)
            .await
            .with_context(|| format!("Failed to execute query with parameters: {}", query))?;

        info!("Executed parameterized query: {}", query);
        if let Some(error_msg) = &result.error_msg
            && !error_msg.is_empty()
        {
            info!("Execution result: {:?}", str::from_utf8(error_msg));
        }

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

        // Wait until the space is ready
        let use_query = format!("USE {}", space_name);
        self.wait_until(&use_query, 30)
            .await
            .with_context(|| format!("Space '{}' did not become ready", space_name))?;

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
            .map(|(name, type_)| format!("`{}` {}", name, type_))
            .collect();

        let query = format!(
            "CREATE TAG IF NOT EXISTS {} ({})",
            tag_name,
            props.join(", ")
        );

        info!("Creating tag: {}", tag_name);
        self.execute(&query).await?;

        // Wait until the tag is available
        let check_query = format!("DESCRIBE TAG {}", tag_name);
        self.wait_until(&check_query, 30)
            .await
            .with_context(|| format!("Tag '{}' did not become available", tag_name))?;

        info!("Tag '{}' is now available", tag_name);
        Ok(())
    }

    async fn create_edge(
        &mut self,
        edge_name: &str,
        properties: &[(String, String)],
    ) -> Result<()> {
        let props: Vec<String> = properties
            .iter()
            .map(|(name, type_)| format!("`{}` {}", name, type_))
            .collect();

        let prop_clause = if props.is_empty() {
            "()".to_string()
        } else {
            format!("({})", props.join(", "))
        };

        let query = format!("CREATE EDGE IF NOT EXISTS {}{}", edge_name, prop_clause);

        info!("Creating edge: {}", edge_name);
        self.execute(&query).await?;

        // Wait until the edge is available
        let check_query = format!("DESCRIBE EDGE {}", edge_name);
        self.wait_until(&check_query, 30)
            .await
            .with_context(|| format!("Edge '{}' did not become available", edge_name))?;

        // Wait until the edge is ready for INSERT operations
        // Use a test INSERT query with dummy VIDs to verify the edge is fully available
        let test_from_id = "__test_edge_from__";
        let test_to_id = "__test_edge_to__";
        let test_query = if properties.is_empty() {
            format!(
                "INSERT EDGE {} () VALUES \"{}\" -> \"{}\":();",
                edge_name, test_from_id, test_to_id
            )
        } else {
            // For edges with properties, we need to provide property names and NULL values
            let prop_names: Vec<String> = properties
                .iter()
                .map(|(name, _)| format!("`{}`", name))
                .collect();
            let null_values: Vec<String> = properties.iter().map(|_| "NULL".to_string()).collect();
            format!(
                "INSERT EDGE {} ({}) VALUES \"{}\" -> \"{}\":({});",
                edge_name,
                prop_names.join(", "),
                test_from_id,
                test_to_id,
                null_values.join(", ")
            )
        };

        // Delete the test edge first if it exists (ignore errors)
        let _ = self
            .execute(&format!(
                "DELETE EDGE {} \"{}\" -> \"{}\"",
                edge_name, test_from_id, test_to_id
            ))
            .await;

        // Wait until INSERT succeeds
        self.wait_until(&test_query, 30)
            .await
            .with_context(|| format!("Edge '{}' not ready for INSERT operations", edge_name))?;

        // Clean up test edge
        let _ = self
            .execute(&format!(
                "DELETE EDGE {} \"{}\" -> \"{}\"",
                edge_name, test_from_id, test_to_id
            ))
            .await;

        info!("Edge '{}' is now available", edge_name);
        Ok(())
    }

    async fn create_tag_index(&mut self, tag_name: &str) -> Result<()> {
        let index_name = format!("i_{}", tag_name);
        let query = format!(
            "CREATE TAG INDEX IF NOT EXISTS {} ON {}()",
            index_name, tag_name
        );

        info!("Creating tag index: {} for tag: {}", index_name, tag_name);
        self.execute(&query).await?;

        info!("Tag index '{}' is now available", index_name);
        Ok(())
    }

    async fn create_tag_property_index(
        &mut self,
        tag_name: &str,
        property_name: &str,
    ) -> Result<()> {
        let index_name = format!("i_{}_{}", tag_name, property_name);
        let query = format!(
            "CREATE TAG INDEX IF NOT EXISTS {} ON {}(`{}`)",
            index_name, tag_name, property_name
        );

        info!(
            "Creating property index: {} for tag: {} property: {}",
            index_name, tag_name, property_name
        );
        self.execute(&query).await?;

        info!("Property index '{}' is now available", index_name);
        Ok(())
    }

    async fn create_edge_index(&mut self, edge_name: &str) -> Result<()> {
        let index_name = format!("i_{}", edge_name);
        let query = format!(
            "CREATE EDGE INDEX IF NOT EXISTS {} ON {}()",
            index_name, edge_name
        );

        info!(
            "Creating edge index: {} for edge: {}",
            index_name, edge_name
        );
        self.execute(&query).await?;

        info!("Edge index '{}' is now available", index_name);
        Ok(())
    }
}

/// Helper function to create a tag schema in parallel.
/// Creates its own client connection to allow parallel execution.
async fn create_tag_parallel(
    host: String,
    port: u16,
    user: String,
    password: String,
    space_name: String,
    tag_name: String,
    properties: Vec<(String, String)>,
) -> Result<()> {
    let mut client = NebulaClient::new(&host, port, &user, &password).await?;
    client.use_space(&space_name).await?;
    client.create_tag(&tag_name, &properties).await?;

    // Wait until the tag is ready for INSERT operations
    let test_vid = "__test_tag_ready__";
    let test_query = if properties.is_empty() {
        format!("INSERT VERTEX {}() VALUES \"{}\":();", tag_name, test_vid)
    } else {
        let prop_names: Vec<String> = properties
            .iter()
            .map(|(name, _)| format!("`{}`", name))
            .collect();
        let null_values: Vec<String> = properties.iter().map(|_| "NULL".to_string()).collect();
        format!(
            "INSERT VERTEX {} ({}) VALUES \"{}\":({});",
            tag_name,
            prop_names.join(", "),
            test_vid,
            null_values.join(", ")
        )
    };

    // Delete the test vertex first if it exists (ignore errors)
    let _ = client
        .execute(&format!("DELETE VERTEX \"{}\"", test_vid))
        .await;

    // Wait until INSERT succeeds
    client
        .wait_until(&test_query, 30)
        .await
        .with_context(|| format!("Tag '{}' not ready for INSERT operations", tag_name))?;

    // Clean up test vertex
    let _ = client
        .execute(&format!("DELETE VERTEX \"{}\"", test_vid))
        .await;

    Ok(())
}

/// Helper function to create an edge schema in parallel.
/// Creates its own client connection to allow parallel execution.
async fn create_edge_parallel(
    host: String,
    port: u16,
    user: String,
    password: String,
    space_name: String,
    edge_name: String,
    properties: Vec<(String, String)>,
) -> Result<()> {
    let mut client = NebulaClient::new(&host, port, &user, &password).await?;
    client.use_space(&space_name).await?;
    client.create_edge(&edge_name, &properties).await?;
    Ok(())
}

/// Helper function to create tag indexes in parallel.
/// Creates its own client connection to allow parallel execution.
async fn create_tag_indexes_parallel(
    host: String,
    port: u16,
    user: String,
    password: String,
    space_name: String,
    tag_name: String,
    has_id_property: bool,
) -> Result<()> {
    let mut client = NebulaClient::new(&host, port, &user, &password).await?;
    client.use_space(&space_name).await?;

    // Create tag index
    client.create_tag_index(&tag_name).await?;

    // Create id property index if id property exists
    if has_id_property {
        client.create_tag_property_index(&tag_name, "id").await?;
    }

    Ok(())
}

/// Helper function to create edge indexes in parallel.
/// Creates its own client connection to allow parallel execution.
async fn create_edge_index_parallel(
    host: String,
    port: u16,
    user: String,
    password: String,
    space_name: String,
    edge_name: String,
) -> Result<()> {
    let mut client = NebulaClient::new(&host, port, &user, &password).await?;
    client.use_space(&space_name).await?;
    client.create_edge_index(&edge_name).await?;
    Ok(())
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

fn csv_value_to_nebula_value(value: &str, inferred_type: &str) -> Value {
    if value.is_empty() {
        Value::nVal(NullType::__NULL__)
    } else if inferred_type == "INT64" {
        if let Ok(i) = value.parse::<i64>() {
            Value::iVal(i)
        } else {
            // Fallback to string if parsing fails
            Value::sVal(value.as_bytes().to_vec())
        }
    } else if inferred_type == "BOOL" {
        if let Ok(b) = value.parse::<bool>() {
            Value::bVal(b)
        } else {
            // Fallback to string if parsing fails
            Value::sVal(value.as_bytes().to_vec())
        }
    } else {
        // Default to string
        Value::sVal(value.as_bytes().to_vec())
    }
}

/// Convert a CSV value to its literal string representation for NebulaGraph INSERT queries.
/// According to NebulaGraph docs:
/// - Strings: "value" (quoted and escaped)
/// - Integers: 123 (unquoted)
/// - Booleans: true/false (unquoted)
/// - NULL: NULL (unquoted)
fn csv_value_to_nebula_literal(value: &str, inferred_type: &str) -> String {
    if value.is_empty() {
        "NULL".to_string()
    } else if inferred_type == "INT64" {
        if value.parse::<i64>().is_ok() {
            value.to_string()
        } else {
            // Fallback to string if parsing fails
            format!("\"{}\"", value.replace('"', "\\\"").replace('\\', "\\\\"))
        }
    } else if inferred_type == "BOOL" {
        if value.parse::<bool>().is_ok() {
            value.to_string()
        } else {
            // Fallback to string if parsing fails
            format!("\"{}\"", value.replace('"', "\\\"").replace('\\', "\\\\"))
        }
    } else {
        // Default to string - escape quotes and backslashes
        format!("\"{}\"", value.replace('"', "\\\"").replace('\\', "\\\\"))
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

    // Detect schema for type inference
    let schema = detect_csv_schema(file_path)?;
    let mut schema_map = HashMap::new();
    for (idx, (header, type_)) in schema.iter().enumerate() {
        schema_map.insert(idx, (header.clone(), type_.clone()));
    }

    // Build property names list
    let prop_names: Vec<String> = headers.iter().skip(1).map(|s| format!("`{s}`")).collect();
    let prop_count = prop_names.len();

    // Build query template with property names and parameter placeholders
    let tag_props_clause = if prop_count == 0 {
        // Vertex without properties: tag_name()
        format!("{}()", tag_name)
    } else {
        format!("{} ({})", tag_name, prop_names.join(", "))
    };

    let query_template = if prop_count == 0 {
        // VID will be inserted as literal, no properties
        format!(
            "INSERT VERTEX {} VALUES \"{}\":();",
            tag_props_clause, "{vid}"
        )
    } else {
        let param_placeholders: Vec<String> =
            (0..prop_count).map(|i| format!("$prop{}", i)).collect();
        let values_clause = format!("({})", param_placeholders.join(", "));
        format!(
            "INSERT VERTEX {} VALUES \"{}\":{};",
            tag_props_clause, "{vid}", values_clause
        )
    };

    let mut count = 0;

    for result in csv_reader.records() {
        let record = result?;

        // First column is VID (vertex ID) - keep as literal for consistency with edge import
        let vid = record.get(0).context("Missing VID column")?;
        // Escape VID properly for use in query string
        let escaped_vid = vid.replace('"', "\\\"").replace('\\', "\\\\");

        // Build the query with VID as literal
        let query = query_template.replace("{vid}", &escaped_vid);

        // Build parameter map (only for property values)
        let mut parameters = BTreeMap::new();

        // Add property values as parameters
        for (i, header) in headers.iter().enumerate().skip(1) {
            let value = record.get(i).unwrap_or("");
            let default_type = (header.to_string(), "STRING".to_string());
            let (_, inferred_type) = schema_map.get(&i).unwrap_or(&default_type);
            let nebula_value = csv_value_to_nebula_value(value, inferred_type);
            parameters.insert(format!("prop{}", i - 1).as_bytes().to_vec(), nebula_value);
        }

        match client.execute_with_parameter(&query, parameters).await {
            Ok(_) => {
                count += 1;
                if count % batch_size == 0 {
                    info!("Imported {} nodes", count);
                }
            }
            Err(e) => {
                error!("Failed to import node: {}", e);
                return Err(e);
            }
        }
    }

    info!(
        "Finished importing {} nodes from {}",
        count,
        file_path.display()
    );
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

    // Detect schema for type inference
    let schema = detect_csv_schema(file_path)?;
    let mut schema_map = HashMap::new();
    for (idx, (header, type_)) in schema.iter().enumerate() {
        schema_map.insert(idx, (header.clone(), type_.clone()));
    }

    // Build query template with property names and parameter placeholders
    // Expect format: from_id, to_id, [properties...]
    let prop_names: Vec<String> = headers.iter().skip(2).map(|s| format!("`{s}`")).collect();
    let prop_count = prop_names.len();

    let query_template = if prop_count == 0 {
        // from_id and to_id will be inserted as literals, no properties
        // Format: INSERT EDGE edge_name () VALUES "from_id" -> "to_id":();
        format!(
            "INSERT EDGE {} () VALUES \"{}\" -> \"{}\":();",
            edge_name, "{from_id}", "{to_id}"
        )
    } else {
        // Format: INSERT EDGE edge_name (prop1, prop2) VALUES "from_id" -> "to_id":($prop1, $prop2);
        let names_clause = format!("({})", prop_names.join(", "));
        let param_placeholders: Vec<String> =
            (0..prop_count).map(|i| format!("$prop{}", i)).collect();
        let values_clause = format!("({})", param_placeholders.join(", "));
        format!(
            "INSERT EDGE {} {} VALUES \"{}\" -> \"{}\":{};",
            edge_name, names_clause, "{from_id}", "{to_id}", values_clause
        )
    };

    let mut count = 0;

    for result in csv_reader.records() {
        let record = result?;

        let from_id = record.get(0).context("Missing from_id column")?;
        let to_id = record.get(1).context("Missing to_id column")?;

        // Escape IDs properly for use in query string
        let escaped_from_id = from_id.replace('"', "\\\"").replace('\\', "\\\\");
        let escaped_to_id = to_id.replace('"', "\\\"").replace('\\', "\\\\");

        // Build the query with from_id and to_id as literals
        let query = query_template
            .replace("{from_id}", &escaped_from_id)
            .replace("{to_id}", &escaped_to_id);

        // Build parameter map (only for property values)
        let mut parameters = BTreeMap::new();

        // Add property values as parameters
        for (i, header) in headers.iter().enumerate().skip(2) {
            // Skip from_id and to_id columns
            let value = record.get(i).unwrap_or("");
            let default_type = (header.to_string(), "STRING".to_string());
            let (_, inferred_type) = schema_map.get(&i).unwrap_or(&default_type);
            let nebula_value = csv_value_to_nebula_value(value, inferred_type);
            parameters.insert(format!("prop{}", i - 2).as_bytes().to_vec(), nebula_value);
        }

        match client.execute_with_parameter(&query, parameters).await {
            Ok(_) => {
                count += 1;
                if count % batch_size == 0 {
                    info!("Imported {} edges", count);
                }
            }
            Err(e) => {
                error!("Failed to import edge: {}", e);
                return Err(e);
            }
        }
    }

    info!(
        "Finished importing {} edges from {}",
        count,
        file_path.display()
    );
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

    // Use the space
    client.use_space(&space_name).await?;

    // Find dataset files
    let (node_files, edge_files) = find_dataset_files(dataset_path)?;
    info!(
        "Found {} node files and {} edge files",
        node_files.len(),
        edge_files.len()
    );

    // Step 2: Detect all schemas first
    info!("Step 2: Detecting schemas for all files...");
    struct TagSchema {
        file_path: PathBuf,
        tag_name: String,
        properties: Vec<(String, String)>,
    }

    struct EdgeSchema {
        file_path: PathBuf,
        edge_name: String,
        properties: Vec<(String, String)>,
    }

    let mut tag_schemas = Vec::new();
    let mut edge_schemas = Vec::new();

    // Detect node file schemas
    for node_file in &node_files {
        let file_name = node_file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");

        let tag_name = file_name.replace(".csv", "").replace(".gz", "");

        match detect_csv_schema(node_file) {
            Ok(schema) => {
                let properties: Vec<(String, String)> = schema
                    .iter()
                    .skip(1) // Skip VID column
                    .map(|(name, type_)| (name.clone(), type_.clone()))
                    .collect();
                tag_schemas.push(TagSchema {
                    file_path: node_file.clone(),
                    tag_name,
                    properties,
                });
            }
            Err(e) => {
                warn!("Failed to detect schema for {}: {}", node_file.display(), e);
                warn!("Skipping file");
            }
        }
    }

    // Detect edge file schemas
    for edge_file in &edge_files {
        let file_name = edge_file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");

        let edge_name = file_name
            .replace(".csv", "")
            .replace(".gz", "")
            .replace("_relationships", "")
            .replace("_to_", "_");

        match detect_csv_schema(edge_file) {
            Ok(schema) => {
                let properties: Vec<(String, String)> = schema
                    .iter()
                    .skip(2) // Skip from_id and to_id columns
                    .map(|(name, type_)| (name.clone(), type_.clone()))
                    .collect();
                edge_schemas.push(EdgeSchema {
                    file_path: edge_file.clone(),
                    edge_name,
                    properties,
                });
            }
            Err(e) => {
                warn!("Failed to detect schema for {}: {}", edge_file.display(), e);
                warn!("Skipping file");
            }
        }
    }

    info!(
        "Detected {} tag schemas and {} edge schemas",
        tag_schemas.len(),
        edge_schemas.len()
    );

    // Step 3: Create all tag and edge schemas in parallel
    info!("Step 3: Creating all schemas in parallel...");
    let host = nebula_host.clone();
    let user = nebula_user.clone();
    let password = nebula_password.clone();
    let space = space_name.clone();

    // Create all tags in parallel
    let tag_handles: Vec<_> = tag_schemas
        .iter()
        .map(|schema| {
            let host = host.clone();
            let user = user.clone();
            let password = password.clone();
            let space = space.clone();
            let tag_name = schema.tag_name.clone();
            let properties = schema.properties.clone();
            tokio::spawn(async move {
                create_tag_parallel(
                    host,
                    nebula_port,
                    user,
                    password,
                    space,
                    tag_name,
                    properties,
                )
                .await
            })
        })
        .collect();

    // Create all edges in parallel
    let edge_handles: Vec<_> = edge_schemas
        .iter()
        .map(|schema| {
            let host = host.clone();
            let user = user.clone();
            let password = password.clone();
            let space = space.clone();
            let edge_name = schema.edge_name.clone();
            let properties = schema.properties.clone();
            tokio::spawn(async move {
                create_edge_parallel(
                    host,
                    nebula_port,
                    user,
                    password,
                    space,
                    edge_name,
                    properties,
                )
                .await
            })
        })
        .collect();

    // Wait for all schemas to be created and ready
    let (tag_results, edge_results) = tokio::join!(join_all(tag_handles), join_all(edge_handles));

    // Check for errors in tag creation
    for (i, join_result) in tag_results.iter().enumerate() {
        match join_result {
            Ok(Ok(())) => {} // Success
            Ok(Err(e)) => {
                error!("Failed to create tag '{}': {}", tag_schemas[i].tag_name, e);
                return Err(anyhow::anyhow!(
                    "Failed to create tag '{}': {}",
                    tag_schemas[i].tag_name,
                    e
                ));
            }
            Err(join_error) => {
                error!(
                    "Task panicked while creating tag '{}': {}",
                    tag_schemas[i].tag_name, join_error
                );
                return Err(anyhow::anyhow!(
                    "Task panicked while creating tag '{}': {}",
                    tag_schemas[i].tag_name,
                    join_error
                ));
            }
        }
    }

    // Check for errors in edge creation
    for (i, join_result) in edge_results.iter().enumerate() {
        match join_result {
            Ok(Ok(())) => {} // Success
            Ok(Err(e)) => {
                error!(
                    "Failed to create edge '{}': {}",
                    edge_schemas[i].edge_name, e
                );
                return Err(anyhow::anyhow!(
                    "Failed to create edge '{}': {}",
                    edge_schemas[i].edge_name,
                    e
                ));
            }
            Err(join_error) => {
                error!(
                    "Task panicked while creating edge '{}': {}",
                    edge_schemas[i].edge_name, join_error
                );
                return Err(anyhow::anyhow!(
                    "Task panicked while creating edge '{}': {}",
                    edge_schemas[i].edge_name,
                    join_error
                ));
            }
        }
    }

    info!("All schemas created and ready!");

    // Step 4: Create indexes for tags and edges
    info!("Step 4: Creating indexes for tags and edges...");
    let host = nebula_host.clone();
    let user = nebula_user.clone();
    let password = nebula_password.clone();
    let space = space_name.clone();

    // Create tag indexes in parallel
    let tag_index_handles: Vec<_> = tag_schemas
        .iter()
        .map(|schema| {
            let host = host.clone();
            let user = user.clone();
            let password = password.clone();
            let space = space.clone();
            let tag_name = schema.tag_name.clone();
            // Check if tag has an 'id' property
            let has_id_property = schema
                .properties
                .iter()
                .any(|(name, _)| name.to_lowercase() == "id");
            tokio::spawn(async move {
                create_tag_indexes_parallel(
                    host,
                    nebula_port,
                    user,
                    password,
                    space,
                    tag_name,
                    has_id_property,
                )
                .await
            })
        })
        .collect();

    // Create edge indexes in parallel
    let edge_index_handles: Vec<_> = edge_schemas
        .iter()
        .map(|schema| {
            let host = host.clone();
            let user = user.clone();
            let password = password.clone();
            let space = space.clone();
            let edge_name = schema.edge_name.clone();
            tokio::spawn(async move {
                create_edge_index_parallel(host, nebula_port, user, password, space, edge_name)
                    .await
            })
        })
        .collect();

    // Wait for all indexes to be created
    let (tag_index_results, edge_index_results) =
        tokio::join!(join_all(tag_index_handles), join_all(edge_index_handles));

    // Check for errors in tag index creation
    for (i, join_result) in tag_index_results.iter().enumerate() {
        match join_result {
            Ok(Ok(())) => {} // Success
            Ok(Err(e)) => {
                error!(
                    "Failed to create indexes for tag '{}': {}",
                    tag_schemas[i].tag_name, e
                );
                return Err(anyhow::anyhow!(
                    "Failed to create indexes for tag '{}': {}",
                    tag_schemas[i].tag_name,
                    e
                ));
            }
            Err(join_error) => {
                error!(
                    "Task panicked while creating indexes for tag '{}': {}",
                    tag_schemas[i].tag_name, join_error
                );
                return Err(anyhow::anyhow!(
                    "Task panicked while creating indexes for tag '{}': {}",
                    tag_schemas[i].tag_name,
                    join_error
                ));
            }
        }
    }

    // Check for errors in edge index creation
    for (i, join_result) in edge_index_results.iter().enumerate() {
        match join_result {
            Ok(Ok(())) => {} // Success
            Ok(Err(e)) => {
                error!(
                    "Failed to create index for edge '{}': {}",
                    edge_schemas[i].edge_name, e
                );
                return Err(anyhow::anyhow!(
                    "Failed to create index for edge '{}': {}",
                    edge_schemas[i].edge_name,
                    e
                ));
            }
            Err(join_error) => {
                error!(
                    "Task panicked while creating index for edge '{}': {}",
                    edge_schemas[i].edge_name, join_error
                );
                return Err(anyhow::anyhow!(
                    "Task panicked while creating index for edge '{}': {}",
                    edge_schemas[i].edge_name,
                    join_error
                ));
            }
        }
    }

    info!("All indexes created and ready!");

    // Step 5: Import data
    info!("Step 5: Importing data...");

    // Import node files
    for schema in &tag_schemas {
        import_csv_nodes(
            &mut client,
            &schema.file_path,
            &schema.tag_name,
            args.batch_size,
        )
        .await?;
    }

    // Import edge files
    for schema in &edge_schemas {
        import_csv_edges(
            &mut client,
            &schema.file_path,
            &schema.edge_name,
            args.batch_size,
        )
        .await?;
    }

    info!("Import completed successfully!");
    Ok(())
}
