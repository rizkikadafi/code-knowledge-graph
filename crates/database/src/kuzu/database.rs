use crate::kuzu::config::DatabaseConfig;
use kuzu::{Database, SystemConfig};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tracing::info;

pub struct KuzuQueryResult {
    pub column_names: Vec<String>,
    pub result: Vec<Vec<kuzu::Value>>,
}

pub struct KuzuDatabase {
    databases: Mutex<HashMap<String, Arc<Database>>>,
}

impl Default for KuzuDatabase {
    fn default() -> Self {
        Self::new()
    }
}

impl KuzuDatabase {
    pub fn new() -> Self {
        Self {
            databases: Mutex::new(HashMap::new()),
        }
    }

    pub fn get_database_keys(&self) -> Vec<String> {
        let databases_guard = self.databases.lock().unwrap();
        databases_guard.keys().cloned().collect()
    }

    pub fn drop_database(&self, database_path: &str) {
        let mut databases_guard = self.databases.lock().unwrap();
        databases_guard.remove(database_path);
    }

    pub fn get_or_create_database(
        &self,
        database_path: &str,
        config: Option<DatabaseConfig>,
    ) -> Option<Arc<Database>> {
        let mut databases_guard = self.databases.lock().unwrap();

        if databases_guard.contains_key(database_path) {
            info!(
                "KuzuDatabase::get_or_create_database -Found existing arc(database): {:?}",
                databases_guard.get(database_path).unwrap()
            );
            return Some(databases_guard.get(database_path).unwrap().clone());
        }

        let already_exists = std::path::Path::new(database_path).exists();
        let db_path = if already_exists { database_path} else { ":memory:" };
        info!(
            "KuzuDatabase::get_or_create_database - Database already exists in filesystem: {already_exists}, path: {db_path}"
        );

        let database = if let Some(config) = config {
            let system_config = config.fmt_kuzu_database_config();
            Database::new(db_path, system_config)
        } else {
            Database::new(db_path, SystemConfig::default())
        };

        if database.is_err() {
            info!(
                "KuzuDatabase::get_or_create_database - Failed to create database error: {:?}",
                database.err()
            );
            return None;
        } else {
            info!("KuzuDatabase::get_or_create_database - Database created at: {database_path}");
        }

        let database_arc = Arc::new(database.unwrap());
        databases_guard.insert(database_path.to_string(), database_arc.clone());
        Some(database_arc)
    }

    pub fn force_new_database(
        &self,
        database_path: &str,
        config: Option<DatabaseConfig>,
    ) -> Option<Arc<Database>> {
        // Always remove from HashMap (in case it's in-memory)
        self.drop_database(database_path);
        
        // Remove file if it exists on disk
        if std::path::Path::new(database_path).exists() {
            std::fs::remove_file(database_path).unwrap();
            info!(
                "KuzuDatabase::force_new_database - Force resetting database at: {database_path}"
            );
        } else {
            info!("KuzuDatabase::force_new_database - Database not found at (or is in-memory): {database_path}");
        }
        self.get_or_create_database(database_path, config)
    }
}
