#![allow(clippy::doc_lazy_continuation)]

tonic::include_proto!("gitaly");

// Re-export generated proto types under a stable `proto` module for consumers
pub mod proto {
    pub use super::*;
}

use crate::proto::commit_service_client::CommitServiceClient;
use anyhow::Result;
use hyper_util::rt::TokioIo;
use std::{fs::File, io::Write, path::Path};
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
            let auth = MetadataValue::try_from(format!("Bearer {t}"))?;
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
            let auth = MetadataValue::try_from(format!("Bearer {t}"))?;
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
            let auth = MetadataValue::try_from(format!("Bearer {t}"))?;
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
}
