use rmcp::model::{ErrorCode, JsonObject};
use server_common::project_resolution_trait::ProjectResolver;
use server_common::project_resolver::ProjectResolverParams;
use std::{path::PathBuf, sync::Arc};

use crate::tools::{
    get_references::constants::{MIN_PAGE, PAGE_FIELD},
    types::KnowledgeGraphToolInput,
};

use super::constants::{DEFAULT_PAGE, DEFINITION_NAME_FIELD, FILE_PATH_FIELD};

#[derive(Debug, Clone)]
pub struct GetReferencesToolInput {
    pub definition_name: String,
    pub database_path: PathBuf,
    pub relative_file_path: String,
    pub page: u64,
    pub project_id: String,
    pub branch: String,
}

impl GetReferencesToolInput {
    pub async fn new(
        object: JsonObject,
        project_resolver: &Arc<dyn ProjectResolver>,
    ) -> Result<Self, rmcp::ErrorData> {
        let input = KnowledgeGraphToolInput {
            params: object.clone(),
        };
        let definition_name = input.get_string(DEFINITION_NAME_FIELD)?.to_string();
        if definition_name.is_empty() {
            return Err(rmcp::ErrorData::new(
                ErrorCode::INVALID_PARAMS,
                "Definition name cannot be empty.".to_string(),
                None,
            ));
        }

        let relative_file_path = input.get_string(FILE_PATH_FIELD)?.to_string();

        // Extract project_id and branch from params
        let project_id = object
            .get("project_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    "project_id is required".to_string(),
                    None,
                )
            })?;

        let branch = object
            .get("branch")
            .and_then(|v| v.as_str())
            .unwrap_or("main");

        // Resolve project using ProjectResolver
        let resolver_params = ProjectResolverParams {
            project_id: Some(project_id.to_string()),
            branch: Some(branch.to_string()),
        };

        let resolved = project_resolver
            .resolve_project(&resolver_params)
            .await
            .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

        let tool_input = Self {
            definition_name,
            database_path: resolved.database_path,
            relative_file_path,
            page: input
                .get_u64_optional(PAGE_FIELD)
                .unwrap_or(DEFAULT_PAGE)
                .max(MIN_PAGE),
            project_id: project_id.to_string(),
            branch: branch.to_string(),
        };

        Ok(tool_input)
    }
}
