use std::path::Path;
use tracing::{info, error};

/// Trait for graph database operations
pub trait GraphDatabaseManager {
    /// Create schema (indexes, constraints, etc.)
    fn create_schema(&self) -> Result<(), Box<dyn std::error::Error>>;
    
    /// Load data from CSV files
    fn load_data_from_csv(&self, csv_dir: &str) -> Result<(), Box<dyn std::error::Error>>;
    
    /// Run test queries to verify the data
    fn run_test_query(&self) -> Result<(), Box<dyn std::error::Error>>;
}

/// FalkorDB implementation
pub struct FalkorManager {
    client: falkordb::FalkorSyncClient,
    graph_name: String,
}

impl FalkorManager {
    pub fn new(connection_url: &str, graph_name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let connection_info: falkordb::FalkorConnectionInfo = connection_url.try_into()?;
        let client = falkordb::FalkorClientBuilder::new()
            .with_connection_info(connection_info)
            .build()?;
        
        Ok(Self {
            client,
            graph_name: graph_name.to_string(),
        })
    }
    
    fn to_falkor_path(filename: &str) -> String {
        format!("file://{}", filename)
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
                Ok(())
            }
        }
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
                    if row_count < 10 {
                        println!("  {:?}", row);
                    }
                    row_count += 1;
                }
                
                if row_count > 10 {
                    println!("  ... and {} more rows", row_count - 10);
                }
                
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

impl GraphDatabaseManager for FalkorManager {
    fn create_schema(&self) -> Result<(), Box<dyn std::error::Error>> {
        let mut graph = self.client.select_graph(&self.graph_name);
        
        info!("Creating indexes...");
        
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
                    info!("Index creation skipped (may already exist): {} - {}", query, e);
                }
            }
        }
        
        Ok(())
    }
    
    fn load_data_from_csv(&self, csv_dir: &str) -> Result<(), Box<dyn std::error::Error>> {
        let mut graph = self.client.select_graph(&self.graph_name);
        
        let csv_path = if std::path::Path::new(csv_dir).is_absolute() {
            std::path::PathBuf::from(csv_dir)
        } else {
            std::env::current_dir()?.join(csv_dir)
        };
        
        if !csv_path.exists() {
            return Err(format!("CSV directory does not exist: {}", csv_path.display()).into());
        }
        
        info!("Loading data from: {}", csv_path.display());
        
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
        
        for (label, filename, create_clause) in node_queries {
            self.load_csv_data(&mut graph, &csv_path, label, filename, create_clause)?;
        }
        
        self.load_relationships(&mut graph, &csv_path)?;
        
        Ok(())
    }
    
    fn run_test_query(&self) -> Result<(), Box<dyn std::error::Error>> {
        let mut graph = self.client.select_graph(&self.graph_name);
        
        info!("Running performance test queries...");
        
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
        
        println!("\n=== Issues Per Project (Top 10) ===");
        self.run_query(
            &mut graph,
            "Issues per project",
            "MATCH (i:GitLabIssue)-[:BELONGS_TO_PROJECT]->(p:GitLabProject) \
             RETURN p.name, count(i) as issue_count \
             ORDER BY issue_count DESC LIMIT 10"
        )?;
        
        println!("\n=== Most Active Users by Authored Issues ===");
        self.run_query(
            &mut graph,
            "Most active users",
            "MATCH (i:GitLabIssue)-[:AUTHORED_BY]->(u:GitLabUser) \
             RETURN u.username, count(i) as issues_authored \
             ORDER BY issues_authored DESC LIMIT 10"
        )?;
        
        info!("All performance queries completed successfully!");
        Ok(())
    }
}

/// Memgraph implementation
pub struct MemgraphManager {
    client: rsmgclient::MgClient,
    _connection_string: String,
}

impl MemgraphManager {
    pub fn new(connection_url: &str) -> Result<Self, Box<dyn std::error::Error>> {
        // Parse connection URL (e.g., "memgraph://127.0.0.1:7687")
        let url = connection_url.strip_prefix("memgraph://")
            .ok_or("Invalid Memgraph URL format, expected memgraph://host:port")?;
        
        let parts: Vec<&str> = url.split(':').collect();
        let host = parts.get(0).ok_or("Missing host")?;
        let port: u16 = parts.get(1)
            .and_then(|p| p.parse().ok())
            .unwrap_or(7687);
        
        info!("Connecting to Memgraph at {}:{}", host, port);
        
        let mut client = rsmgclient::MgClient::new();
        client.connect(Some(host), Some(port), None)?;
        
        Ok(Self {
            client,
            _connection_string: connection_url.to_string(),
        })
    }
    
