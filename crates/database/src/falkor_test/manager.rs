use std::path::{Path, PathBuf};
use falkordb::{FalkorClientBuilder, FalkorConnectionInfo};
use tracing::{error, info};
use arrow_csv::WriterBuilder as CsvWriterBuilder;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::fs::File;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Loading statistics for a category
#[derive(Debug, Serialize, Deserialize)]
struct LoadingStat {
    rows_or_relationships: usize,
    batches: usize,
    duration_seconds: f64,
}

/// Complete loading summary
#[derive(Debug, Serialize, Deserialize)]
struct LoadingSummary {
    nodes: HashMap<String, LoadingStat>,
    relationships: HashMap<String, LoadingStat>,
    total_nodes_duration: f64,
    total_relationships_duration: f64,
    total_duration: f64,
    total_nodes_loaded: usize,
    total_relationships_loaded: usize,
    import_throughput_items_per_sec: f64,
    avg_nodes_per_sec: f64,
    avg_relationships_per_sec: f64,
}

/// Query performance statistics
#[derive(Debug, Serialize, Deserialize, Clone)]
struct QueryStat {
    name: String,
    query: String,
    runs: usize,
    successes: usize,
    failures: usize,
    mean_duration_ms: f64,
    median_duration_ms: f64,
    p95_duration_ms: f64,
    min_duration_ms: f64,
    max_duration_ms: f64,
    mean_row_count: f64,
    total_rows: usize,
}

/// Complete query performance summary
#[derive(Debug, Serialize, Deserialize)]
struct QuerySummary {
    queries: Vec<QueryStat>,
    total_queries: usize,
    concurrency: usize,
    runs_per_query: usize,
    total_duration_ms: f64,
}

/// Simple schema manager for FalkorDB
pub struct FalkorSchemaManager {
    client: falkordb::FalkorSyncClient,
    graph_name: String,
}

impl FalkorSchemaManager {
    pub fn new(connection_url: &str, graph_name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let connection_info: FalkorConnectionInfo = connection_url.try_into()?;
        let client = FalkorClientBuilder::new()
            .with_connection_info(connection_info)
            .build()?;
        
        Ok(Self {
            client,
            graph_name: graph_name.to_string(),
        })
    }
    
    // FalkorDB resolves file:// URIs relative to its data directory
    // The docs show: LOAD CSV FROM 'file://actors.csv'
    // So we just use file:// + filename (no path, relative to data dir)
    fn to_falkor_path(filename: &str) -> String {
        format!("file://{}", filename)
    }
    
    pub fn create_indexes(&self) -> Result<(), Box<dyn std::error::Error>> {
        let mut graph = self.client.select_graph(&self.graph_name);
        
        // FalkorDB is schemaless - we don't need to explicitly create tables
        // Nodes and relationships are created when data is inserted
        // However, we can create indexes for better performance
        
        info!("Creating indexes...");
        
        // Create indexes on node IDs for faster lookups
        let index_queries = vec![
            "CREATE INDEX FOR (u:GitLabUser) ON (u.id)",
            "CREATE INDEX FOR (g:GitLabGroup) ON (g.id)",
            "CREATE INDEX FOR (p:GitLabProject) ON (p.id)",
            "CREATE INDEX FOR (i:GitLabIssue) ON (i.id)",
            "CREATE INDEX FOR (m:GitLabMergeRequest) ON (m.id)",
            "CREATE INDEX FOR (e:GitLabEpic) ON (e.id)",
            "CREATE INDEX FOR (ms:GitLabMilestone) ON (ms.id)",
        ];
        
        for query in index_queries {
            match graph.query(query).execute() {
                Ok(_) => info!("Created index: {}", query),
                Err(e) => {
                    // Index might already exist, which is fine
                    info!("Index creation skipped (may already exist): {} - {}", query, e);
                }
            }
        }
        
        Ok(())
    }
    
