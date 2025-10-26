use std::path::{Path, PathBuf};
use falkordb::{FalkorClientBuilder, FalkorConnectionInfo};
use tracing::{info, error};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use arrow_csv::WriterBuilder as CsvWriterBuilder;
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
        let node_queries = vec![
            ("Users", "gitlab_users.csv", 
                "CREATE (:GitLabUser {id: toInteger(row.id), username: row.username, name: row.name, email: row.email, created_at: row.created_at, is_admin: toInteger(row.is_admin), is_bot: toInteger(row.is_bot)})"),
            ("Groups", "gitlab_groups.csv",
                "CREATE (:GitLabGroup {id: toInteger(row.id), name: row.name, path: row.path, description: row.description, visibility: row.visibility, created_at: row.created_at, updated_at: row.updated_at, projects_count: toInteger(row.projects_count), members_count: toInteger(row.members_count)})"),
            ("Projects", "gitlab_projects.csv",
                "CREATE (:GitLabProject {id: toInteger(row.id), name: row.name, description: row.description, visibility: row.visibility, created_at: row.created_at, updated_at: row.updated_at, stars_count: toInteger(row.stars_count), forks_count: toInteger(row.forks_count), issues_count: toInteger(row.issues_count), merge_requests_count: toInteger(row.merge_requests_count)})"),
            ("Issues", "gitlab_issues.csv",
                "CREATE (:GitLabIssue {id: toInteger(row.id), iid: toInteger(row.iid), project_id: toInteger(row.project_id), author_id: toInteger(row.author_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at, labels: row.labels})"),
            ("MergeRequests", "gitlab_merge_requests.csv",
                "CREATE (:GitLabMergeRequest {id: toInteger(row.id), iid: toInteger(row.iid), project_id: toInteger(row.project_id), author_id: toInteger(row.author_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at, source_branch: row.source_branch, target_branch: row.target_branch, labels: row.labels, draft: toInteger(row.draft), changes_count: toInteger(row.changes_count), additions: toInteger(row.additions), deletions: toInteger(row.deletions), commits_count: toInteger(row.commits_count)})"),
            ("Epics", "gitlab_epics.csv",
                "CREATE (:GitLabEpic {id: toInteger(row.id), iid: toInteger(row.iid), group_id: toInteger(row.group_id), author_id: toInteger(row.author_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at, labels: row.labels})"),
            ("Milestones", "gitlab_milestones.csv",
                "CREATE (:GitLabMilestone {id: toInteger(row.id), project_id: toInteger(row.project_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at})"),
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
        for (label, filename, create_clause) in node_queries {
            self.load_parquet_as_csv(&mut graph, &parquet_path, label, filename, create_clause)?;
        }
        
        // Load Relationships
        self.load_relationships_from_parquet(&mut graph, &parquet_path)?;
        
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
        let parquet_file = parquet_path.join(parquet_filename);
        if !parquet_file.exists() {
            info!("Skipping {} (file not found)", parquet_filename);
            return Ok(());
        }
        
        info!("Processing {} in batches...", parquet_filename);
        
        // Open Parquet file and set up reader
        // Use smaller batch size to avoid Arrow i32 offset overflow on large string columns
        let file = File::open(&parquet_file).map_err(|e| {
            format!("Failed to open {}: {}", parquet_file.display(), e)
        })?;
        
        info!("Building Parquet reader for {}...", parquet_filename);
        let builder = ParquetRecordBatchReaderBuilder::try_new(file).map_err(|e| {
            format!("Failed to create Parquet reader for {}: {}", parquet_filename, e)
        })?;
        
        let metadata = builder.metadata();
        info!("Parquet file {} has {} row groups", parquet_filename, metadata.num_row_groups());
        
        let reader = builder.with_batch_size(100_000).build().map_err(|e| {
            format!("Failed to build Parquet reader for {}: {}", parquet_filename, e)
        })?;
        
        let mut total_rows = 0;
        let mut batch_num = 0;
        
        // Process each batch
        for batch_result in reader {
            info!("Reading batch {} from {}...", batch_num, parquet_filename);
            let batch = batch_result.map_err(|e| {
                format!("Failed to read batch {} from {}: {}", batch_num, parquet_filename, e)
            })?;
            let rows_in_batch = batch.num_rows();
            info!("Successfully read batch {} with {} rows from {}", batch_num, rows_in_batch, parquet_filename);
            
            // Create temporary CSV for this batch
            let csv_filename = format!("{}_batch_{}.csv", 
                parquet_filename.replace(".parquet", ""), 
                batch_num);
            let csv_file = parquet_path.join(&csv_filename);
            
            // Write this batch to CSV
            info!("Writing batch {} ({} rows) to CSV...", batch_num, rows_in_batch);
            let out_file = File::create(&csv_file)?;
            let mut csv_writer = CsvWriterBuilder::new()
                .with_header(true)
                .build(out_file);
            csv_writer.write(&batch)?;
            drop(csv_writer);
            
            // Load this batch into FalkorDB
            let uri = Self::to_falkor_path(&csv_filename);
            let query = format!(
                "LOAD CSV WITH HEADERS FROM '{}' AS row {}",
                uri, create_clause
            );
            
            info!("Loading batch {} into FalkorDB...", batch_num);
            match graph.query(&query).execute() {
                Ok(_) => {
                    total_rows += rows_in_batch;
                    info!("Batch {} loaded successfully ({} total rows so far)", batch_num, total_rows);
                }
                Err(e) => {
                    error!("Failed to load batch {}. Error: {:?}", batch_num, e);
                    let _ = std::fs::remove_file(&csv_file);
                    return Err(format!("Failed to load {} batch {}: {:?}", label, batch_num, e).into());
                }
            }
            
            // Clean up this batch's CSV
            std::fs::remove_file(&csv_file)?;
            batch_num += 1;
        }
        
        info!("{} loaded successfully: {} total rows in {} batches", label, total_rows, batch_num);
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
        let parquet_file = parquet_path.join(parquet_filename);
        if !parquet_file.exists() {
            info!("Skipping {} (file not found)", parquet_filename);
            return Ok(());
        }
        
        info!("Processing {} relationships in batches...", rel_type);
        
        // Open Parquet file and set up reader
        // Use smaller batch size to avoid Arrow i32 offset overflow
        let file = File::open(&parquet_file).map_err(|e| {
            format!("Failed to open relationship file {}: {}", parquet_file.display(), e)
        })?;
        
        info!("Building Parquet reader for {} relationships...", rel_type);
        let builder = ParquetRecordBatchReaderBuilder::try_new(file).map_err(|e| {
            format!("Failed to create Parquet reader for {} relationships: {}", rel_type, e)
        })?;
        
        let metadata = builder.metadata();
        info!("Relationship file {} has {} row groups", parquet_filename, metadata.num_row_groups());
        
        let reader = builder.with_batch_size(500_000).build().map_err(|e| {
            format!("Failed to build Parquet reader for {} relationships: {}", rel_type, e)
        })?;
        
        let mut total_rels = 0;
        let mut batch_num = 0;
        
        // Process each batch
        for batch_result in reader {
            info!("Reading relationship batch {} from {}...", batch_num, parquet_filename);
            let batch = batch_result.map_err(|e| {
                format!("Failed to read relationship batch {} from {}: {}", batch_num, parquet_filename, e)
            })?;
            info!("Successfully read relationship batch {} with {} rows", batch_num, batch.num_rows());
            let rows_in_batch = batch.num_rows();
            
            // Create temporary CSV for this batch
            let csv_filename = format!("{}_batch_{}.csv", 
                parquet_filename.replace(".parquet", ""), 
                batch_num);
            let csv_file = parquet_path.join(&csv_filename);
            
            // Write this batch to CSV
            info!("Writing relationship batch {} ({} rows) to CSV...", batch_num, rows_in_batch);
            let out_file = File::create(&csv_file)?;
            let mut csv_writer = CsvWriterBuilder::new()
                .with_header(true)
                .build(out_file);
            csv_writer.write(&batch)?;
            drop(csv_writer);
            
            // Load this batch into FalkorDB
            let uri = Self::to_falkor_path(&csv_filename);
            let query = format!(
                "LOAD CSV WITH HEADERS FROM '{}' AS row \
                 MATCH (from:{} {{id: toInteger(row.FROM)}}), (to:{} {{id: toInteger(row.TO)}}) \
                 CREATE (from)-[:{}]->(to)",
                uri,
                from_label,
                to_label,
                rel_type
            );
            
            info!("Loading {} relationship batch {}...", rel_type, batch_num);
            match graph.query(&query).execute() {
                Ok(_) => {
                    total_rels += rows_in_batch;
                    info!("Batch {} loaded successfully ({} total relationships so far)", batch_num, total_rels);
                }
                Err(e) => {
                    error!("Failed to load {} relationships batch {}: {}", rel_type, batch_num, e);
                    let _ = std::fs::remove_file(&csv_file);
                    // Continue with other batches even if this one fails
                }
            }
            
            // Clean up this batch's CSV
            std::fs::remove_file(&csv_file)?;
            batch_num += 1;
        }
        
        info!("{} relationships loaded successfully: {} total relationships in {} batches", 
              rel_type, total_rels, batch_num);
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
        match graph.query(&query).execute() {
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
             CREATE (from)-[:{}]->(to)",
            Self::to_falkor_path(filename),
            from_label,
            to_label,
            rel_type
        );
        
        match graph.query(&query).execute() {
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
            "MATCH (i:GitLabIssue)-[:BELONGS_TO_PROJECT]->(p:GitLabProject) \
             RETURN p.name, count(i) as issue_count \
             ORDER BY issue_count DESC LIMIT 10"
        )?;
        
        // Query 3: Most active users by authored issues
        println!("\n=== Most Active Users by Authored Issues ===");
        self.run_query(
            &mut graph,
            "Most active users",
            "MATCH (i:GitLabIssue)-[:AUTHORED_BY]->(u:GitLabUser) \
             RETURN u.username, count(i) as issues_authored \
             ORDER BY issues_authored DESC LIMIT 10"
        )?;
        
        // Query 4: Assigned issues count
        println!("\n=== Assigned Issues Count ===");
        self.run_query(
            &mut graph,
            "Assigned issues",
            "MATCH (i:GitLabIssue)-[:ASSIGNED_TO]->(u:GitLabUser) \
             RETURN count(i) as assigned_issues_count"
        )?;
        
        // Query 5: Merge requests closing issues
        println!("\n=== Merge Requests Closing Issues ===");
        self.run_query(
            &mut graph,
            "MRs closing issues",
            "MATCH (mr:GitLabMergeRequest)-[:CLOSES_ISSUE]->(i:GitLabIssue) \
             RETURN count(mr) as mrs_closing_issues"
        )?;
        
        // Query 6: Issues in milestones (top 5)
        println!("\n=== Issues in Milestones (Top 5) ===");
        self.run_query(
            &mut graph,
            "Issues in milestones",
            "MATCH (i:GitLabIssue)-[:IN_MILESTONE]->(m:GitLabMilestone) \
             RETURN m.title, count(i) as issues_in_milestone \
             ORDER BY issues_in_milestone DESC LIMIT 5"
        )?;
        
        // Query 7: Epic to issues relationship (top 5)
        println!("\n=== Epic to Issues Relationship (Top 5) ===");
        self.run_query(
            &mut graph,
            "Epic to issues",
            "MATCH (i:GitLabIssue)-[:IN_EPIC]->(e:GitLabEpic) \
             RETURN e.title, count(i) as issues_in_epic \
             ORDER BY issues_in_epic DESC LIMIT 5"
        )?;
        
        // Query 8: Users with most projects
        println!("\n=== Users with Most Projects ===");
        self.run_query(
            &mut graph,
            "Users with most projects",
            "MATCH (u:GitLabUser)-[:MEMBER_OF_PROJECT]->(p:GitLabProject) \
             RETURN u.username, count(p) as project_count \
             ORDER BY project_count DESC LIMIT 5"
        )?;
        
        // Query 9: Project -> Issue -> Assignee chain
        println!("\n=== Project -> Issue -> Assignee Chain ===");
        self.run_query(
            &mut graph,
            "Project-Issue-Assignee chain",
            "MATCH (p:GitLabProject)<-[:BELONGS_TO_PROJECT]-(i:GitLabIssue)-[:ASSIGNED_TO]->(u:GitLabUser) \
             RETURN p.name, i.title, u.username LIMIT 10"
        )?;
        
        // Query 10: Relationship count by type
        println!("\n=== Relationship Counts by Type ===");
        self.run_query(
            &mut graph,
            "Relationship counts",
            "MATCH ()-[r]->() RETURN type(r) as rel_type, count(r) as count"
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
        match graph.query(query).execute() {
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