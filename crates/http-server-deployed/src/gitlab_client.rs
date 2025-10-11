use crate::types::GitalyConnectionInfo;
use anyhow::{Context, Result};
use serde::Deserialize;
use tracing::{debug, info};

#[derive(Clone)]
pub struct GitLabClient {
    base_url: String,
    shell_secret: Vec<u8>,
    client: reqwest::Client,
}

#[derive(Debug, Deserialize)]
struct GitalyConnectionResponse {
    #[serde(rename = "GitalyConnectionInfo")]
    gitaly_connection_info: GitalyConnectionInfoResponse,
}

#[derive(Debug, Deserialize)]
struct GitalyConnectionInfoResponse {
    #[serde(rename = "Address")]
    address: String,
    #[serde(rename = "Token")]
    token: Option<String>,
    #[serde(rename = "Storage")]
    storage: String,
    #[serde(rename = "Path")]
    path: String,
}

impl GitLabClient {
    pub fn from_env() -> Result<Self> {
        let base_url = std::env::var("GITLAB_BASE_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:3000".to_string());
        let secret_str = std::env::var("GITLAB_SHELL_SECRET")
            .context("GITLAB_SHELL_SECRET environment variable not set. For GDK, use: cat /path/to/gdk/gitlab/.gitlab_shell_secret")?;

        let shell_secret = secret_str.trim().as_bytes().to_vec();

        if shell_secret.is_empty() {
            return Err(anyhow::anyhow!(
                "GITLAB_SHELL_SECRET is empty after trimming"
            ));
        }

        info!(
            base_url = %base_url,
            "Initialized GitLab client for internal API"
        );

        Ok(Self {
            base_url,
            shell_secret,
            client: reqwest::Client::new(),
        })
    }

    fn generate_gitlab_shell_jwt(&self) -> Result<String> {
        use chrono::{Duration, Utc};
        use jsonwebtoken::{encode, EncodingKey, Header};
        use serde::Serialize;
        use uuid::Uuid;

        #[derive(Serialize)]
        struct GitLabShellClaims {
            iss: String,
            jti: String,
            iat: i64,
            nbf: i64,
            exp: i64,
        }

        let now = Utc::now();
        let claims = GitLabShellClaims {
            iss: "gitlab-shell".to_string(),
            jti: Uuid::new_v4().to_string(),
            iat: now.timestamp(),
            nbf: (now - Duration::seconds(5)).timestamp(),
            exp: (now + Duration::seconds(60)).timestamp(),
        };

        let header = Header::new(jsonwebtoken::Algorithm::HS256);
        let encoding_key = EncodingKey::from_secret(&self.shell_secret);

        encode(&header, &claims, &encoding_key)
            .context("Failed to encode JWT token for gitlab-shell API")
    }

    pub async fn get_gitaly_connection_info(
        &self,
        project_id: i64,
    ) -> Result<GitalyConnectionInfo> {
        let url = format!(
            "{}/api/v4/internal/knowledge_graph/gitaly_connection_info?project_id={}",
            self.base_url, project_id
        );

        let jwt_token = self
            .generate_gitlab_shell_jwt()
            .context("Failed to generate gitlab-shell JWT token")?;

        debug!(
            project_id = project_id,
            url = %url,
            "Fetching Gitaly connection info from GitLab"
        );

        let response = self
            .client
            .get(&url)
            .header("Gitlab-Shell-Api-Request", &jwt_token)
            .send()
            .await
            .with_context(|| format!("Failed to call GitLab API: {}", url))?;

        if !response.status().is_success() {
            let status = response.status();
            let error_text = response.text().await.unwrap_or_default();
            return Err(anyhow::anyhow!(
                "GitLab API returned error status {}: {}",
                status,
                error_text
            ));
        }

        let mut gitaly_response: GitalyConnectionResponse = response
            .json()
            .await
            .context("Failed to parse GitLab API response")?;

        if let Ok(tcp_addr) = std::env::var("GITALY_TCP_ADDRESS") {
            if gitaly_response
                .gitaly_connection_info
                .address
                .starts_with("unix:")
            {
                gitaly_response.gitaly_connection_info.address = tcp_addr;
            }
        }
        if let Ok(token_override) = std::env::var("GITALY_TOKEN") {
            gitaly_response.gitaly_connection_info.token = Some(token_override);
        }

        debug!(
            project_id = project_id,
            address = %gitaly_response.gitaly_connection_info.address,
            storage = %gitaly_response.gitaly_connection_info.storage,
            token = ?gitaly_response.gitaly_connection_info.token,
            "Successfully fetched Gitaly connection info"
        );

        Ok(GitalyConnectionInfo {
            address: gitaly_response.gitaly_connection_info.address,
            token: gitaly_response.gitaly_connection_info.token,
            storage: gitaly_response.gitaly_connection_info.storage,
            path: gitaly_response.gitaly_connection_info.path,
        })
    }
}
