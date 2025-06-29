use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::MCP_NAME;

#[derive(Serialize, Deserialize)]
pub enum McpServer {
    Url { url: String },
    Command { command: String, args: Vec<String> },
}

#[derive(Serialize, Deserialize)]
struct McpConfig {
    #[serde(skip)]
    path: PathBuf,

    #[serde(rename = "mcpServers")]
    mcp_servers: HashMap<String, McpServer>,
}

impl McpConfig {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            mcp_servers: HashMap::new(),
        }
    }

    pub fn get_or_create(path: PathBuf) -> Result<Self> {
        if !path.exists() {
            fs::create_dir_all(path.parent().unwrap())?;
            return Ok(Self::new(path));
        }

        let content = fs::read_to_string(path.clone())?;
        let json: McpConfig = serde_json::from_str(&content)?;

        Ok(Self {
            path,
            mcp_servers: json.mcp_servers,
        })
    }

    pub fn add_server(mut self, name: String, server: McpServer) -> Self {
        self.mcp_servers.insert(name, server);

        self
    }

    pub fn save(&self) -> Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        fs::write(self.path.clone(), json)?;
        Ok(())
    }
}

// Helper function that adds the local HTTP server to the MCP configuration.
pub fn add_local_http_server_to_mcp_config(mcp_config_path: PathBuf, port: u16) -> Result<()> {
    let server = McpServer::Url {
        url: format!("http://localhost:{port}/mcp"),
    };

    McpConfig::get_or_create(mcp_config_path)?
        .add_server(MCP_NAME.to_string(), server)
        .save()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_local_http_server_to_new_config() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mcp_config_path = temp_dir.path().join("mcp.json");
        let port = 8080;

        add_local_http_server_to_mcp_config(mcp_config_path.clone(), port).unwrap();

        let config = McpConfig::get_or_create(mcp_config_path.clone()).unwrap();
        assert_eq!(config.mcp_servers.len(), 1);

        check_http_server_is_added_to_existing_config(
            config.mcp_servers.get(MCP_NAME).unwrap(),
            port,
        );

        temp_dir.close().unwrap();
    }

    #[test]
    fn test_add_local_http_server_to_existing_config() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mcp_config_path = temp_dir.path().join("mcp.json");
        let port = 8080;

        // Add a random server to the config
        McpConfig::get_or_create(mcp_config_path.clone())
            .unwrap()
            .add_server(
                "gitlab".to_string(),
                McpServer::Command {
                    command: "gitlab".to_string(),
                    args: vec!["mcp".to_string(), "server".to_string()],
                },
            )
            .save()
            .unwrap();

        add_local_http_server_to_mcp_config(mcp_config_path.clone(), port).unwrap();

        let config = McpConfig::get_or_create(mcp_config_path.clone()).unwrap();
        assert_eq!(config.mcp_servers.len(), 2);

        check_http_server_is_added_to_existing_config(
            config.mcp_servers.get(MCP_NAME).unwrap(),
            port,
        );

        temp_dir.close().unwrap();
    }

    #[test]
    fn test_overwrite_existing_server() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mcp_config_path = temp_dir.path().join("mcp.json");

        add_local_http_server_to_mcp_config(mcp_config_path.clone(), 8080).unwrap();
        add_local_http_server_to_mcp_config(mcp_config_path.clone(), 8081).unwrap();

        let config = McpConfig::get_or_create(mcp_config_path.clone()).unwrap();
        assert_eq!(config.mcp_servers.len(), 1);

        check_http_server_is_added_to_existing_config(
            config.mcp_servers.get(MCP_NAME).unwrap(),
            8081,
        );

        temp_dir.close().unwrap();
    }

    #[test]
    fn test_add_local_http_server_to_non_existing_dir() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mcp_config_path = temp_dir.path().join("new-dir/mcp.json");
        let port = 8080;

        add_local_http_server_to_mcp_config(mcp_config_path.clone(), port).unwrap();

        let config = McpConfig::get_or_create(mcp_config_path.clone()).unwrap();
        assert_eq!(config.mcp_servers.len(), 1);

        check_http_server_is_added_to_existing_config(
            config.mcp_servers.get(MCP_NAME).unwrap(),
            port,
        );

        temp_dir.close().unwrap();
    }

    fn check_http_server_is_added_to_existing_config(server: &McpServer, port: u16) {
        match server {
            McpServer::Url { url } => assert_eq!(*url, format!("http://localhost:{port}/mcp")),
            _ => panic!("Expected URL server"),
        }
    }
}
