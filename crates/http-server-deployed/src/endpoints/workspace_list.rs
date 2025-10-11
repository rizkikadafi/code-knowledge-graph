use crate::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use chrono::SecondsFormat;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tracing::{error, info};
use ts_rs::TS;

#[derive(Serialize, Deserialize, Default, Debug, Clone, TS)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct WorkspaceListSuccessResponse {
    pub workspaces: Vec<WorkspaceWithProjects>,
}

#[derive(Debug, Clone)]
pub struct CachedWorkspaceList {
    pub workspaces: Vec<WorkspaceWithProjects>,
    pub expires_at: std::time::Instant,
}

#[derive(Clone)]
pub struct WorkspaceListCache {
    pub inner: Arc<std::sync::Mutex<Option<CachedWorkspaceList>>>,
}

impl WorkspaceListCache {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    pub fn get(&self) -> Option<Vec<WorkspaceWithProjects>> {
        let mut guard = self.inner.lock().unwrap();
        if let Some(cache) = guard.as_ref() {
            if std::time::Instant::now() < cache.expires_at {
                return Some(cache.workspaces.clone());
            }
        }
        *guard = None;
        None
    }

    pub fn set(&self, workspaces: Vec<WorkspaceWithProjects>) {
        let mut guard = self.inner.lock().unwrap();
        *guard = Some(CachedWorkspaceList {
            workspaces,
            expires_at: std::time::Instant::now() + std::time::Duration::from_secs(5),
        });
    }
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, TS)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct WorkspaceWithProjects {
    pub workspace_info: WorkspaceFolderInfo,
    pub projects: Vec<ProjectInfo>,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, TS)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct WorkspaceFolderInfo {
    pub workspace_folder_path: String,
    pub data_directory_name: String,
    pub status: String,
    pub last_indexed_at: Option<String>,
    pub project_count: usize,
    pub parent_group_path: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, TS)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct ProjectInfo {
    pub project_path: String,
    pub workspace_folder_path: String,
    pub project_hash: String,
    pub status: String,
    pub last_indexed_at: Option<String>,
    pub error_message: Option<String>,
    pub database_path: String,
    pub parquet_directory: String,
    pub project_id: Option<String>,
    pub branch: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct ErrorResponse {
    pub status: String,
}

#[derive(Default)]
struct WorkspaceAccumulator {
    info: WorkspaceFolderInfo,
    projects: BTreeMap<(String, i64), Vec<ProjectInfo>>,
}

pub async fn workspace_list_handler(State(state): State<AppState>) -> impl IntoResponse {
    info!("Received workspace list request for server deployment");

    if let Some(cache) = state.workspace_cache.as_ref() {
        if let Some(workspaces) = cache.get() {
            return (
                StatusCode::OK,
                Json(WorkspaceListSuccessResponse { workspaces }),
            )
                .into_response();
        }
    }

    let kv = match state.code_index_kv.as_ref() {
        Some(kv) => kv.clone(),
        None => {
            error!("Code index KV store is not configured");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    status: "kv_unavailable".to_string(),
                }),
            )
                .into_response();
        }
    };

    let state_entries = match kv.list_all_states().await {
        Ok(entries) => entries,
        Err(err) => {
            error!("Failed to list code index state: {err}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    status: "kv_query_failed".to_string(),
                }),
            )
                .into_response();
        }
    };

    let mut workspaces: BTreeMap<String, WorkspaceAccumulator> = BTreeMap::new();

    for (_, state_entry) in state_entries {
        let project_full_path = match state_entry.project_full_path.as_deref() {
            Some(path) if !path.is_empty() => path,
            _ => continue,
        };

        let database_path = match state_entry.database_path.as_deref() {
            Some(path) if !path.is_empty() => path,
            _ => continue,
        };

        let project_id = state_entry.project_id;
        let branch = state_entry.branch.clone();

        let (workspace_path, project_slug) = match project_full_path.rsplit_once('/') {
            Some((workspace, slug)) => (workspace.to_string(), slug.to_string()),
            None => (project_full_path.to_string(), project_full_path.to_string()),
        };

        let parent_group_path = workspace_path
            .rsplit_once('/')
            .map(|(parent, _)| parent.to_string());
        let workspace_name = workspace_path
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(&workspace_path)
            .to_string();

        let accumulator =
            workspaces
                .entry(workspace_path.clone())
                .or_insert_with(|| WorkspaceAccumulator {
                    info: WorkspaceFolderInfo {
                        workspace_folder_path: workspace_path.clone(),
                        data_directory_name: workspace_name.clone(),
                        status: "ready".to_string(),
                        last_indexed_at: None,
                        project_count: 0,
                        parent_group_path: parent_group_path.clone(),
                    },
                    projects: BTreeMap::new(),
                });

        let project_key = (project_full_path.to_string(), project_id);
        let branches = accumulator
            .projects
            .entry(project_key)
            .or_insert_with(Vec::new);

        if branches
            .iter()
            .any(|info| info.branch.as_deref() == Some(branch.as_str()))
        {
            continue;
        }

        let indexed_at = state_entry
            .indexed_at
            .to_rfc3339_opts(SecondsFormat::Millis, true);

        let project_hash = format!(
            "{}_{}_{}",
            project_id,
            project_slug.replace('/', "_"),
            branch.replace('/', "_")
        );

        branches.push(ProjectInfo {
            project_path: project_full_path.to_string(),
            workspace_folder_path: accumulator.info.workspace_folder_path.clone(),
            project_hash,
            status: "ready".to_string(),
            last_indexed_at: Some(indexed_at),
            error_message: None,
            database_path: database_path.to_string(),
            parquet_directory: String::new(),
            project_id: Some(project_id.to_string()),
            branch: Some(branch),
        });
    }

    let mut response_workspaces = Vec::new();
    for (_, mut accumulator) in workspaces {
        let mut projects_vec = Vec::new();
        for (_, mut branch_infos) in accumulator.projects {
            branch_infos.sort_by(|a, b| {
                a.project_path
                    .cmp(&b.project_path)
                    .then(a.branch.cmp(&b.branch))
            });
            projects_vec.extend(branch_infos);
        }

        let unique_projects = projects_vec
            .iter()
            .map(|project| project.project_path.clone())
            .collect::<BTreeSet<_>>();
        accumulator.info.project_count = unique_projects.len();

        response_workspaces.push(WorkspaceWithProjects {
            workspace_info: accumulator.info,
            projects: projects_vec,
        });
    }

    response_workspaces.sort_by(|a, b| {
        a.workspace_info
            .workspace_folder_path
            .cmp(&b.workspace_info.workspace_folder_path)
    });

    if let Some(cache) = state.workspace_cache.as_ref() {
        cache.set(response_workspaces.clone());
    }

    (
        StatusCode::OK,
        Json(WorkspaceListSuccessResponse {
            workspaces: response_workspaces,
        }),
    )
        .into_response()
}
