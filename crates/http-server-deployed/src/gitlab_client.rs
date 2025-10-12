use crate::types::GitalyConnectionInfo;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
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

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MergeRequestInfo {
    pub iid: i64,
    pub title: String,
    pub description: Option<String>,
    pub source_branch: String,
    pub target_branch: String,
    pub source_project_id: i64,
    pub target_project_id: i64,
    pub diff_head_sha: String,
    pub diff_base_sha: String,
    pub state: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DiffFile {
    pub old_path: String,
    pub new_path: String,
    pub a_mode: Option<String>,
    pub b_mode: Option<String>,
    pub new_file: bool,
    pub renamed_file: bool,
    pub deleted_file: bool,
    pub diff: String,
    pub binary: bool,
    pub too_large: bool,
    pub collapsed: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DiffStats {
    pub additions: i64,
    pub deletions: i64,
    pub total_files: i64,
    pub binary_files: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MergeRequestDiff {
    pub merge_request: MergeRequestInfo,
    pub diffs: Vec<DiffFile>,
    pub stats: DiffStats,
}

#[derive(Debug, Serialize, Clone)]
pub struct ProjectMergeRequests {
    pub project_path: String,
    pub merge_requests: Vec<MergeRequestDiff>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RepositoryFile {
    pub path: String,
    pub exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binary: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub too_large: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_size: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RepositoryFilesResponse {
    pub project_id: i64,
    pub ref_name: String,
    pub commit_sha: String,
    pub files: Vec<RepositoryFile>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ProjectRepositoryFiles {
    pub project_path: String,
    pub repository_files: RepositoryFilesResponse,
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

    /// Fetch merge request diff for a single project and MR iid
    async fn get_single_merge_request_diff(
        &self,
        project_id: i64,
        merge_request_iid: i64,
    ) -> Result<MergeRequestDiff> {
        let url = format!(
            "{}/api/v4/internal/knowledge_graph/merge_request_diff?project_id={}&merge_request_iid={}&max_files=1000&max_lines=50000",
            self.base_url, project_id, merge_request_iid
        );

        let jwt_token = self
            .generate_gitlab_shell_jwt()
            .context("Failed to generate gitlab-shell JWT token")?;

        debug!(
            project_id = project_id,
            merge_request_iid = merge_request_iid,
            url = %url,
            "Fetching merge request diff from GitLab"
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
                "GitLab API returned error status {} for project {} MR {}: {}",
                status,
                project_id,
                merge_request_iid,
                error_text
            ));
        }

        let mr_diff: MergeRequestDiff = response
            .json()
            .await
            .context("Failed to parse GitLab API response")?;

        debug!(
            project_id = project_id,
            merge_request_iid = merge_request_iid,
            total_files = mr_diff.stats.total_files,
            additions = mr_diff.stats.additions,
            deletions = mr_diff.stats.deletions,
            "Successfully fetched merge request diff"
        );

        Ok(mr_diff)
    }

    /// Batch fetch merge request diffs for multiple projects
    pub async fn get_merge_request_diffs(
        &self,
        requests: Vec<(String, Vec<i64>)>, // (project_path, [mr_iids])
    ) -> Result<Vec<ProjectMergeRequests>> {
        info!(
            total_projects = requests.len(),
            "Fetching merge request diffs for multiple projects"
        );

        let mut results = Vec::new();

        for (project_path, mr_iids) in requests {
            // Convert project path to project ID by fetching project info
            let project_id = self.get_project_id(&project_path).await?;

            let mut merge_requests = Vec::new();

            for mr_iid in mr_iids {
                match self.get_single_merge_request_diff(project_id, mr_iid).await {
                    Ok(mr_diff) => {
                        merge_requests.push(mr_diff);
                    }
                    Err(e) => {
                        // Log the error but continue with other MRs
                        tracing::warn!(
                            project_path = %project_path,
                            mr_iid = mr_iid,
                            error = %e,
                            "Failed to fetch merge request diff, skipping"
                        );
                    }
                }
            }

            if !merge_requests.is_empty() {
                results.push(ProjectMergeRequests {
                    project_path: project_path.clone(),
                    merge_requests,
                });
            }
        }

        info!(
            total_projects_fetched = results.len(),
            total_mrs_fetched = results
                .iter()
                .map(|p| p.merge_requests.len())
                .sum::<usize>(),
            "Successfully fetched merge request diffs"
        );

        Ok(results)
    }

    /// Helper to convert project path to project ID
    async fn get_project_id(&self, project_path: &str) -> Result<i64> {
        let encoded_path = urlencoding::encode(project_path);
        let url = format!("{}/api/v4/projects/{}", self.base_url, encoded_path);

        let jwt_token = self.generate_gitlab_shell_jwt()?;

        debug!(
            project_path = %project_path,
            url = %url,
            "Fetching project ID from GitLab"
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
                "GitLab API returned error status {} for project {}: {}",
                status,
                project_path,
                error_text
            ));
        }

        #[derive(Deserialize)]
        struct ProjectResponse {
            id: i64,
        }

        let project: ProjectResponse = response
            .json()
            .await
            .context("Failed to parse project response")?;

        debug!(
            project_path = %project_path,
            project_id = project.id,
            "Successfully fetched project ID"
        );

        Ok(project.id)
    }

    /// Fetch repository files for a single project
    async fn get_single_repository_files(
        &self,
        project_id: i64,
        file_paths: Vec<String>,
        ref_name: Option<String>,
    ) -> Result<RepositoryFilesResponse> {
        let url = format!(
            "{}/api/v4/internal/knowledge_graph/repository_files",
            self.base_url
        );

        let jwt_token = self
            .generate_gitlab_shell_jwt()
            .context("Failed to generate gitlab-shell JWT token")?;

        let ref_value = ref_name.unwrap_or_else(|| "HEAD".to_string());

        debug!(
            project_id = project_id,
            ref_name = %ref_value,
            file_count = file_paths.len(),
            "Fetching repository files from GitLab"
        );

        let payload = serde_json::json!({
            "project_id": project_id,
            "file_paths": file_paths,
            "ref": ref_value,
            "max_file_size": 1_048_576 // 1MB
        });

        let response = self
            .client
            .post(&url)
            .header("Gitlab-Shell-Api-Request", &jwt_token)
            .json(&payload)
            .send()
            .await
            .with_context(|| format!("Failed to call GitLab API: {}", url))?;

        if !response.status().is_success() {
            let status = response.status();
            let error_text = response.text().await.unwrap_or_default();
            return Err(anyhow::anyhow!(
                "GitLab API returned error status {} for project {} files: {}",
                status,
                project_id,
                error_text
            ));
        }

        #[derive(Deserialize)]
        struct ApiResponse {
            project_id: i64,
            #[serde(rename = "ref")]
            ref_name: String,
            commit_sha: String,
            files: Vec<RepositoryFile>,
        }

        let api_response: ApiResponse = response
            .json()
            .await
            .context("Failed to parse GitLab API response")?;

        let files_fetched = api_response.files.iter().filter(|f| f.exists).count();

        debug!(
            project_id = project_id,
            ref_name = %api_response.ref_name,
            commit_sha = %api_response.commit_sha,
            files_requested = file_paths.len(),
            files_fetched = files_fetched,
            "Successfully fetched repository files"
        );

        Ok(RepositoryFilesResponse {
            project_id: api_response.project_id,
            ref_name: api_response.ref_name,
            commit_sha: api_response.commit_sha,
            files: api_response.files,
        })
    }

    /// Batch fetch repository files for multiple projects
    pub async fn get_repository_files(
        &self,
        requests: Vec<(String, Vec<String>, Option<String>)>, // (project_path, [file_paths], ref)
    ) -> Result<Vec<ProjectRepositoryFiles>> {
        info!(
            total_projects = requests.len(),
            "Fetching repository files for multiple projects"
        );

        let mut results = Vec::new();

        for (project_path, file_paths, ref_name) in requests {
            if file_paths.is_empty() {
                tracing::warn!(
                    project_path = %project_path,
                    "Skipping project with no file paths"
                );
                continue;
            }

            // Convert project path to project ID
            let project_id = match self.get_project_id(&project_path).await {
                Ok(id) => id,
                Err(e) => {
                    tracing::warn!(
                        project_path = %project_path,
                        error = %e,
                        "Failed to get project ID, skipping"
                    );
                    continue;
                }
            };

            match self
                .get_single_repository_files(project_id, file_paths, ref_name)
                .await
            {
                Ok(files_response) => {
                    results.push(ProjectRepositoryFiles {
                        project_path: project_path.clone(),
                        repository_files: files_response,
                    });
                }
                Err(e) => {
                    tracing::warn!(
                        project_path = %project_path,
                        error = %e,
                        "Failed to fetch repository files, skipping"
                    );
                }
            }
        }

        info!(
            total_projects_fetched = results.len(),
            total_files_fetched = results
                .iter()
                .map(|p| p.repository_files.files.iter().filter(|f| f.exists).count())
                .sum::<usize>(),
            "Successfully fetched repository files"
        );

        Ok(results)
    }
}