    fn execute_query(&mut self, query: &str) -> Result<(), Box<dyn std::error::Error>> {
        self.client.execute_without_results(query)?;
        Ok(())
    }
    
    fn load_csv_data(
        &mut self,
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
        
        // Memgraph requires absolute paths
        let absolute_path = dunce::canonicalize(&csv_file)?;
        info!("Loading {} from {}", label, absolute_path.display());
        
        let query = format!(
            "LOAD CSV FROM '{}' WITH HEADER AS row {}",
            absolute_path.display(),
            create_clause
        );
        
        info!("Executing query: {}", query);
        match self.execute_query(&query) {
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
    
    fn load_relationships(&mut self, csv_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        info!("Loading relationships...");
        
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
            self.load_relationship_from_csv(csv_path, filename, from_label, to_label, rel_type)?;
        }
        
        info!("Relationships loaded successfully");
        Ok(())
    }
    
    fn load_relationship_from_csv(
        &mut self,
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
        
        let absolute_path = dunce::canonicalize(&csv_file)?;
        info!("Loading {} relationships from {}", rel_type, absolute_path.display());
        
        // Memgraph syntax using ToInteger for type conversion
        let query = format!(
            "LOAD CSV FROM '{}' WITH HEADER AS row \
             MATCH (from:{} {{id: ToInteger(row.FROM)}}), (to:{} {{id: ToInteger(row.TO)}}) \
             CREATE (from)-[:{}]->(to)",
            absolute_path.display(),
            from_label,
            to_label,
            rel_type
        );
        
        match self.execute_query(&query) {
            Ok(_) => {
                info!("{} relationships loaded successfully", rel_type);
                Ok(())
            }
            Err(e) => {
                error!("Failed to load {} relationships: {}", rel_type, e);
                Ok(())
            }
        }
    }
    
    fn run_query_with_results(
        &mut self,
        name: &str,
        query: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::time::Instant;
        
        let start = Instant::now();
        match self.client.execute(query, None) {
            Ok(columns) => {
                let duration = start.elapsed();
                let mut row_count = 0;
                
                while let Some(record) = self.client.fetchone()? {
                    if row_count < 10 {
                        print!("  ");
                        for i in 0..columns.len() {
                            if let Some(value) = record.get_value(i) {
                                print!("{}: {:?} ", columns[i], value);
                            }
                        }
                        println!();
                    }
                    row_count += 1;
                }
                
                if row_count > 10 {
                    println!("  ... and {} more rows", row_count - 10);
                }
                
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

impl GraphDatabaseManager for MemgraphManager {
    fn create_schema(&self) -> Result<(), Box<dyn std::error::Error>> {
        info!("Creating indexes for Memgraph...");
        
        // Memgraph uses different syntax for creating indexes
        let index_queries = vec![
            "CREATE INDEX ON :GitLabUser(id)",
            "CREATE INDEX ON :GitLabGroup(id)",
            "CREATE INDEX ON :GitLabProject(id)",
            "CREATE INDEX ON :GitLabIssue(id)",
            "CREATE INDEX ON :GitLabMergeRequest(id)",
            "CREATE INDEX ON :GitLabEpic(id)",
            "CREATE INDEX ON :GitLabMilestone(id)",
        ];
        
        // We need to make self mutable, so we'll clone the client
        // This is a workaround for the trait design
        let mut temp_client = rsmgclient::MgClient::new();
        if let Ok(host_port) = self._connection_string.strip_prefix("memgraph://")
            .ok_or("Invalid format") {
            let parts: Vec<&str> = host_port.split(':').collect();
            let host = parts.get(0).unwrap_or(&"127.0.0.1");
            let port: u16 = parts.get(1).and_then(|p| p.parse().ok()).unwrap_or(7687);
            temp_client.connect(Some(host), Some(port), None)?;
        }
        
        for query in index_queries {
            match temp_client.execute_without_results(query) {
                Ok(_) => info!("Created index: {}", query),
                Err(e) => {
                    info!("Index creation skipped (may already exist): {} - {}", query, e);
                }
            }
        }
        
        Ok(())
    }
    
    fn load_data_from_csv(&self, csv_dir: &str) -> Result<(), Box<dyn std::error::Error>> {
        // Create a mutable copy of the client for loading data
        let mut manager = MemgraphManager::new(&self._connection_string)?;
        
        let csv_path = if std::path::Path::new(csv_dir).is_absolute() {
            std::path::PathBuf::from(csv_dir)
        } else {
            std::env::current_dir()?.join(csv_dir)
        };
        
        if !csv_path.exists() {
            return Err(format!("CSV directory does not exist: {}", csv_path.display()).into());
        }
        
        info!("Loading data from: {}", csv_path.display());
        
        // Memgraph uses ToInteger instead of toInteger
        let node_queries = vec![
            ("Users", "gitlab_users.csv", 
                "CREATE (:GitLabUser {id: ToInteger(row.id), username: row.username, name: row.name, email: row.email, created_at: row.created_at, is_admin: ToInteger(row.is_admin), is_bot: ToInteger(row.is_bot)})"),
            ("Groups", "gitlab_groups.csv",
                "CREATE (:GitLabGroup {id: ToInteger(row.id), name: row.name, path: row.path, description: row.description, visibility: row.visibility, created_at: row.created_at, updated_at: row.updated_at, projects_count: ToInteger(row.projects_count), members_count: ToInteger(row.members_count)})"),
            ("Projects", "gitlab_projects.csv",
                "CREATE (:GitLabProject {id: ToInteger(row.id), name: row.name, description: row.description, visibility: row.visibility, created_at: row.created_at, updated_at: row.updated_at, stars_count: ToInteger(row.stars_count), forks_count: ToInteger(row.forks_count), issues_count: ToInteger(row.issues_count), merge_requests_count: ToInteger(row.merge_requests_count)})"),
            ("Issues", "gitlab_issues.csv",
                "CREATE (:GitLabIssue {id: ToInteger(row.id), iid: ToInteger(row.iid), project_id: ToInteger(row.project_id), author_id: ToInteger(row.author_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at, labels: row.labels})"),
            ("MergeRequests", "gitlab_merge_requests.csv",
                "CREATE (:GitLabMergeRequest {id: ToInteger(row.id), iid: ToInteger(row.iid), project_id: ToInteger(row.project_id), author_id: ToInteger(row.author_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at, source_branch: row.source_branch, target_branch: row.target_branch, labels: row.labels, draft: ToInteger(row.draft), changes_count: ToInteger(row.changes_count), additions: ToInteger(row.additions), deletions: ToInteger(row.deletions), commits_count: ToInteger(row.commits_count)})"),
            ("Epics", "gitlab_epics.csv",
                "CREATE (:GitLabEpic {id: ToInteger(row.id), iid: ToInteger(row.iid), group_id: ToInteger(row.group_id), author_id: ToInteger(row.author_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at, labels: row.labels})"),
            ("Milestones", "gitlab_milestones.csv",
                "CREATE (:GitLabMilestone {id: ToInteger(row.id), project_id: ToInteger(row.project_id), title: row.title, description: row.description, state: row.state, created_at: row.created_at, updated_at: row.updated_at})"),
        ];
        
        for (label, filename, create_clause) in node_queries {
            manager.load_csv_data(&csv_path, label, filename, create_clause)?;
        }
        
        manager.load_relationships(&csv_path)?;
        
        Ok(())
    }
    
    fn run_test_query(&self) -> Result<(), Box<dyn std::error::Error>> {
        let mut manager = MemgraphManager::new(&self._connection_string)?;
        
        info!("Running performance test queries...");
        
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
            manager.run_query_with_results(label, query)?;
        }
        
        println!("\n=== Issues Per Project (Top 10) ===");
        manager.run_query_with_results(
            "Issues per project",
            "MATCH (i:GitLabIssue)-[:BELONGS_TO_PROJECT]->(p:GitLabProject) \
             RETURN p.name, count(i) as issue_count \
             ORDER BY issue_count DESC LIMIT 10"
        )?;
        
        println!("\n=== Most Active Users by Authored Issues ===");
        manager.run_query_with_results(
            "Most active users",
            "MATCH (i:GitLabIssue)-[:AUTHORED_BY]->(u:GitLabUser) \
             RETURN u.username, count(i) as issues_authored \
             ORDER BY issues_authored DESC LIMIT 10"
        )?;
        
        info!("All performance queries completed successfully!");
        Ok(())
    }
}

