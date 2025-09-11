use rmcp::model::{ErrorCode, JsonObject};
use std::{path::PathBuf, sync::Arc};
use workspace_manager::WorkspaceManager;

use crate::tools::{
    constants::{LIMIT_FIELD, OFFSET_FIELD},
    types::KnowledgeGraphToolInput,
};

use super::constants::{
    ABSOLUTE_FILE_PATH_FIELD, DEFAULT_LIMIT, DEFAULT_OFFSET, DEFAULT_SURROUNDING_LINES,
    DEFINITION_NAME_FIELD, MAX_LIMIT, MAX_SURROUNDING_LINES, MIN_LIMIT, MIN_SURROUNDING_LINES,
    SURROUNDING_LINES_FIELD,
};

#[derive(Debug, Clone)]
pub struct GetReferencesToolInput {
    pub definition_name: String,
    pub database_path: PathBuf,
    pub project_path: PathBuf,
    pub relative_file_path: String,
    pub surrounding_lines: u64,
    pub offset: u64,
    pub limit: u64,
}

impl GetReferencesToolInput {
    pub fn new(
        object: JsonObject,
        workspace_manager: &Arc<WorkspaceManager>,
    ) -> Result<Self, rmcp::ErrorData> {
        let input = KnowledgeGraphToolInput { params: object };
        let definition_name = input.get_string(DEFINITION_NAME_FIELD)?.to_string();
        if definition_name.is_empty() {
            return Err(rmcp::ErrorData::new(
                ErrorCode::INVALID_PARAMS,
                "Definition name cannot be empty.".to_string(),
                None,
            ));
        }

        let absolute_file_path = input.get_string(ABSOLUTE_FILE_PATH_FIELD)?.to_string();
        let project_info = workspace_manager
            .get_project_for_file(&absolute_file_path)
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_PARAMS,
                    format!(
                        "File {} not found in any project in the workspace manager",
                        absolute_file_path
                    ),
                    None,
                )
            })?;

        let database_path = project_info.database_path;
        let mut relative_file_path = absolute_file_path.replace(&project_info.project_path, "");
        // Remove leading slash if present
        if relative_file_path.starts_with('/') {
            relative_file_path = relative_file_path[1..].to_string();
        }

        let tool_input = Self {
            definition_name,
            database_path,
            project_path: project_info.project_path.into(),
            relative_file_path,
            surrounding_lines: input
                .get_u64_optional(SURROUNDING_LINES_FIELD)
                .unwrap_or(DEFAULT_SURROUNDING_LINES)
                .clamp(MIN_SURROUNDING_LINES, MAX_SURROUNDING_LINES),
            offset: input
                .get_u64_optional(OFFSET_FIELD)
                .unwrap_or(DEFAULT_OFFSET),
            limit: input
                .get_u64_optional(LIMIT_FIELD)
                .unwrap_or(DEFAULT_LIMIT)
                .clamp(MIN_LIMIT, MAX_LIMIT),
        };

        Ok(tool_input)
    }
}