    /// Load data from Parquet files by converting to CSV in batches
    pub fn load_data_from_parquet(&self, parquet_dir: &str) -> Result<(), Box<dyn std::error::Error>> {
        use std::time::Instant;
        let total_start = Instant::now();
        
        let mut summary = LoadingSummary {
            nodes: HashMap::new(),
            relationships: HashMap::new(),
            total_nodes_duration: 0.0,
            total_relationships_duration: 0.0,
            total_duration: 0.0,
            total_nodes_loaded: 0,
            total_relationships_loaded: 0,
            import_throughput_items_per_sec: 0.0,
            avg_nodes_per_sec: 0.0,
            avg_relationships_per_sec: 0.0,
        };
        
        let mut graph = self.client.select_graph(&self.graph_name);
        
        let parquet_path = if Path::new(parquet_dir).is_absolute() {
            PathBuf::from(parquet_dir)
        } else {
            std::env::current_dir()?.join(parquet_dir)
        };
        
        if !parquet_path.exists() {
            return Err(format!("Parquet directory does not exist: {}", parquet_path.display()).into());
        }
        
        info!("Loading data from Parquet: {}", parquet_path.display());
        
        // Define node loading queries - using simple CREATE with explicit properties
        // This pattern is faster and more reliable than MERGE + SET for bulk loads
        let node_queries = vec![
            ("Users", "gitlab_users.parquet", 
                "CREATE (:GitLabUser {id: toInteger(row.id), username: row.username, name: row.name, email: row.email, created_at: row.created_at, is_admin: toInteger(row.is_admin), is_bot: toInteger(row.is_bot)})"),
            ("Groups", "gitlab_groups.parquet",
                "CREATE (:GitLabGroup {id: toInteger(row.id), name: row.name, path: row.path, description: row.description, visibility: row.visibility, created_at: row.created_at, updated_at: row.updated_at, projects_count: toInteger(row.projects_count), members_count: toInteger(row.members_count)})"),
            ("Projects", "gitlab_projects.parquet",
                "CREATE (:GitLabProject {id: toInteger(row.id), name: row.name, description: row.description, visibility: row.visibility, created_at: row.created_at, updated_at: row.updated_at, stars_count: toInteger(row.stars_count), forks_count: toInteger(row.forks_count), issues_count: toInteger(row.issues_count), merge_requests_count: toInteger(row.merge_requests_count)})"),
            ("Issues", "gitlab_issues.parquet",
                "CREATE (:GitLabIssue {id: toInteger(row.id), iid: toInteger(row.iid), project_id: toInteger(row.project_id), author_id: toInteger(row.author_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at, labels: row.labels})"),
            ("MergeRequests", "gitlab_merge_requests.parquet",
                "CREATE (:GitLabMergeRequest {id: toInteger(row.id), iid: toInteger(row.iid), project_id: toInteger(row.project_id), author_id: toInteger(row.author_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at, source_branch: row.source_branch, target_branch: row.target_branch, labels: row.labels, draft: toInteger(row.draft), changes_count: toInteger(row.changes_count), additions: toInteger(row.additions), deletions: toInteger(row.deletions), commits_count: toInteger(row.commits_count)})"),
            ("Epics", "gitlab_epics.parquet",
                "CREATE (:GitLabEpic {id: toInteger(row.id), iid: toInteger(row.iid), group_id: toInteger(row.group_id), author_id: toInteger(row.author_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at, labels: row.labels})"),
            ("Milestones", "gitlab_milestones.parquet",
                "CREATE (:GitLabMilestone {id: toInteger(row.id), project_id: toInteger(row.project_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at})"),
        ];
        
        // Load all nodes
        let nodes_start = Instant::now();
        for (label, filename, create_clause) in node_queries {
            let stat = self.load_parquet_as_csv(&mut graph, &parquet_path, label, filename, create_clause)?;
            if let Some(stat) = stat {
                summary.nodes.insert(label.to_string(), stat);
            }
        }
        let nodes_duration = nodes_start.elapsed();
        summary.total_nodes_duration = nodes_duration.as_secs_f64();
        
        // Load Relationships
        let rels_start = Instant::now();
        let rel_stats = self.load_relationships_from_parquet(&mut graph, &parquet_path)?;
        summary.relationships = rel_stats;
        let rels_duration = rels_start.elapsed();
        summary.total_relationships_duration = rels_duration.as_secs_f64();
        
        let total_duration = total_start.elapsed();
        summary.total_duration = total_duration.as_secs_f64();
        
        // Calculate totals and throughput metrics
        summary.total_nodes_loaded = summary.nodes.values()
            .map(|stat| stat.rows_or_relationships)
            .sum();
        summary.total_relationships_loaded = summary.relationships.values()
            .map(|stat| stat.rows_or_relationships)
            .sum();
        
        let total_items = summary.total_nodes_loaded + summary.total_relationships_loaded;
        summary.import_throughput_items_per_sec = if summary.total_duration > 0.0 {
            total_items as f64 / summary.total_duration
        } else {
            0.0
        };
        
        summary.avg_nodes_per_sec = if summary.total_nodes_duration > 0.0 {
            summary.total_nodes_loaded as f64 / summary.total_nodes_duration
        } else {
            0.0
        };
        
        summary.avg_relationships_per_sec = if summary.total_relationships_duration > 0.0 {
            summary.total_relationships_loaded as f64 / summary.total_relationships_duration
        } else {
            0.0
        };
        
        // Write JSON to file
        let json_output = serde_json::to_string_pretty(&summary)?;
        let output_file = "falkordb_loading_stats.json";
        std::fs::write(output_file, &json_output)?;
        println!("✅ Loading stats written to: {}", output_file);
        
        // Print as pretty JSON
        println!("\n{}", "=".repeat(80));
        println!("DATA LOADING SUMMARY (JSON)");
        println!("{}", "=".repeat(80));
        println!("{}", json_output);
        println!("{}\n", "=".repeat(80));
        
        // Print human-readable summary
        println!("📊 Import Statistics:");
        println!("   Total Nodes:          {}", summary.total_nodes_loaded);
        println!("   Total Relationships:  {}", summary.total_relationships_loaded);
        println!("   Total Items:          {}", total_items);
        println!("   Total Time:           {:.2}s", summary.total_duration);
        println!("   Overall Throughput:   {:.2} items/sec", summary.import_throughput_items_per_sec);
        println!("   Nodes Throughput:     {:.2} nodes/sec", summary.avg_nodes_per_sec);
        println!("   Rels Throughput:      {:.2} rels/sec", summary.avg_relationships_per_sec);
        println!();
        
        Ok(())
    }
    
