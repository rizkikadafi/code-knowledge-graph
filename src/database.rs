use kuzu::{Connection, Database, SystemConfig};
use std::path::Path;
use thiserror::Error;
use tracing::{debug, info};

#[derive(Error, Debug)]
pub enum DatabaseError {
    #[error("Kuzu error: {0}")]
    Kuzu(#[from] kuzu::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Failed to execute query: {query}. Error: {error}")]
    QueryExecutionError {
        query: String,
        error: kuzu::Error,
    },
    #[error("Failed to check existing schema state: {0}")]
    SchemaCheckFailed(kuzu::Error),
}

pub type DbResult<T> = Result<T, DatabaseError>;

pub struct KuzuDatabaseManager<'db> {
    conn: Connection<'db>,
}

impl<'db> KuzuDatabaseManager<'db> {
    pub fn new(db: &'db Database) -> DbResult<Self> {
        info!("Creating new Kuzu connection...");
        let conn = Connection::new(db)?;
        info!("Kuzu connection created successfully.");
        Ok(Self { conn })
    }

    /// Checks if the schema (specifically key tables) already exists.
    fn schema_exists(&self) -> Result<bool, kuzu::Error> {
        let required_tables = vec![
            "User", "Group", "Project", "Issue", "MergeRequest", 
            "Epic", "Milestone", "Label", "BELONGS_TO_GROUP"
        ];
        
        let mut result = self.conn.query("CALL SHOW_TABLES() RETURN *")?;
        let mut found_tables = Vec::new();
        
        while let Some(row) = result.next() {
            if let Some(name_val) = row.get(1) {  // Index 1 contains the table name
                if let kuzu::Value::String(table_name) = name_val {
                    info!("Found table: {}", table_name);
                    found_tables.push(table_name.to_string());
                }
            }
        }
        
        // Check if all required tables exist
        for table in &required_tables {
            if !found_tables.iter().any(|found| found.eq_ignore_ascii_case(table)) {
                info!("Missing required table: {}", table);
                return Ok(false); // At least one required table is missing
            }
        }
        
        info!("All required tables exist");
        Ok(true) // All required tables found
    }

