use std::path::{Path, PathBuf};
use falkordb::{FalkorClientBuilder, FalkorConnectionInfo};
use tracing::{error, info};
use arrow_csv::WriterBuilder as CsvWriterBuilder;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::fs::File;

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
    
    pub fn create_schema(&self) -> Result<(), Box<dyn std::error::Error>> {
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
    
    pub fn load_data_from_csv(&self, csv_dir: &str) -> Result<(), Box<dyn std::error::Error>> {
        let mut graph = self.client.select_graph(&self.graph_name);
        
        // Get absolute path for CSV directory
        let csv_path = if std::path::Path::new(csv_dir).is_absolute() {
            std::path::PathBuf::from(csv_dir)
        } else {
            std::env::current_dir()?.join(csv_dir)
        };
        
        if !csv_path.exists() {
            return Err(format!("CSV directory does not exist: {}", csv_path.display()).into());
        }
        
        info!("Loading data from: {}", csv_path.display());
        
        // Define node loading queries
        // Using MERGE + SET pattern for cleaner code and idempotency
        let node_queries = vec![
            ("Users", "gitlab_users.csv", 
                "MERGE (n:GitLabUser {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.is_admin = toInteger(row.is_admin), n.is_bot = toInteger(row.is_bot)"),
            ("Groups", "gitlab_groups.csv",
                "MERGE (n:GitLabGroup {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.projects_count = toInteger(row.projects_count), n.members_count = toInteger(row.members_count)"),
            ("Projects", "gitlab_projects.csv",
                "MERGE (n:GitLabProject {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.stars_count = toInteger(row.stars_count), n.forks_count = toInteger(row.forks_count), n.issues_count = toInteger(row.issues_count), n.merge_requests_count = toInteger(row.merge_requests_count)"),
            ("Issues", "gitlab_issues.csv",
                "MERGE (n:GitLabIssue {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.iid = toInteger(row.iid), n.project_id = toInteger(row.project_id), n.author_id = toInteger(row.author_id), n.assignee_id = CASE WHEN row.assignee_id IS NOT NULL THEN toInteger(row.assignee_id) ELSE null END, n.weight = CASE WHEN row.weight IS NOT NULL THEN toInteger(row.weight) ELSE null END, n.milestone_id = CASE WHEN row.milestone_id IS NOT NULL THEN toInteger(row.milestone_id) ELSE null END, n.epic_id = CASE WHEN row.epic_id IS NOT NULL THEN toInteger(row.epic_id) ELSE null END"),
            ("MergeRequests", "gitlab_merge_requests.csv",
                "MERGE (n:GitLabMergeRequest {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.iid = toInteger(row.iid), n.project_id = toInteger(row.project_id), n.author_id = toInteger(row.author_id), n.assignee_id = CASE WHEN row.assignee_id IS NOT NULL THEN toInteger(row.assignee_id) ELSE null END, n.draft = toInteger(row.draft), n.changes_count = toInteger(row.changes_count), n.additions = toInteger(row.additions), n.deletions = toInteger(row.deletions), n.commits_count = toInteger(row.commits_count)"),
            ("Epics", "gitlab_epics.csv",
                "MERGE (n:GitLabEpic {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.iid = toInteger(row.iid), n.group_id = toInteger(row.group_id), n.author_id = toInteger(row.author_id)"),
            ("Milestones", "gitlab_milestones.csv",
                "MERGE (n:GitLabMilestone {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.project_id = toInteger(row.project_id)"),
        ];
        
        // Load all nodes
        for (label, filename, create_clause) in node_queries {
            self.load_csv_data(&mut graph, &csv_path, label, filename, create_clause)?;
        }
        
        // Load Relationships
        self.load_relationships(&mut graph, &csv_path)?;
        
        Ok(())
    }
    
    /// Load data from Parquet files by converting to CSV in batches
    pub fn load_data_from_parquet(&self, parquet_dir: &str) -> Result<(), Box<dyn std::error::Error>> {
        use std::time::Instant;
        let total_start = Instant::now();
        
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
        
        // Define node loading queries (same as CSV but with .parquet extension)
        // Using MERGE + SET pattern for cleaner code and idempotency
        let node_queries = vec![
            ("Users", "gitlab_users.parquet", 
                "MERGE (n:GitLabUser {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.is_admin = toInteger(row.is_admin), n.is_bot = toInteger(row.is_bot)"),
            ("Groups", "gitlab_groups.parquet",
                "MERGE (n:GitLabGroup {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.projects_count = toInteger(row.projects_count), n.members_count = toInteger(row.members_count)"),
            ("Projects", "gitlab_projects.parquet",
                "MERGE (n:GitLabProject {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.stars_count = toInteger(row.stars_count), n.forks_count = toInteger(row.forks_count), n.issues_count = toInteger(row.issues_count), n.merge_requests_count = toInteger(row.merge_requests_count)"),
            ("Issues", "gitlab_issues.parquet",
                "MERGE (n:GitLabIssue {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.iid = toInteger(row.iid), n.project_id = toInteger(row.project_id), n.author_id = toInteger(row.author_id), n.assignee_id = CASE WHEN row.assignee_id IS NOT NULL THEN toInteger(row.assignee_id) ELSE null END, n.weight = CASE WHEN row.weight IS NOT NULL THEN toInteger(row.weight) ELSE null END, n.milestone_id = CASE WHEN row.milestone_id IS NOT NULL THEN toInteger(row.milestone_id) ELSE null END, n.epic_id = CASE WHEN row.epic_id IS NOT NULL THEN toInteger(row.epic_id) ELSE null END"),
            ("MergeRequests", "gitlab_merge_requests.parquet",
                "MERGE (n:GitLabMergeRequest {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.iid = toInteger(row.iid), n.project_id = toInteger(row.project_id), n.author_id = toInteger(row.author_id), n.assignee_id = CASE WHEN row.assignee_id IS NOT NULL THEN toInteger(row.assignee_id) ELSE null END, n.draft = toInteger(row.draft), n.changes_count = toInteger(row.changes_count), n.additions = toInteger(row.additions), n.deletions = toInteger(row.deletions), n.commits_count = toInteger(row.commits_count)"),
            ("Epics", "gitlab_epics.parquet",
                "MERGE (n:GitLabEpic {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.iid = toInteger(row.iid), n.group_id = toInteger(row.group_id), n.author_id = toInteger(row.author_id)"),
            ("Milestones", "gitlab_milestones.parquet",
                "MERGE (n:GitLabMilestone {id: toInteger(row.id)}) SET n = row, n.id = toInteger(row.id), n.project_id = toInteger(row.project_id)"),
        ];
        
        // Load all nodes
        let nodes_start = Instant::now();
        for (label, filename, create_clause) in node_queries {
            self.load_parquet_as_csv(&mut graph, &parquet_path, label, filename, create_clause)?;
        }
        let nodes_duration = nodes_start.elapsed();
        
        // Load Relationships
        let rels_start = Instant::now();
        self.load_relationships_from_parquet(&mut graph, &parquet_path)?;
        let rels_duration = rels_start.elapsed();
        
        let total_duration = total_start.elapsed();
        
        println!("\n=== DATA LOADING PERFORMANCE SUMMARY ===");
        println!("Nodes:          {:.2}s", nodes_duration.as_secs_f64());
        println!("Relationships:  {:.2}s", rels_duration.as_secs_f64());
        println!("TOTAL:          {:.2}s\n", total_duration.as_secs_f64());
        
        Ok(())
    }
    
    fn load_parquet_as_csv(
        &self,
        graph: &mut falkordb::SyncGraph,
        parquet_path: &Path,
        label: &str,
        parquet_filename: &str,
        create_clause: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::time::Instant;
        let category_start = Instant::now();
        
        let parquet_file = parquet_path.join(parquet_filename);
        if !parquet_file.exists() {
            info!("Skipping {} (file not found)", parquet_filename);
            return Ok(());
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
            100_000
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
        info!("✅ {} loaded successfully: {} total rows in {} batches ({:.2}s)", 
              label, total_rows, batch_num, category_duration.as_secs_f64());
        Ok(())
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
    
    fn load_relationships_from_parquet(&self, graph: &mut falkordb::SyncGraph, parquet_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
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
        
        for (filename, from_label, to_label, rel_type) in relationships {
            self.load_relationship_from_parquet(graph, parquet_path, filename, from_label, to_label, rel_type)?;
        }
        
        info!("Relationships loaded successfully");
        Ok(())
    }
    
    fn load_relationship_from_parquet(
        &self,
        graph: &mut falkordb::SyncGraph,
        parquet_path: &Path,
        parquet_filename: &str,
        from_label: &str,
        to_label: &str,
        rel_type: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::time::Instant;
        let rel_start = Instant::now();
        
        let parquet_file = parquet_path.join(parquet_filename);
        if !parquet_file.exists() {
            info!("Skipping {} (file not found)", parquet_filename);
            return Ok(());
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
        info!("✅ {} relationships loaded successfully: {} total relationships in {} batches ({:.2}s)", 
              rel_type, total_rels, batch_num, rel_duration.as_secs_f64());
        Ok(())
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
    
    fn load_csv_data(
        &self,
        graph: &mut falkordb::SyncGraph,
        csv_path: &Path,
        label: &str,
        filename: &str,
        create_clause: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let csv_file = csv_path.join(filename);
        if !csv_file.exists() {
            info!("Skipping {} (file not found)", filename);
            return Ok(());
        }
        
        let uri = Self::to_falkor_path(filename);
        info!("Loading {} from {} using URI: {}", label, csv_file.display(), uri);
        
        let query = format!(
            "LOAD CSV WITH HEADERS FROM '{}' AS row {}",
            uri, create_clause
        );
        
        info!("Executing query: {}", query);
        match graph.query(&query).with_timeout(300_000).execute() { // 5 minute timeout
            Ok(_) => {
                info!("{} loaded successfully", label);
                Ok(())
            }
            Err(e) => {
                error!("Failed to load {}.", label);
                error!("Query was: {}", query);
                error!("Error details: {:?}", e);
                Err(format!("Failed to load {}: {:?}", label, e).into())
            }
        }
    }
    
    fn load_relationships(&self, graph: &mut falkordb::SyncGraph, csv_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        info!("Loading relationships...");
        
        // Map of filename -> (from_label, to_label, rel_type)
        let relationships = vec![
            ("gitlabissue_to_gitlabuser_relationships.csv", "GitLabIssue", "GitLabUser", "AUTHORED_BY"),
            ("gitlabmergerequest_to_gitlabuser_relationships.csv", "GitLabMergeRequest", "GitLabUser", "AUTHORED_BY"),
            ("gitlabepic_to_gitlabuser_relationships.csv", "GitLabEpic", "GitLabUser", "AUTHORED_BY"),
            ("gitlabissue_to_gitlabproject_relationships.csv", "GitLabIssue", "GitLabProject", "BELONGS_TO_PROJECT"),
            ("gitlabmergerequest_to_gitlabproject_relationships.csv", "GitLabMergeRequest", "GitLabProject", "BELONGS_TO_PROJECT"),
            ("gitlabmilestone_to_gitlabproject_relationships.csv", "GitLabMilestone", "GitLabProject", "BELONGS_TO_PROJECT"),
            ("gitlabuser_to_gitlabproject_relationships.csv", "GitLabUser", "GitLabProject", "MEMBER_OF_PROJECT"),
            ("gitlabgroup_to_gitlabproject_relationships.csv", "GitLabGroup", "GitLabProject", "CONTAINS_PROJECT"),
            ("gitlabissue_to_gitlabmilestone_relationships.csv", "GitLabIssue", "GitLabMilestone", "IN_MILESTONE"),
            ("gitlabissue_to_gitlabepic_relationships.csv", "GitLabIssue", "GitLabEpic", "IN_EPIC"),
            ("gitlabmergerequest_to_gitlabissue_relationships.csv", "GitLabMergeRequest", "GitLabIssue", "CLOSES_ISSUE"),
            ("gitlabepic_to_gitlabgroup_relationships.csv", "GitLabEpic", "GitLabGroup", "BELONGS_TO_GROUP"),
            ("gitlabuser_to_gitlabgroup_relationships.csv", "GitLabUser", "GitLabGroup", "MEMBER_OF_GROUP"),
            ("gitlabissue_to_gitlabissue_relationships.csv", "GitLabIssue", "GitLabIssue", "RELATED_TO_ISSUE"),
            ("gitlabmergerequest_to_gitlabmergerequest_relationships.csv", "GitLabMergeRequest", "GitLabMergeRequest", "RELATED_TO_MERGE_REQUEST"),
        ];
        
        for (filename, from_label, to_label, rel_type) in relationships {
            self.load_relationship_from_csv(graph, csv_path, filename, from_label, to_label, rel_type)?;
        }
        
        info!("Relationships loaded successfully");
        Ok(())
    }
    
    fn load_relationship_from_csv(
        &self,
        graph: &mut falkordb::SyncGraph,
        csv_path: &Path,
        filename: &str,
        from_label: &str,
        to_label: &str,
        rel_type: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let csv_file = csv_path.join(filename);
        if !csv_file.exists() {
            info!("Skipping {} (file not found)", filename);
            return Ok(());
        }
        
        info!("Loading {} relationships from {}", rel_type, csv_file.display());
        
        let query = format!(
            "LOAD CSV WITH HEADERS FROM '{}' AS row \
             MATCH (from:{} {{id: toInteger(row.FROM)}}), (to:{} {{id: toInteger(row.TO)}}) \
             MERGE (from)-[:{}]->(to)",
            Self::to_falkor_path(filename),
            from_label,
            to_label,
            rel_type
        );
        
        match graph.query(&query).with_timeout(300_000).execute() { // 5 minute timeout
            Ok(_) => {
                info!("{} relationships loaded successfully", rel_type);
                Ok(())
            }
            Err(e) => {
                error!("Failed to load {} relationships: {}", rel_type, e);
                // Don't fail the entire import if one relationship type fails
                Ok(())
            }
        }
    }
    
    pub fn run_test_query(&self) -> Result<(), Box<dyn std::error::Error>> {
        let mut graph = self.client.select_graph(&self.graph_name);
        
        info!("Running performance test queries...");
        
        // Query 1: Count nodes by type
        println!("\n=== Node Counts ===");
        let count_queries = vec![
            ("Users", "MATCH (u:GitLabUser) RETURN count(u) as count"),
            ("Groups", "MATCH (g:GitLabGroup) RETURN count(g) as count"),
            ("Projects", "MATCH (p:GitLabProject) RETURN count(p) as count"),
            ("Issues", "MATCH (i:GitLabIssue) RETURN count(i) as count"),
            ("MergeRequests", "MATCH (m:GitLabMergeRequest) RETURN count(m) as count"),
            ("Epics", "MATCH (e:GitLabEpic) RETURN count(e) as count"),
            ("Milestones", "MATCH (ms:GitLabMilestone) RETURN count(ms) as count"),
        ];
        
        for (label, query) in count_queries {
            self.run_query(&mut graph, label, query)?;
        }
        
        // Query 2: Issues per project (top 10)
        println!("\n=== Issues Per Project (Top 10) ===");
        self.run_query(
            &mut graph,
            "Issues per project",
            "MATCH (i:GitLabIssue)-[r:BELONGS_TO_PROJECT]->(p:GitLabProject) WHERE ID(r) >= 0 \
             RETURN p.name, count(i) as issue_count \
             ORDER BY issue_count DESC LIMIT 10"
        )?;
        
        // Query 3: Most active users by authored issues
        println!("\n=== Most Active Users by Authored Issues ===");
        self.run_query(
            &mut graph,
            "Most active users",
            "MATCH (i:GitLabIssue)-[r:AUTHORED_BY]->(u:GitLabUser) WHERE ID(r) >= 0 \
             RETURN u.username, count(i) as issues_authored \
             ORDER BY issues_authored DESC LIMIT 10"
        )?;
        
        // Query 4: Assigned issues count
        // Note: Reference relationship explicitly to ensure all matches are counted (FalkorDB limitation)
        println!("\n=== Assigned Issues Count ===");
        self.run_query(
            &mut graph,
            "Assigned issues",
            "MATCH (i:GitLabIssue)-[r:ASSIGNED_TO]->(u:GitLabUser) \
             WHERE ID(r) >= 0 \
             RETURN count(i) as assigned_issues_count"
        )?;
        
        // Query 5: Merge requests closing issues
        // Note: Reference relationship explicitly to ensure all matches are counted (FalkorDB limitation)
        println!("\n=== Merge Requests Closing Issues ===");
        self.run_query(
            &mut graph,
            "MRs closing issues",
            "MATCH (mr:GitLabMergeRequest)-[r:CLOSES_ISSUE]->(i:GitLabIssue) \
             WHERE ID(r) >= 0 \
             RETURN count(mr) as mrs_closing_issues"
        )?;
        
        // Query 6: Issues in milestones (top 5)
        println!("\n=== Issues in Milestones (Top 5) ===");
        self.run_query(
            &mut graph,
            "Issues in milestones",
            "MATCH (i:GitLabIssue)-[r:IN_MILESTONE]->(m:GitLabMilestone) WHERE ID(r) >= 0 \
             RETURN m.title, count(i) as issues_in_milestone \
             ORDER BY issues_in_milestone DESC LIMIT 5"
        )?;
        
        // Query 7: Epic to issues relationship (top 5)
        println!("\n=== Epic to Issues Relationship (Top 5) ===");
        self.run_query(
            &mut graph,
            "Epic to issues",
            "MATCH (i:GitLabIssue)-[r:IN_EPIC]->(e:GitLabEpic) WHERE ID(r) >= 0 \
             RETURN e.title, count(i) as issues_in_epic \
             ORDER BY issues_in_epic DESC LIMIT 5"
        )?;
        
        // Query 8: Users with most projects
        println!("\n=== Users with Most Projects ===");
        self.run_query(
            &mut graph,
            "Users with most projects",
            "MATCH (u:GitLabUser)-[r:MEMBER_OF_PROJECT]->(p:GitLabProject) WHERE ID(r) >= 0 \
             RETURN u.username, count(p) as project_count \
             ORDER BY project_count DESC LIMIT 5"
        )?;
        
        // Query 9: Project -> Issue -> Assignee chain
        println!("\n=== Project -> Issue -> Assignee Chain ===");
        self.run_query(
            &mut graph,
            "Project-Issue-Assignee chain",
            "MATCH (p:GitLabProject)<-[r1:BELONGS_TO_PROJECT]-(i:GitLabIssue)-[r2:ASSIGNED_TO]->(u:GitLabUser) \
             WHERE ID(r1) >= 0 AND ID(r2) >= 0 \
             RETURN p.name, i.title, u.username LIMIT 10"
        )?;
        
        // Query 10: Relationship count by type
        // Note: Explicitly reference relationship to count all matches (FalkorDB limitation)
        println!("\n=== Relationship Counts by Type ===");
        self.run_query(
            &mut graph,
            "Relationship counts",
            "MATCH ()-[r]->() WHERE ID(r) >= 0 RETURN type(r) as rel_type, count(r) as count"
        )?;
        
        info!("All performance queries completed successfully!");
        Ok(())
    }
    
    fn run_query(
        &self,
        graph: &mut falkordb::SyncGraph,
        name: &str,
        query: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::time::Instant;
        
        let start = Instant::now();
        match graph.query(query).with_timeout(300_000).execute() { // 5 minute timeout
            Ok(mut result) => {
                let duration = start.elapsed();
                let mut row_count = 0;
                
                while let Some(row) = result.data.next() {
                    if row_count < 10 {  // Only print first 10 rows
                        println!("  {:?}", row);
                    }
                    row_count += 1;
                }
                
                if row_count > 10 {
                    println!("  ... and {} more rows", row_count - 10);
                }
                
                // Print runtime statistics
                println!("  ⏱️  Runtime: {:.2}ms | Rows: {}", duration.as_secs_f64() * 1000.0, row_count);
                println!("Query '{}' completed in {:?}, returned {} rows", name, duration, row_count);
                Ok(())
            }
            Err(e) => {
                let duration = start.elapsed();
                error!("Query '{}' failed after {:?}: {}", name, duration, e);
                error!("Query was: {}", query);
                Err(format!("Query '{}' failed: {:?}", name, e).into())
            }
        }
    }
}