    fn load_parquet_as_csv(
        &self,
        graph: &mut falkordb::SyncGraph,
        parquet_path: &Path,
        label: &str,
        parquet_filename: &str,
        create_clause: &str,
    ) -> Result<Option<LoadingStat>, Box<dyn std::error::Error>> {
        use std::time::Instant;
        let category_start = Instant::now();
        
        let parquet_file = parquet_path.join(parquet_filename);
        if !parquet_file.exists() {
            info!("Skipping {} (file not found)", parquet_filename);
            return Ok(None);
        }
        
        info!("Loading {} in batches from Parquet...", parquet_filename);
        
        // Open Parquet file
        let file = File::open(&parquet_file).map_err(|e| {
            format!("Failed to open {}: {}", parquet_file.display(), e)
        })?;
        
        let builder = ParquetRecordBatchReaderBuilder::try_new(file).map_err(|e| {
            format!("Failed to create Parquet reader for {}: {}", parquet_filename, e)
        })?;
        
        let metadata = builder.metadata();
        let num_row_groups = metadata.num_row_groups();
        info!("Parquet file {} has {} row groups", parquet_filename, num_row_groups);
        
        // Use smaller batch size for nodes (large string columns), larger for relationships
        let batch_size = if parquet_filename.contains("relationships") {
            500_000
        } else {
            50_000  // Reduced from 100k - MergeRequests have large string fields that overwhelm DB
        };
        
        let reader = builder.with_batch_size(batch_size).build().map_err(|e| {
            format!("Failed to build Parquet reader for {}: {}", parquet_filename, e)
        })?;
        
        // Process in batches - stream directly to CSV without accumulating in memory
        let mut batch_num = 0;
        let mut total_rows = 0;
        let mut current_batch_rows = 0;
        let mut csv_writer: Option<arrow_csv::Writer<std::io::BufWriter<File>>> = None;
        let mut current_csv_file: Option<PathBuf> = None;
        
        // Target: ~100K rows per FalkorDB load operation
        let target_batch_rows = batch_size;
        
        for batch_result in reader {
            let batch = batch_result.map_err(|e| {
                format!("Failed to read batch from {}: {}", parquet_filename, e)
            })?;
            
            let rows_in_batch = batch.num_rows();
            
            // Start a new CSV file if we don't have one
            if csv_writer.is_none() {
                let csv_filename = format!("{}_batch_{}.csv", 
                    parquet_filename.replace(".parquet", ""), 
                    batch_num);
                let csv_path = parquet_path.join(&csv_filename);
                
                let out_file = File::create(&csv_path)?;
                let writer = CsvWriterBuilder::new()
                    .with_header(true)
                    .build(std::io::BufWriter::new(out_file));
                
                csv_writer = Some(writer);
                current_csv_file = Some(csv_path);
            }
            
            // Write batch to CSV
            csv_writer.as_mut().unwrap().write(&batch)?;
            current_batch_rows += rows_in_batch;
            
            // Load to FalkorDB when we hit target size
            if current_batch_rows >= target_batch_rows {
                // Close the CSV writer
                drop(csv_writer.take());
                
                let csv_path = current_csv_file.take().unwrap();
                println!("Loading {} batch {} ({} rows)...", label, batch_num, current_batch_rows);
                
                // Load this CSV into FalkorDB
                self.load_csv_batch_to_falkor(
                    graph,
                    &csv_path,
                    create_clause,
                    label,
                    batch_num,
                )?;
                
                total_rows += current_batch_rows;
                println!("{} progress: {} rows loaded across {} batches", label, total_rows, batch_num + 1);
                
                // Clean up
                std::fs::remove_file(&csv_path)?;
                
                current_batch_rows = 0;
                batch_num += 1;
            }
        }
        
        // Load any remaining data
        if current_batch_rows > 0 {
            drop(csv_writer.take());
            let csv_path = current_csv_file.take().unwrap();
            println!("Loading {} batch {} ({} rows)...", label, batch_num, current_batch_rows);
            
            self.load_csv_batch_to_falkor(
                graph,
                &csv_path,
                create_clause,
                label,
                batch_num,
            )?;
            
            total_rows += current_batch_rows;
            std::fs::remove_file(&csv_path)?;
            batch_num += 1;
        }
        
        let category_duration = category_start.elapsed();
        println!("✅ {} CATEGORY LOADED SUCCESSFULLY: {} total rows in {} batches ({:.2}s)", 
                 label, total_rows, batch_num, category_duration.as_secs_f64());
        Ok(Some(LoadingStat {
            rows_or_relationships: total_rows,
            batches: batch_num,
            duration_seconds: category_duration.as_secs_f64(),
        }))
    }
    
