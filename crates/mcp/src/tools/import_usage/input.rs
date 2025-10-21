use rmcp::model::{ErrorCode, JsonObject};
use std::{path::PathBuf, sync::Arc};
use server_common::project_resolution_trait::ProjectResolver;
use server_common::project_resolver::ProjectResolverParams;

use super::constants::{DEFAULT_PAGE, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE};
use crate::tools::types::KnowledgeGraphToolInput;

#[derive(Debug, Clone)]
pub struct PackageCandidate {
    pub import_path: String,
    pub name: String,
    pub alias: String,
    pub relative_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ImportUsageInput {
    pub database_path: PathBuf,
    pub packages: Vec<PackageCandidate>,
    pub page: u64,
    pub page_size: u64,
}

impl ImportUsageInput {
    pub async fn new(
        object: JsonObject,
        project_resolver: &Arc<dyn ProjectResolver>,
    ) -> Result<Self, rmcp::ErrorData> {
        let input = KnowledgeGraphToolInput {
            params: object.clone(),
        };

        // Extract project_id and branch from params
        let project_id = input
            .get_string("project_id")?
            .to_string();

        let branch = input
            .get_string("branch")
            .unwrap_or("main")
            .to_string();

        // Use ProjectResolver to get database path
        let params = ProjectResolverParams {
            project_id: Some(project_id),
            branch: Some(branch),
        };
        let database_path = project_resolver
            .get_database_path(&params)
            .await
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let packages_value = input
            .params
            .get("packages")
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_PARAMS,
                    "Missing or invalid 'packages' array.".to_string(),
                    None,
                )
            })?;

        if packages_value.is_empty() {
            return Err(rmcp::ErrorData::new(
                ErrorCode::INVALID_PARAMS,
                "Packages array cannot be empty.".to_string(),
                None,
            ));
        }

        let mut packages = Vec::new();
        for (idx, p) in packages_value.iter().enumerate() {
            let obj = p.as_object().ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_PARAMS,
                    format!("Package at index {idx} must be an object."),
                    None,
                )
            })?;

            let import_path = obj
                .get("import_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    rmcp::ErrorData::new(
                        ErrorCode::INVALID_PARAMS,
                        format!("Missing 'import_path' in package index {idx}."),
                        None,
                    )
                })?
                .to_string();
            if import_path.trim().is_empty() {
                return Err(rmcp::ErrorData::new(
                    ErrorCode::INVALID_PARAMS,
                    format!("Empty 'import_path' in package index {idx}."),
                    None,
                ));
            }

            let name = obj
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let alias = obj
                .get("alias")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let relative_paths: Vec<String> = obj
                .get("relative_paths")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .map(|s| s.to_string())
                        .collect()
                })
                .unwrap_or_default();

            packages.push(PackageCandidate {
                import_path,
                name,
                alias,
                relative_paths,
            });
        }

        let page = input
            .get_u64_optional("page")
            .unwrap_or(DEFAULT_PAGE)
            .max(1);
        let page_size = input
            .get_u64_optional("page_size")
            .unwrap_or(DEFAULT_PAGE_SIZE)
            .clamp(1, MAX_PAGE_SIZE);

        Ok(Self {
            database_path,
            packages,
            page,
            page_size,
        })
    }
}
