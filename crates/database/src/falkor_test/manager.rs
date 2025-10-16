use std::path::Path;
use falkordb::{FalkorClientBuilder, FalkorConnectionInfo};
use tracing::{info, error};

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
        
        // Load AUTHORED_BY relationships for issues
        self.load_relationship_from_csv(
            graph,
            csv_path,
            "gitlab_issues_gitlab_users_AUTHORED_BY.csv",
            "GitLabIssue",
            "GitLabUser",
            "AUTHORED_BY"
        )?;
        
        // Load AUTHORED_BY relationships for merge requests
        self.load_relationship_from_csv(
            graph,
            csv_path,
            "gitlab_merge_requests_gitlab_users_AUTHORED_BY.csv",
            "GitLabMergeRequest",
            "GitLabUser",
            "AUTHORED_BY"
        )?;
        
        // Load BELONGS_TO_PROJECT relationships for issues
        self.load_relationship_from_csv(
            graph,
            csv_path,
            "gitlab_issues_gitlab_projects_BELONGS_TO_PROJECT.csv",
            "GitLabIssue",
            "GitLabProject",
            "BELONGS_TO_PROJECT"
        )?;
        
        // Load BELONGS_TO_PROJECT relationships for merge requests
        self.load_relationship_from_csv(
            graph,
            csv_path,
            "gitlab_merge_requests_gitlab_projects_BELONGS_TO_PROJECT.csv",
            "GitLabMergeRequest",
            "GitLabProject",
            "BELONGS_TO_PROJECT"
        )?;
        
        // Load MEMBER_OF_PROJECT relationships
        self.load_relationship_from_csv(
            graph,
            csv_path,
            "gitlab_users_gitlab_projects_MEMBER_OF_PROJECT.csv",
            "GitLabUser",
            "GitLabProject",
            "MEMBER_OF_PROJECT"
        )?;
        
        // Load CONTAINS_PROJECT relationships
        self.load_relationship_from_csv(
            graph,
            csv_path,
            "gitlab_groups_gitlab_projects_CONTAINS_PROJECT.csv",
            "GitLabGroup",
            "GitLabProject",
            "CONTAINS_PROJECT"
        )?;
        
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
             MATCH (from:{} {{id: toInteger(row.from_id)}}), (to:{} {{id: toInteger(row.to_id)}}) \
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
        
        info!("Running test queries...");
        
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
            match graph.query(query).execute() {
                Ok(mut result) => {
                    if let Some(row) = result.data.next() {
                        println!("{}: {:?}", label, row);
                    }
                }
                Err(e) => {
                    error!("Failed to count {}: {}", label, e);
                }
            }
        }
        
        // Query 2: Sample query - get projects with their authors
        println!("\n=== Sample Projects ===");
        let sample_query = "MATCH (p:GitLabProject) RETURN p.name, p.visibility LIMIT 5";
        match graph.query(sample_query).execute() {
            Ok(mut result) => {
                while let Some(row) = result.data.next() {
                    println!("{:?}", row);
                }
            }
            Err(e) => {
                error!("Failed to run sample query: {}", e);
            }
        }
        
        // Query 3: Relationship count
        println!("\n=== Relationship Counts ===");
        let rel_query = "MATCH ()-[r]->() RETURN type(r) as rel_type, count(r) as count";
        match graph.query(rel_query).execute() {
            Ok(mut result) => {
                while let Some(row) = result.data.next() {
                    println!("{:?}", row);
                }
            }
            Err(e) => {
                error!("Failed to count relationships: {}", e);
            }
        }
        
        // Query 4: Complex query - Users and their projects
        println!("\n=== Users with Most Projects ===");
        let complex_query = "MATCH (u:GitLabUser)-[:MEMBER_OF_PROJECT]->(p:GitLabProject) \
                             RETURN u.username, count(p) as project_count \
                             ORDER BY project_count DESC LIMIT 5";
        match graph.query(complex_query).execute() {
            Ok(mut result) => {
                while let Some(row) = result.data.next() {
                    println!("{:?}", row);
                }
            }
            Err(e) => {
                error!("Failed to run complex query: {}", e);
            }
        }
        
        Ok(())
    }
}