    fn load_csv_batch_to_falkor(
        &self,
        graph: &mut falkordb::SyncGraph,
        csv_path: &Path,
        create_clause: &str,
        label: &str,
        batch_num: usize,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Load into FalkorDB with retry logic
        let csv_filename = csv_path.file_name().unwrap().to_str().unwrap();
        let uri = Self::to_falkor_path(csv_filename);
        let query = format!(
            "LOAD CSV WITH HEADERS FROM '{}' AS row {}",
            uri, create_clause
        );
        
        let mut retries = 5;
        let mut delay_secs = 2;
        
        loop {
            match graph.query(&query).with_timeout(300_000).execute() { // 5 minute timeout
                Ok(_) => {
                    break;
                }
                Err(e) => {
                    retries -= 1;
                    if retries == 0 {
                        error!("Failed to load {} batch {} after all retries: {:?}", label, batch_num, e);
                        return Err(format!("Failed to load {} batch {}: {:?}", label, batch_num, e).into());
                    }
                    
                    error!("Failed to load {} batch {} (attempt {}), retrying in {}s: {:?}", 
                           label, batch_num, 5 - retries, delay_secs, e);
                    std::thread::sleep(std::time::Duration::from_secs(delay_secs));
                    
                    // Exponential backoff
                    delay_secs = (delay_secs * 2).min(30);
                    
                    // Reconnect
                    *graph = self.client.select_graph(&self.graph_name);
                }
            }
        }
        
        Ok(())
    }
    
