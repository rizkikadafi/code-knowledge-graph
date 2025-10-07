use std::path::PathBuf;

/// Centralized configuration for the http-server-deployed application
#[derive(Clone, Debug)]
pub struct AppConfig {
    pub delta_lake_root: PathBuf,
    pub kuzu_database_path: PathBuf,
}

impl AppConfig {
    /// Load configuration from environment variables with sensible defaults
    pub fn from_env() -> Self {
        let delta_lake_root = get_delta_lake_root_from_env();
        let kuzu_database_path = get_kuzu_database_path_from_env();

        Self {
            delta_lake_root,
            kuzu_database_path,
        }
    }

    /// Get the Delta Lake root directory
    pub fn delta_lake_root(&self) -> &PathBuf {
        &self.delta_lake_root
    }

    /// Get the Kuzu database path
    pub fn kuzu_database_path(&self) -> &PathBuf {
        &self.kuzu_database_path
    }
}

/// Get the Delta Lake root directory from environment or use default
fn get_delta_lake_root_from_env() -> PathBuf {
    std::env::var("DELTA_LAKE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
            home.join(".gkg").join("delta")
        })
}

/// Get the Kuzu database path from environment or use default
fn get_kuzu_database_path_from_env() -> PathBuf {
    std::env::var("NAMESPACE_GRAPH_DB_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
            home.join(".gkg").join("namespace_graph.kz")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_config_with_defaults() {
        let config = AppConfig::from_env();
        assert!(config.delta_lake_root.to_string_lossy().contains(".gkg"));
        assert!(config
            .kuzu_database_path
            .to_string_lossy()
            .contains("namespace_graph.kz"));
    }
}
