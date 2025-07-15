use std::collections::HashMap;
// use std::path::Path;
use std::sync::{Arc, Mutex};

use kuzu::{Database, SystemConfig};

use tracing::info;

use crate::kuzu::config::DatabaseConfig;
// use crate::kuzu::types::DatabaseError;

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

    fn fmt_kuzu_database_config(&self, config: &DatabaseConfig) -> SystemConfig {
        // Configure system settings
        let mut system_config = SystemConfig::default();

        if let Some(buffer_size) = config.buffer_pool_size {
            system_config = system_config.buffer_pool_size(buffer_size as u64);
        }

        if let Some(compression) = config.enable_compression {
            system_config = system_config.enable_compression(compression);
        }

        if let Some(read_only) = config.read_only {
            system_config = system_config.read_only(read_only);
        }

        if let Some(max_size) = config.max_db_size {
            system_config = system_config.max_db_size(max_size as u64);
        }
        system_config
    }

    pub fn get_database_keys(&self) -> Vec<String> {
        let databases_guard = self.databases.lock().unwrap();
        databases_guard.keys().cloned().collect()
    }

    fn _get_or_create_database(
        &self,
        database_path: &str,
        config: Option<DatabaseConfig>,
        force_reset: bool,
    ) -> Option<Arc<Database>> {
        let mut databases_guard = self.databases.lock().unwrap();

        // optionally remove the database from the map and the file system, called during a fresh indexing job
        if force_reset {
            println!(
                "KuzuDatabase::get_or_create_database - Force resetting database at: {}",
                database_path
            );
            databases_guard.remove(database_path);
            if std::path::Path::new(database_path).exists() {
                std::fs::remove_file(database_path).unwrap();
            }
        }

        if databases_guard.contains_key(database_path) {
            println!(
                "Found database_instance: {:?}",
                databases_guard.get(database_path).unwrap()
            );
            return Some(databases_guard.get(database_path).unwrap().clone());
        }

        let database = if let Some(config) = config {
            let system_config = self.fmt_kuzu_database_config(&config);
            Database::new(database_path, system_config)
        } else {
            Database::new(database_path, SystemConfig::default())
        };

        if database.is_err() {
            info!(
                "KuzuDatabase::get_or_create_database - Failed to create database error: {:?}",
                database.err()
            );
            return None;
        } else {
            println!(
                "KuzuDatabase::get_or_create_database - Database created at: {}",
                database_path
            );
        }

        let database_arc = Arc::new(database.unwrap());
        databases_guard.insert(database_path.to_string(), database_arc.clone());
        // println!("databases_guard post insert: {:?}", databases_guard.keys());
        Some(database_arc)
    }

    pub fn get_or_create_database(
        &self,
        database_path: &str,
        config: Option<DatabaseConfig>,
    ) -> Option<Arc<Database>> {
        self._get_or_create_database(database_path, config, false)
    }

    pub fn force_new_database(
        &self,
        database_path: &str,
        config: Option<DatabaseConfig>,
    ) -> Option<Arc<Database>> {
        self._get_or_create_database(database_path, config, true)
    }
}