    fn load_relationships_from_parquet(&self, graph: &mut falkordb::SyncGraph, parquet_path: &Path) -> Result<HashMap<String, LoadingStat>, Box<dyn std::error::Error>> {
        info!("Loading relationships from Parquet...");
        
        let relationships = vec![
            ("gitlabissue_to_gitlabuser_relationships.parquet", "GitLabIssue", "GitLabUser", "AUTHORED_BY"),
            ("gitlabmergerequest_to_gitlabuser_relationships.parquet", "GitLabMergeRequest", "GitLabUser", "AUTHORED_BY"),
            ("gitlabepic_to_gitlabuser_relationships.parquet", "GitLabEpic", "GitLabUser", "AUTHORED_BY"),
            ("gitlabissue_to_gitlabproject_relationships.parquet", "GitLabIssue", "GitLabProject", "BELONGS_TO_PROJECT"),
            ("gitlabmergerequest_to_gitlabproject_relationships.parquet", "GitLabMergeRequest", "GitLabProject", "BELONGS_TO_PROJECT"),
            ("gitlabmilestone_to_gitlabproject_relationships.parquet", "GitLabMilestone", "GitLabProject", "BELONGS_TO_PROJECT"),
            ("gitlabuser_to_gitlabproject_relationships.parquet", "GitLabUser", "GitLabProject", "MEMBER_OF_PROJECT"),
            ("gitlabgroup_to_gitlabproject_relationships.parquet", "GitLabGroup", "GitLabProject", "CONTAINS_PROJECT"),
            ("gitlabissue_to_gitlabmilestone_relationships.parquet", "GitLabIssue", "GitLabMilestone", "IN_MILESTONE"),
            ("gitlabissue_to_gitlabepic_relationships.parquet", "GitLabIssue", "GitLabEpic", "IN_EPIC"),
            ("gitlabmergerequest_to_gitlabissue_relationships.parquet", "GitLabMergeRequest", "GitLabIssue", "CLOSES_ISSUE"),
            ("gitlabepic_to_gitlabgroup_relationships.parquet", "GitLabEpic", "GitLabGroup", "BELONGS_TO_GROUP"),
            ("gitlabuser_to_gitlabgroup_relationships.parquet", "GitLabUser", "GitLabGroup", "MEMBER_OF_GROUP"),
            ("gitlabissue_to_gitlabissue_relationships.parquet", "GitLabIssue", "GitLabIssue", "RELATED_TO_ISSUE"),
            ("gitlabmergerequest_to_gitlabmergerequest_relationships.parquet", "GitLabMergeRequest", "GitLabMergeRequest", "RELATED_TO_MERGE_REQUEST"),
        ];
        
        let mut rel_stats = HashMap::new();
        for (filename, from_label, to_label, rel_type) in relationships {
            let stat = self.load_relationship_from_parquet(graph, parquet_path, filename, from_label, to_label, rel_type)?;
            if let Some(stat) = stat {
                rel_stats.insert(rel_type.to_string(), stat);
            }
        }
        
        info!("Relationships loaded successfully");
        Ok(rel_stats)
    }
    
    fn load_relationship_from_parquet(
        &self,
        graph: &mut falkordb::SyncGraph,
        parquet_path: &Path,
        parquet_filename: &str,
        from_label: &str,
        to_label: &str,
        rel_type: &str,
    ) -> Result<Option<LoadingStat>, Box<dyn std::error::Error>> {
        use std::time::Instant;
        let rel_start = Instant::now();
        
        let parquet_file = parquet_path.join(parquet_filename);
        if !parquet_file.exists() {
            info!("Skipping {} (file not found)", parquet_filename);
            return Ok(None);
        }
        
        info!("Loading {} relationships in batches from Parquet...", rel_type);
        
        // Open Parquet file
        let file = File::open(&parquet_file).map_err(|e| {
            format!("Failed to open relationship file {}: {}", parquet_file.display(), e)
        })?;
        
        let builder = ParquetRecordBatchReaderBuilder::try_new(file).map_err(|e| {
            format!("Failed to create Parquet reader for {} relationships: {}", rel_type, e)
        })?;
        
        let metadata = builder.metadata();
        let num_row_groups = metadata.num_row_groups();
        info!("Relationship file {} has {} row groups", parquet_filename, num_row_groups);
        
        let reader = builder.with_batch_size(500_000).build().map_err(|e| {
            format!("Failed to build Parquet reader for {} relationships: {}", rel_type, e)
        })?;
        
        // Process in batches - stream directly to CSV without accumulating in memory
        let mut batch_num = 0;
        let mut total_rels = 0;
        let mut current_batch_rows = 0;
        let mut csv_writer: Option<arrow_csv::Writer<std::io::BufWriter<File>>> = None;
        let mut current_csv_file: Option<PathBuf> = None;
        let target_batch_rows = 500_000;
        
        for batch_result in reader {
            let batch = batch_result.map_err(|e| {
                format!("Failed to read batch from {}: {}", parquet_filename, e)
            })?;
            
            let rows_in_batch = batch.num_rows();
            
            // Start a new CSV file if we don't have one
            if csv_writer.is_none() {
                let csv_filename = format!("{}_batch_{}.csv", 
                    parquet_filename.replace(".parquet", ""), 
                    batch_num);
                let csv_path = parquet_path.join(&csv_filename);
                
                let out_file = File::create(&csv_path)?;
                let writer = CsvWriterBuilder::new()
                    .with_header(true)
                    .build(std::io::BufWriter::new(out_file));
                
                csv_writer = Some(writer);
                current_csv_file = Some(csv_path);
            }
            
            // Write batch to CSV
            csv_writer.as_mut().unwrap().write(&batch)?;
            current_batch_rows += rows_in_batch;
            
            // Load to FalkorDB when we hit target size
            if current_batch_rows >= target_batch_rows {
                // Close the CSV writer
                drop(csv_writer.take());
                
                let csv_path = current_csv_file.take().unwrap();
                println!("Loading {} batch {} ({} relationships)...", rel_type, batch_num, current_batch_rows);
                
                // Load this CSV into FalkorDB
                self.load_relationship_csv_to_falkor(
                    graph,
                    &csv_path,
                    from_label,
                    to_label,
                    rel_type,
                    batch_num,
                )?;
                
                total_rels += current_batch_rows;
                println!("{} progress: {} relationships loaded across {} batches", rel_type, total_rels, batch_num + 1);
                
                // Clean up
                std::fs::remove_file(&csv_path)?;
                
                current_batch_rows = 0;
                batch_num += 1;
            }
        }
        
        // Load any remaining data
        if current_batch_rows > 0 {
            drop(csv_writer.take());
            let csv_path = current_csv_file.take().unwrap();
            println!("Loading {} batch {} ({} relationships)...", rel_type, batch_num, current_batch_rows);
            
            self.load_relationship_csv_to_falkor(
                graph,
                &csv_path,
                from_label,
                to_label,
                rel_type,
                batch_num,
            )?;
            
            total_rels += current_batch_rows;
            std::fs::remove_file(&csv_path)?;
            batch_num += 1;
        }
        
        let rel_duration = rel_start.elapsed();
        println!("✅ {} relationships loaded successfully: {} total relationships in {} batches ({:.2}s)", 
                 rel_type, total_rels, batch_num, rel_duration.as_secs_f64());
        Ok(Some(LoadingStat {
            rows_or_relationships: total_rels,
            batches: batch_num,
            duration_seconds: rel_duration.as_secs_f64(),
        }))
    }
    
