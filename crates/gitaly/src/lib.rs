#![allow(clippy::doc_lazy_continuation)]

tonic::include_proto!("gitaly");

// Re-export generated proto types under a stable `proto` module for consumers
pub mod proto {
    pub use super::*;
}

use crate::proto::commit_service_client::CommitServiceClient;
use crate::proto::get_tree_entries_request::SortBy as GetTreeEntriesSort;
use anyhow::{Context, Result};
use hex::encode as hex_encode;
use hmac::{Hmac, Mac};
use hyper_util::rt::TokioIo;
use sha2::Sha256;
use std::{
    fs::File,
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::net::UnixStream;
use tonic::transport::{Channel, Endpoint};
use tonic::{Request, metadata::MetadataValue};
use tower::service_fn;

#[derive(Clone, Debug)]
pub struct GitalyConfig {
    pub address: String,
    pub storage_name: String,
    pub relative_path: String,
    pub token: Option<String>,
}

#[derive(Clone)]
pub struct GitalyClient {
    channel: Channel,
}

impl GitalyClient {
    pub async fn connect(config: &GitalyConfig) -> Result<Self> {
        let channel = if let Some(rest) = config.address.strip_prefix("unix:") {
            let path = rest.to_string();
            Endpoint::from_static("http://[::]:50051")
                .connect_with_connector(service_fn(move |_| {
                    let p = path.clone();
                    async move {
                        let stream = UnixStream::connect(p).await?;
                        Ok::<_, std::io::Error>(TokioIo::new(stream))
                    }
                }))
                .await?
        } else {
            Endpoint::from_shared(config.address.clone())?
                .connect()
                .await?
        };
        Ok(Self { channel })
    }

    pub async fn repository_exists(&self, cfg: &GitalyConfig) -> Result<bool> {
        let mut client = crate::proto::repository_service_client::RepositoryServiceClient::new(
            self.channel.clone(),
        );
        let repo = crate::proto::Repository {
            storage_name: cfg.storage_name.clone(),
            relative_path: cfg.relative_path.clone(),
            ..Default::default()
        };
        let mut req = Request::new(crate::proto::RepositoryExistsRequest {
            repository: Some(repo),
        });
        if let Some(t) = &cfg.token {
            let auth = authorization_metadata(t)?;
            req.metadata_mut().insert("authorization", auth);
        }
        let resp = client.repository_exists(req).await?;
        Ok(resp.into_inner().exists)
    }

    pub async fn pull_and_extract_repository(
        &self,
        cfg: &GitalyConfig,
        target_dir: &Path,
        commit_id: Option<&str>,
    ) -> Result<()> {
        let mut client = crate::proto::repository_service_client::RepositoryServiceClient::new(
            self.channel.clone(),
        );

        let mut req = Request::new(crate::proto::GetArchiveRequest {
            repository: Some(crate::proto::Repository {
                storage_name: cfg.storage_name.clone(),
                relative_path: cfg.relative_path.clone(),
                ..Default::default()
            }),
            commit_id: commit_id.unwrap_or("HEAD").to_string(),
            format: crate::proto::get_archive_request::Format::Tar as i32,
            path: vec![],
            // Rely on server defaults for other fields
            ..Default::default()
        });
        if let Some(t) = &cfg.token {
            let auth = authorization_metadata(t)?;
            req.metadata_mut().insert("authorization", auth);
        }

        let mut stream = client.get_archive(req).await?.into_inner();

        std::fs::create_dir_all(target_dir)?;
        let tar_path = target_dir.join("repo.tar");
        let mut tar_file = File::create(&tar_path)?;
        while let Some(chunk) = stream.message().await? {
            tar_file.write_all(&chunk.data)?;
        }
        drop(tar_file);

        let file = File::open(&tar_path)?;
        let mut archive = tar::Archive::new(file);
        archive.unpack(target_dir)?;
        std::fs::remove_file(&tar_path)?;
        Ok(())
    }

    /// Fetch the contents of a file at a given revision (e.g., "HEAD") and path.
    /// If `limit` is Some(n) and n > 0, the server may cap the returned bytes; 0 means no limit.
    pub async fn get_file_at_revision(
        &self,
        cfg: &GitalyConfig,
        revision: &str,
        path: &str,
        limit: Option<i64>,
    ) -> Result<Vec<u8>> {
        let mut client = CommitServiceClient::new(self.channel.clone());

        let mut req = Request::new(crate::proto::TreeEntryRequest {
            repository: Some(crate::proto::Repository {
                storage_name: cfg.storage_name.clone(),
                relative_path: cfg.relative_path.clone(),
                ..Default::default()
            }),
            revision: revision.as_bytes().to_vec(),
            path: path.as_bytes().to_vec(),
            limit: limit.unwrap_or(0),
            max_size: 0,
        });
        if let Some(t) = &cfg.token {
            let auth = authorization_metadata(t)?;
            req.metadata_mut().insert("authorization", auth);
        }

        let mut stream = client.tree_entry(req).await?.into_inner();
        let mut data: Vec<u8> = Vec::new();
        while let Some(chunk) = stream.message().await? {
            if !chunk.data.is_empty() {
                data.extend_from_slice(&chunk.data);
            }
        }
        Ok(data)
    }

    /// List entries in a directory at a given revision. Returns entries without recursion.
    pub async fn list_directory_entries(
        &self,
        cfg: &GitalyConfig,
        revision: &str,
        directory: &str,
    ) -> Result<Vec<crate::proto::TreeEntry>> {
        let mut client = CommitServiceClient::new(self.channel.clone());

        let mut req = Request::new(crate::proto::GetTreeEntriesRequest {
            repository: Some(crate::proto::Repository {
                storage_name: cfg.storage_name.clone(),
                relative_path: cfg.relative_path.clone(),
                ..Default::default()
            }),
            revision: revision.as_bytes().to_vec(),
            path: directory.as_bytes().to_vec(),
            recursive: false,
            sort: GetTreeEntriesSort::Default as i32,
            pagination_params: None,
            skip_flat_paths: true,
        });

        if let Some(t) = &cfg.token {
            let auth = authorization_metadata(t)?;
            req.metadata_mut().insert("authorization", auth);
        }

        let mut stream = client.get_tree_entries(req).await?.into_inner();
        let mut entries = Vec::new();
        while let Some(resp) = stream.message().await? {
            entries.extend(resp.entries);
        }
        Ok(entries)
    }
}

fn authorization_metadata(token: &str) -> Result<MetadataValue<tonic::metadata::Ascii>> {
    let header_value = if token.starts_with("Bearer ") {
        token.to_string()
    } else if token.starts_with("v2.") {
        format!("Bearer {token}")
    } else {
        let issued_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("System time is before the Unix epoch")?
            .as_secs()
            .to_string();
        let mut mac = Hmac::<Sha256>::new_from_slice(token.as_bytes())
            .context("Invalid Gitaly token length")?;
        mac.update(issued_at.as_bytes());
        let hmac = hex_encode(mac.finalize().into_bytes());
        format!("Bearer v2.{hmac}.{issued_at}")
    };

    MetadataValue::try_from(header_value).context("Failed to build Gitaly authorization metadata")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn repository_exists_if_env_is_set() {
        let addr = match std::env::var("GITALY_ADDR") {
            Ok(v) => v,
            Err(_) => return, // skip without failing when not configured
        };
        let storage = std::env::var("GITALY_STORAGE").unwrap_or_else(|_| "default".to_string());
        let rel = match std::env::var("GITALY_REL_PATH") {
            Ok(v) => v,
            Err(_) => return,
        };
        let token = std::env::var("GITALY_TOKEN").ok();
        let cfg = GitalyConfig {
            address: addr,
            storage_name: storage,
            relative_path: rel,
            token,
        };
        let client = GitalyClient::connect(&cfg).await.unwrap();
        let exists = client.repository_exists(&cfg).await.unwrap();
        // Don't assert true/false; just ensure the call succeeds
        let _ = exists;
    }

    #[test]
    fn authorization_metadata_wraps_raw_secret() {
        let value = authorization_metadata("super-secret-token").unwrap();
        let header = value.to_str().unwrap();
        assert!(header.starts_with("Bearer v2."), "header was {header}");
        let parts: Vec<&str> = header.trim_start_matches("Bearer ").split('.').collect();
        assert_eq!(parts.len(), 3, "expected v2.HMAC.issued_at, got {header}");
        assert_eq!(parts[0], "v2");
        assert!(
            parts[1].len() == 64,
            "HMAC should be 64 hex chars, got {}",
            parts[1].len()
        );
        assert!(
            parts[2].parse::<u64>().is_ok(),
            "issued_at should be unix timestamp, got {}",
            parts[2]
        );
    }

    #[test]
    fn authorization_metadata_keeps_v2_token() {
        let input = "v2.deadbeef.123";
        let value = authorization_metadata(input).unwrap();
        assert_eq!(value.to_str().unwrap(), format!("Bearer {input}"));
    }

    #[test]
    fn authorization_metadata_keeps_bearer_token() {
        let input = "Bearer some-precomputed-token";
        let value = authorization_metadata(input).unwrap();
        assert_eq!(value.to_str().unwrap(), input);
    }
}
