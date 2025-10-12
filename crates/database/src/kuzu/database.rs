use crate::kuzu::config::DatabaseConfig;
use kuzu::Database;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tracing::{error, info};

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
        info!(
            "KuzuDatabase::get_or_create_database - Database already exists in filesystem: {already_exists}"
        );

        let mut config = config;

        if config.is_none() {
            if let Ok(value) = std::env::var("READ_ONLY") {
                let should_read_only = matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "readonly"
                );
                if should_read_only {
                    config = Some(DatabaseConfig::read_only(database_path));
                }
            }
        }

        let using_custom_config = config.is_some();
        let effective_config = config
            .clone()
            .unwrap_or_else(|| DatabaseConfig::new(database_path));
        let database_result =
            Database::new(database_path, effective_config.fmt_kuzu_database_config());

        let database = match database_result {
            Ok(db) => {
                info!(
                    "KuzuDatabase::get_or_create_database - Database created at: {database_path}"
                );
                db
            }
            Err(err) => {
                let err_msg = err.to_string();
                error!(
                    "KuzuDatabase::get_or_create_database - Failed to create database error: {:?}",
                    err
                );
                if err_msg.to_ascii_lowercase().contains("mmap") {
                    info!(
                        "KuzuDatabase::get_or_create_database - Clearing cached Kuzu database handles after mmap failure"
                    );
                    databases_guard.clear();
                }

                if already_exists && !using_custom_config {
                    info!(
                        "KuzuDatabase::get_or_create_database - Retrying with read-only config for {}",
                        database_path
                    );
                    let ro_config = DatabaseConfig::new(database_path).with_read_only();
                    match Database::new(database_path, ro_config.fmt_kuzu_database_config()) {
                        Ok(db) => {
                            info!(
                                "KuzuDatabase::get_or_create_database - Database opened read-only at: {}",
                                database_path
                            );
                            db
                        }
                        Err(ro_err) => {
                            error!(
                                "KuzuDatabase::get_or_create_database - Failed to open database read-only: {:?}",
                                ro_err
                            );
                            return None;
                        }
                    }
                } else {
                    return None;
                }
            }
        };

        let database_arc = Arc::new(database);
        databases_guard.insert(database_path.to_string(), database_arc.clone());
        Some(database_arc)
    }

    pub fn force_new_database(
        &self,
        database_path: &str,
        config: Option<DatabaseConfig>,
    ) -> Option<Arc<Database>> {
        // optionally remove the database from the map and the file system, called during a fresh indexing job
        if std::path::Path::new(database_path).exists() {
            self.drop_database(database_path);
            match std::fs::metadata(database_path) {
                Ok(metadata) => {
                    let removal_result = if metadata.is_dir() {
                        std::fs::remove_dir_all(database_path)
                    } else {
                        std::fs::remove_file(database_path)
                    };

                    if let Err(e) = removal_result {
                        error!(
                            "KuzuDatabase::force_new_database - Failed to remove existing database path '{}': {}",
                            database_path, e
                        );
                        return None;
                    }

                    info!(
                        "KuzuDatabase::force_new_database - Force reset database at: {database_path}"
                    );
                }
                Err(e) => {
                    error!(
                        "KuzuDatabase::force_new_database - Failed to stat existing database path '{}': {}",
                        database_path, e
                    );
                    return None;
                }
            }
        } else {
            info!("KuzuDatabase::force_new_database - Database not found at: {database_path}");
        }
        self.get_or_create_database(database_path, config)
    }
}