    fn load_relationship_csv_to_falkor(
        &self,
        graph: &mut falkordb::SyncGraph,
        csv_path: &Path,
        from_label: &str,
        to_label: &str,
        rel_type: &str,
        batch_num: usize,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Load into FalkorDB with retry logic
        let csv_filename = csv_path.file_name().unwrap().to_str().unwrap();
        let uri = Self::to_falkor_path(csv_filename);
        let query = format!(
            "LOAD CSV WITH HEADERS FROM '{}' AS row \
             MATCH (from:{} {{id: toInteger(row.FROM)}}), (to:{} {{id: toInteger(row.TO)}}) \
             MERGE (from)-[:{}]->(to)",
            uri,
            from_label,
            to_label,
            rel_type
        );
        
        let mut retries = 5;
        let mut delay_secs = 2;
        
        loop {
            match graph.query(&query).with_timeout(300_000).execute() { // 5 minute timeout
                Ok(_) => {
                    break;
                }
                Err(e) => {
                    retries -= 1;
                    if retries == 0 {
                        error!("Failed to load {} batch {} after all retries: {:?}", rel_type, batch_num, e);
                        return Err(format!("Failed to load {} batch {}: {:?}", rel_type, batch_num, e).into());
                    }
                    
                    error!("Failed to load {} batch {} (attempt {}), retrying in {}s: {:?}", 
                           rel_type, batch_num, 5 - retries, delay_secs, e);
                    std::thread::sleep(std::time::Duration::from_secs(delay_secs));
                    
                    // Exponential backoff
                    delay_secs = (delay_secs * 2).min(30);
                    
                    // Reconnect
                    *graph = self.client.select_graph(&self.graph_name);
                }
            }
        }
        
        Ok(())
    }
    
    pub fn run_test_query(&self) -> Result<(), Box<dyn std::error::Error>> {
        self.run_test_query_with_concurrency(8, 20)
    }
    