    /// Creates the Kuzu schema only if it doesn't already exist.
    pub fn create_schema_if_not_exists(&self) -> DbResult<()> {
        info!("Checking if Kuzu schema exists...");
        match self.schema_exists() {
            Ok(true) => {
                info!("Schema already exists, skipping creation.");
                return Ok(());
            }
            Ok(false) => {
                info!("Schema does not exist or is incomplete, proceeding with creation.");
                // Continue to execute creation queries
            }
            Err(e) => {
                 info!("Error checking schema existence: {}", e);
                 // Return a specific error if the check fails
                 return Err(DatabaseError::SchemaCheckFailed(e));
            }
        }

        info!("Executing schema creation queries...");
        let schema_queries = vec![
             // --- Node Tables ---
            "CREATE NODE TABLE IF NOT EXISTS User(gid STRING, username STRING, name STRING, state STRING, avatar_url STRING, web_url STRING, PRIMARY KEY (gid))",
            "CREATE NODE TABLE IF NOT EXISTS `Group`(gid STRING, name STRING, full_path STRING, description STRING, created_at STRING, PRIMARY KEY (gid))", // Escaped Group
            "CREATE NODE TABLE IF NOT EXISTS Project(gid STRING, name STRING, full_path STRING, description STRING, web_url STRING, created_at STRING, PRIMARY KEY (gid))",
            "CREATE NODE TABLE IF NOT EXISTS Issue(gid STRING, iid STRING, title STRING, description STRING, state STRING, confidential BOOL, created_at STRING, updated_at STRING, closed_at STRING, web_url STRING, full_path STRING, PRIMARY KEY (gid))",
            "CREATE NODE TABLE IF NOT EXISTS MergeRequest(gid STRING, iid STRING, title STRING, description STRING, draft BOOL, created_at STRING, updated_at STRING, merged_at STRING, closed_at STRING, source_branch STRING, target_branch STRING, diff_head_sha STRING, diff_base_sha STRING, diff_start_sha STRING, web_url STRING, full_path STRING, PRIMARY KEY (gid))",
            "CREATE NODE TABLE IF NOT EXISTS Epic(gid STRING, iid STRING, title STRING, description STRING, state STRING, created_at STRING, updated_at STRING, closed_at STRING, web_url STRING, has_parent BOOL, full_path STRING, PRIMARY KEY (gid))",
            "CREATE NODE TABLE IF NOT EXISTS Milestone(gid STRING, iid STRING, title STRING, description STRING, state STRING, created_at STRING, updated_at STRING, due_date STRING, start_date STRING, web_url STRING, expired BOOL, PRIMARY KEY (gid))",
            "CREATE NODE TABLE IF NOT EXISTS Label(gid STRING, title STRING, color STRING, description STRING, PRIMARY KEY (gid))",

            // --- Relationship Tables ---
            "CREATE REL TABLE IF NOT EXISTS AUTHORED_ISSUE(FROM User TO Issue)",
            "CREATE REL TABLE IF NOT EXISTS AUTHORED_MR(FROM User TO MergeRequest)",
            "CREATE REL TABLE IF NOT EXISTS AUTHORED_EPIC(FROM User TO Epic)",
            "CREATE REL TABLE IF NOT EXISTS ASSIGNED_ISSUE(FROM User TO Issue)",
            "CREATE REL TABLE IF NOT EXISTS ASSIGNED_MR(FROM User TO MergeRequest)",
            "CREATE REL TABLE IF NOT EXISTS REVIEWER_MR(FROM User TO MergeRequest)",
            "CREATE REL TABLE IF NOT EXISTS PART_OF_EPIC(FROM Issue TO Epic)",
            "CREATE REL TABLE IF NOT EXISTS PARENT_OF_EPIC(FROM Epic TO Epic)",
            "CREATE REL TABLE IF NOT EXISTS BELONGS_TO_PROJECT(FROM Issue TO Project, FROM MergeRequest TO Project)",
            "CREATE REL TABLE IF NOT EXISTS BELONGS_TO_GROUP(FROM Project TO `Group`, FROM Epic TO `Group`, FROM `Group` TO `Group`)",
            "CREATE REL TABLE IF NOT EXISTS PART_OF_MILESTONE_ISSUE(FROM Issue TO Milestone)",
            "CREATE REL TABLE IF NOT EXISTS PART_OF_MILESTONE_MR(FROM MergeRequest TO Milestone)",
            "CREATE REL TABLE IF NOT EXISTS HAS_LABEL_ISSUE(FROM Issue TO Label)",
            "CREATE REL TABLE IF NOT EXISTS HAS_LABEL_MR(FROM MergeRequest TO Label)",
            "CREATE REL TABLE IF NOT EXISTS HAS_LABEL_EPIC(FROM Epic TO Label)",
            "CREATE REL TABLE IF NOT EXISTS CLOSES_MR_ISSUE(FROM MergeRequest TO Issue)",
            "CREATE REL TABLE IF NOT EXISTS ISSUE_RELATED_TO_MR(FROM Issue TO MergeRequest)",
            "CREATE REL TABLE IF NOT EXISTS BLOCKS_EPIC(FROM Epic TO Epic)",
            "CREATE REL TABLE IF NOT EXISTS BLOCKED_BY_EPIC(FROM Epic TO Epic)",
            "CREATE REL TABLE IF NOT EXISTS RELATED_ISSUE(FROM Issue TO Issue, link_type STRING, link_created_at STRING, link_updated_at STRING)",
            "CREATE REL TABLE IF NOT EXISTS BLOCKS_ISSUE(FROM Issue TO Issue, link_type STRING, link_created_at STRING, link_updated_at STRING)",
            "CREATE REL TABLE IF NOT EXISTS BLOCKED_BY_ISSUE(FROM Issue TO Issue, link_type STRING, link_created_at STRING, link_updated_at STRING)",
        ];

        for query in schema_queries {
            info!("Executing schema query: {}", query);
            self.conn.query(query).map_err(|e| {
                info!("Schema query failed: {}. Error: {}", query, e);
                // If any create query fails, return the error immediately
                DatabaseError::QueryExecutionError { query: query.to_string(), error: e }
            })?;
        }
        info!("Schema creation queries executed successfully.");
        Ok(())
    }