    pub fn run_test_query_with_concurrency(&self, concurrency: usize, runs_per_query: usize) -> Result<(), Box<dyn std::error::Error>> {
        info!("Running performance test queries with concurrency={}, runs_per_query={}...", concurrency, runs_per_query);
        
        // Define all test queries
        let all_queries = vec![
            ("Users count", "MATCH (u:GitLabUser) RETURN count(u) as count"),
            ("Groups count", "MATCH (g:GitLabGroup) RETURN count(g) as count"),
            ("Projects count", "MATCH (p:GitLabProject) RETURN count(p) as count"),
            ("Issues count", "MATCH (i:GitLabIssue) RETURN count(i) as count"),
            ("MergeRequests count", "MATCH (m:GitLabMergeRequest) RETURN count(m) as count"),
            ("Epics count", "MATCH (e:GitLabEpic) RETURN count(e) as count"),
            ("Milestones count", "MATCH (ms:GitLabMilestone) RETURN count(ms) as count"),
            ("Issues per project", "MATCH (i:GitLabIssue)-[r:BELONGS_TO_PROJECT]->(p:GitLabProject) WHERE ID(r) >= 0 \
                                   RETURN p.name, count(i) as issue_count \
                                   ORDER BY issue_count DESC LIMIT 10"),
            ("Most active users", "MATCH (i:GitLabIssue)-[r:AUTHORED_BY]->(u:GitLabUser) WHERE ID(r) >= 0 \
                                   RETURN u.username, count(i) as issues_authored \
                                   ORDER BY issues_authored DESC LIMIT 10"),
            ("Assigned issues", "MATCH (i:GitLabIssue)-[r:ASSIGNED_TO]->(u:GitLabUser) \
                                 WHERE ID(r) >= 0 \
                                 RETURN count(i) as assigned_issues_count"),
            ("MRs closing issues", "MATCH (mr:GitLabMergeRequest)-[r:CLOSES_ISSUE]->(i:GitLabIssue) \
                                    WHERE ID(r) >= 0 \
                                    RETURN count(mr) as mrs_closing_issues"),
            ("Issues in milestones", "MATCH (i:GitLabIssue)-[r:IN_MILESTONE]->(m:GitLabMilestone) WHERE ID(r) >= 0 \
                                      RETURN m.title, count(i) as issues_in_milestone \
                                      ORDER BY issues_in_milestone DESC LIMIT 5"),
            ("Epic to issues", "MATCH (i:GitLabIssue)-[r:IN_EPIC]->(e:GitLabEpic) WHERE ID(r) >= 0 \
                               RETURN e.title, count(i) as issues_in_epic \
                               ORDER BY issues_in_epic DESC LIMIT 5"),
            ("Users with most projects", "MATCH (u:GitLabUser)-[r:MEMBER_OF_PROJECT]->(p:GitLabProject) WHERE ID(r) >= 0 \
                                          RETURN u.username, count(p) as project_count \
                                          ORDER BY project_count DESC LIMIT 5"),
            ("Project-Issue-Assignee chain", "MATCH (p:GitLabProject)<-[r1:BELONGS_TO_PROJECT]-(i:GitLabIssue)-[r2:ASSIGNED_TO]->(u:GitLabUser) \
                                              WHERE ID(r1) >= 0 AND ID(r2) >= 0 \
                                              RETURN p.name, i.title, u.username LIMIT 10"),
            ("Relationship counts", "MATCH ()-[r]->() WHERE ID(r) >= 0 RETURN type(r) as rel_type, count(r) as count"),
        ];
        
        let mut query_stats = Vec::new();
        
        for (name, query) in all_queries.into_iter() {
            println!("\n=== Running query: {} ===", name);
            let stat = self.run_query_concurrent(name, query, concurrency, runs_per_query)?;
            query_stats.push(stat);
        }
        
        // Calculate total duration
        let total_duration_ms: f64 = query_stats.iter().map(|s| s.mean_duration_ms * s.runs as f64).sum();
        
        let summary = QuerySummary {
            queries: query_stats,
            total_queries: 16,
            concurrency,
            runs_per_query,
            total_duration_ms,
        };
        
        // Write JSON to file
        let json_output = serde_json::to_string_pretty(&summary)?;
        let output_file = "falkordb_query_stats.json";
        std::fs::write(output_file, &json_output)?;
        println!("✅ Query stats written to: {}", output_file);
        
        // Print as pretty JSON
        println!("\n{}", "=".repeat(80));
        println!("QUERY PERFORMANCE SUMMARY (JSON)");
        println!("{}", "=".repeat(80));
        println!("{}", json_output);
        println!("{}\n", "=".repeat(80));
        
        info!("All performance queries completed successfully!");
        Ok(())
    }
    
    fn run_query_concurrent(
        &self,
        name: &str,
        query: &str,
        concurrency: usize,
        runs_per_query: usize,
    ) -> Result<QueryStat, Box<dyn std::error::Error>> {
        use std::time::Instant;
        use std::thread;
        
        println!("Running query '{}' with {} threads, {} total runs", name, concurrency, runs_per_query);
        
        let thread_count = std::cmp::max(1, std::cmp::min(concurrency, runs_per_query));
        let mut handles = Vec::with_capacity(thread_count);
        
        // Distribute runs across threads
        let mut base = vec![runs_per_query / thread_count; thread_count];
        for i in 0..(runs_per_query % thread_count) {
            base[i] += 1;
        }
        
        let connection_url = format!("falkor://127.0.0.1:6379");
        let graph_name = self.graph_name.clone();
        let query_str = query.to_string();
        let query_name = name.to_string();
        
        for (thread_id, runs) in base.into_iter().enumerate() {
            let connection_url = connection_url.clone();
            let graph_name = graph_name.clone();
            let query_str = query_str.clone();
            let query_name = query_name.clone();
            
            handles.push(thread::spawn(move || {
                // Create new connection for this thread
                let connection_info: FalkorConnectionInfo = connection_url.as_str().try_into().unwrap();
                let client = FalkorClientBuilder::new()
                    .with_connection_info(connection_info)
                    .build()
                    .expect("Failed to build client");
                let mut graph = client.select_graph(&graph_name);
                
                let mut durations = Vec::with_capacity(runs);
                let mut row_counts = Vec::with_capacity(runs);
                let mut successes = 0usize;
                let mut failures = 0usize;
                
                for run_num in 0..runs {
                    if run_num % 10 == 0 && run_num > 0 {
                        println!("  Thread {}: completed {}/{} runs", thread_id, run_num, runs);
                    }
                    
                    let start = Instant::now();
                    match graph.query(&query_str).with_timeout(300_000).execute() {
                        Ok(mut result) => {
                            let dur = start.elapsed();
                            let mut row_count = 0;
                            while let Some(_row) = result.data.next() {
                                row_count += 1;
                            }
                            durations.push(dur.as_secs_f64() * 1000.0);
                            row_counts.push(row_count);
                            successes += 1;
                        }
                        Err(e) => {
                            let dur = start.elapsed();
                            error!("Query '{}' failed in thread {}: {}", query_name, thread_id, e);
                            durations.push(dur.as_secs_f64() * 1000.0);
                            row_counts.push(0);
                            failures += 1;
                        }
                    }
                }
                
                (durations, row_counts, successes, failures)
            }));
        }
        
        // Collect results from all threads
        let mut all_durations = Vec::with_capacity(runs_per_query);
        let mut all_row_counts = Vec::with_capacity(runs_per_query);
        let mut total_successes = 0usize;
        let mut total_failures = 0usize;
        
        for handle in handles {
            let (mut durations, mut row_counts, successes, failures) = handle.join()
                .expect("Thread panicked");
            all_durations.append(&mut durations);
            all_row_counts.append(&mut row_counts);
            total_successes += successes;
            total_failures += failures;
        }
        
        // Calculate statistics
        let mut sorted_durations = all_durations.clone();
        sorted_durations.sort_by(|a, b| a.partial_cmp(b).unwrap());
        
        let mean_duration_ms = all_durations.iter().sum::<f64>() / all_durations.len() as f64;
        let median_duration_ms = sorted_durations[sorted_durations.len() / 2];
        let p95_idx = (sorted_durations.len() as f64 * 0.95) as usize;
        let p95_duration_ms = sorted_durations[p95_idx.min(sorted_durations.len() - 1)];
        let min_duration_ms = *sorted_durations.first().unwrap_or(&0.0);
        let max_duration_ms = *sorted_durations.last().unwrap_or(&0.0);
        
        let total_rows: usize = all_row_counts.iter().sum();
        let mean_row_count = total_rows as f64 / all_row_counts.len() as f64;
        
        println!("✅ Query '{}' completed:", name);
        println!("   Runs: {}, Successes: {}, Failures: {}", runs_per_query, total_successes, total_failures);
        println!("   Duration: mean={:.2}ms, median={:.2}ms, p95={:.2}ms, min={:.2}ms, max={:.2}ms",
                 mean_duration_ms, median_duration_ms, p95_duration_ms, min_duration_ms, max_duration_ms);
        println!("   Rows: mean={:.1}, total={}", mean_row_count, total_rows);
        
        Ok(QueryStat {
            name: name.to_string(),
            query: query.to_string(),
            runs: runs_per_query,
            successes: total_successes,
            failures: total_failures,
            mean_duration_ms,
            median_duration_ms,
            p95_duration_ms,
            min_duration_ms,
            max_duration_ms,
            mean_row_count,
            total_rows,
        })
    }
}