    /// Imports data from the previously generated CSV files into the Kuzu database.
    pub fn import_from_csvs(&self, csv_dir: &str) -> DbResult<()> {
        info!("Starting CSV import from directory: {}", csv_dir);
        let csv_path = Path::new(csv_dir);

        // Check if the CSV directory exists
        if !csv_path.exists() {
            return Err(DatabaseError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("CSV directory not found: {}", csv_dir),
            )));
        }
        info!("Found CSV directory at: {:?}", csv_path);

        // --- Node Imports ---
        let node_imports = vec![
            ("User", "nodes_user.csv"),
            ("`Group`", "nodes_group.csv"), // Escaped
            ("Project", "nodes_project.csv"),
            ("Issue", "nodes_issue.csv"),
            ("MergeRequest", "nodes_mr.csv"),
            ("Epic", "nodes_epic.csv"),
            ("Milestone", "nodes_milestone.csv"),
            ("Label", "nodes_label.csv"),
        ];

        for (table_name, file_name) in node_imports {
            let file_path = csv_path.join(file_name);
            if !file_path.exists() {
                info!("Skipping node import for non-existent file: {:?}", file_path);
                continue;
            }
            
            // Use absolute path to avoid working directory issues
            let absolute_path = match file_path.canonicalize() {
                Ok(path) => path,
                Err(e) => {
                    info!("Error getting absolute path for {:?}: {}", file_path, e);
                    return Err(DatabaseError::Io(e));
                }
            };
            
            let file_path_str = absolute_path.to_string_lossy().to_string();
            let query = format!("COPY {} FROM \'{}\' (HEADER=true)", table_name, file_path_str);
            info!("Executing node import query: {}", query);
            self.conn.query(&query).map_err(|e| {
                info!("Node import query failed: {}. Error: {}", query, e);
                DatabaseError::QueryExecutionError { query, error: e }
            })?;

        }
        info!("Node imports finished.");

        // --- Special Tables (Multiple FROM-TO pairs) ---
        // For tables with multiple FROM-TO pairs, we need to specify which pair we're importing data for
        let multi_pair_imports = vec![
            // (table_name, file_name, from_table, to_table)
            ("BELONGS_TO_GROUP", "rels_belongs_to_group.csv", "Project", "`Group`"),
            ("BELONGS_TO_PROJECT", "rels_belongs_to_project.csv", "Issue", "Project"),
        ];
        
        for (table_name, file_name, from_table, to_table) in multi_pair_imports {
            let file_path = csv_path.join(file_name);
            if !file_path.exists() {
                info!("Skipping multi-pair import for non-existent file: {:?}", file_path);
                continue;
            }
            
            let absolute_path = match file_path.canonicalize() {
                Ok(path) => path,
                Err(e) => {
                    info!("Error getting absolute path for {:?}: {}", file_path, e);
                    return Err(DatabaseError::Io(e));
                }
            };
            
            let file_path_str = absolute_path.to_string_lossy().to_string();
            // Format with FROM and TO parameters for multi-pair rel tables
            let query = format!(
                "COPY {} FROM '{}' (HEADER=true, from='{}', to='{}')", 
                table_name, file_path_str, from_table, to_table
            );
            info!("Executing multi-pair import query: {}", query);
            match self.conn.query(&query) {
                Ok(_) => info!("Multi-pair import successful for {}", table_name),
                Err(e) => {
                    // If first attempt fails, try alternative pairs or log warning
                    info!("First multi-pair import failed: {}. Error: {}", query, e);
                    
                    if table_name == "BELONGS_TO_GROUP" {
                        // Try alternative FROM-TO pairs for BELONGS_TO_GROUP
                        let alternative_pairs = vec![
                            ("Epic", "`Group`"),
                            ("`Group`", "`Group`")
                        ];
                        
                        // Find which pair works with the data
                        for (alt_from, alt_to) in alternative_pairs {
                            let alt_query = format!(
                                "COPY {} FROM '{}' (HEADER=true, from='{}', to='{}')",
                                table_name, file_path_str, alt_from, alt_to
                            );
                            info!("Trying alternative FROM-TO pair: {}", alt_query);
                            match self.conn.query(&alt_query) {
                                Ok(_) => {
                                    info!("Alternative pair import successful for {}", table_name);
                                    break;
                                },
                                Err(alt_e) => {
                                    info!("Alternative pair import failed: {}. Error: {}", alt_query, alt_e);
                                    // Continue trying other pairs
                                }
                            }
                        }
                    } else if table_name == "BELONGS_TO_PROJECT" {
                        // Try alternative FROM-TO pair for BELONGS_TO_PROJECT
                        let alt_query = format!(
                            "COPY {} FROM '{}' (HEADER=true, from='{}', to='{}')",
                            table_name, file_path_str, "MergeRequest", "Project"
                        );
                        info!("Trying alternative FROM-TO pair: {}", alt_query);
                        match self.conn.query(&alt_query) {
                            Ok(_) => info!("Alternative pair import successful for {}", table_name),
                            Err(alt_e) => info!("Alternative pair import failed: {}. Error: {}", alt_query, alt_e)
                        }
                    }
                }
            }
        }

        // --- Regular Relationship Imports (Single FROM-TO pairs) ---
        let rel_imports = vec![
            // Simple Rels
            ("AUTHORED_ISSUE", "rels_authored_issue.csv"),
            ("AUTHORED_MR", "rels_authored_mr.csv"),
            ("AUTHORED_EPIC", "rels_authored_epic.csv"),
            ("ASSIGNED_ISSUE", "rels_assigned_issue.csv"),
            ("ASSIGNED_MR", "rels_assigned_mr.csv"),
            ("REVIEWER_MR", "rels_reviewer_mr.csv"),
            ("PART_OF_EPIC", "rels_part_of_epic.csv"),
            ("PARENT_OF_EPIC", "rels_parent_of_epic.csv"),
            // BELONGS_TO_PROJECT and BELONGS_TO_GROUP handled separately above
            ("PART_OF_MILESTONE_ISSUE", "rels_part_of_milestone_issue.csv"),
            ("PART_OF_MILESTONE_MR", "rels_part_of_milestone_mr.csv"),
            ("HAS_LABEL_ISSUE", "rels_has_label_issue.csv"),
            ("HAS_LABEL_MR", "rels_has_label_mr.csv"),
            ("HAS_LABEL_EPIC", "rels_has_label_epic.csv"),
            ("CLOSES_MR_ISSUE", "rels_closes_mr_issue.csv"),
            ("ISSUE_RELATED_TO_MR", "rels_issue_related_to_mr.csv"),
            ("BLOCKS_EPIC", "rels_blocks_epic.csv"),
            ("BLOCKED_BY_EPIC", "rels_blocked_by_epic.csv"),
            // Rels with Props
            ("RELATED_ISSUE", "rels_related_issue.csv"),
            ("BLOCKS_ISSUE", "rels_blocks_issue.csv"),
            ("BLOCKED_BY_ISSUE", "rels_blocked_by_issue.csv"),
        ];

        for (table_name, file_name) in rel_imports {
            let file_path = csv_path.join(file_name);
            if !file_path.exists() {
                info!("Skipping relationship import for non-existent file: {:?}", file_path);
                continue;
            }
            
            // Use absolute path to avoid working directory issues
            let absolute_path = match file_path.canonicalize() {
                Ok(path) => path,
                Err(e) => {
                    info!("Error getting absolute path for {:?}: {}", file_path, e);
                    return Err(DatabaseError::Io(e));
                }
            };
            
            let file_path_str = absolute_path.to_string_lossy().to_string();
            let query = format!("COPY {} FROM '{}' (HEADER=true, IGNORE_ERRORS=true)", table_name, file_path_str);
            info!("Executing relationship import query: {}", query);
            self.conn.query(&query).map_err(|e| {
                info!("Relationship import query failed: {}. Error: {}", query, e);
                DatabaseError::QueryExecutionError { query, error: e }
            })?;
        }
        info!("Relationship imports finished.");
        info!("Checking for Kuzu COPY warnings...");
        match self.conn.query("CALL show_warnings() RETURN *") {
            Ok(mut result) => {
                let mut warning_count = 0;
                while let Some(_) = result.next() {
                    warning_count += 1;
                }
                info!("Kuzu COPY FROM completed with {} warnings.", warning_count);
                if warning_count > 0 {
                    match self.conn.query("CALL clear_warnings()") {
                        Ok(_) => info!("Kuzu warnings cleared."),
                        Err(e) => info!("Failed to clear Kuzu warnings: {}", e),
                    }
                }
            },
            Err(e) => info!("Failed to check/clear Kuzu warnings: {}", e),
        }

        Ok(())
    }
} 