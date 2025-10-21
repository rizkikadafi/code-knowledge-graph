use server_common::project_resolution_trait::ProjectResolver;
use server_common::project_resolver::ProjectResolverParams;
use rmcp::model::{ErrorCode, JsonObject};
use std::{path::PathBuf, sync::Arc};

use crate::tools::types::KnowledgeGraphToolInput;

use super::constants::{DEFINITIONS_FIELD, FILE_PATH_FIELD, NAMES_FIELD};

#[derive(Debug, Clone)]
pub struct DefinitionRequest {
    pub name: String,
    pub database_path: PathBuf,
    pub relative_file_path: String,
    pub project_root: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ReadDefinitionsToolInput {
    pub definition_requests: Vec<DefinitionRequest>,
}

impl ReadDefinitionsToolInput {
    pub async fn new(
        object: JsonObject,
        project_resolver: &Arc<dyn ProjectResolver>,
    ) -> Result<Self, rmcp::ErrorData> {
        let input = KnowledgeGraphToolInput {
            params: object.clone(),
        };

        // Get the definitions array
        let definitions_array = input
            .params
            .get(DEFINITIONS_FIELD)
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_PARAMS,
                    "Missing or invalid 'definitions' array.".to_string(),
                    None,
                )
            })?;

        if definitions_array.is_empty() {
            return Err(rmcp::ErrorData::new(
                ErrorCode::INVALID_PARAMS,
                "Definitions array cannot be empty.".to_string(),
                None,
            ));
        }

        let mut definition_requests = Vec::new();
        for (index, def_value) in definitions_array.iter().enumerate() {
            let def_object = def_value.as_object().ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_PARAMS,
                    format!("Definition at index {index} must be an object."),
                    None,
                )
            })?;

            let names_array = def_object
                .get(NAMES_FIELD)
                .and_then(|v| v.as_array())
                .ok_or_else(|| {
                    rmcp::ErrorData::new(
                        ErrorCode::INVALID_PARAMS,
                        format!("Missing or invalid 'names' array in definition at index {index}."),
                        None,
                    )
                })?;

            if names_array.is_empty() {
                return Err(rmcp::ErrorData::new(
                    ErrorCode::INVALID_PARAMS,
                    format!("Names array cannot be empty at index {index}."),
                    None,
                ));
            }

            let input_file_path = def_object
                .get(FILE_PATH_FIELD)
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    rmcp::ErrorData::new(
                        ErrorCode::INVALID_PARAMS,
                        format!(
                            "Missing or invalid 'file_path' field in definition at index {index}."
                        ),
                        None,
                    )
                })?
                .to_string();

            // Extract project_id and branch from the definition object
            let project_id = def_object
                .get("project_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let branch = def_object
                .get("branch")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            // Resolve project using ProjectResolver
            let resolver_params = ProjectResolverParams {
                project_id,
                branch,
            };

            let resolved = project_resolver
                .resolve_project(&resolver_params)
                .await
                .map_err(|e| {
                    rmcp::ErrorData::new(
                        ErrorCode::INVALID_REQUEST,
                        format!("Failed to resolve project at index {index}: {e}"),
                        None,
                    )
                })?;

            let database_path = resolved.database_path;
            let relative_file_path = input_file_path;

            // Get project root from locator
            let project_root = resolved.locator.local_root.clone().ok_or_else(|| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    format!("Project root not available for project at index {index}"),
                    None,
                )
            })?;

            // Create a DefinitionRequest for each name in the names array
            for (name_index, name_value) in names_array.iter().enumerate() {
                let name = name_value.as_str().ok_or_else(|| {
                    rmcp::ErrorData::new(
                        ErrorCode::INVALID_PARAMS,
                        format!(
                            "Name at index {name_index} in names array at definition index {index} must be a string."
                        ),
                        None,
                    )
                })?.to_string();

                if name.is_empty() {
                    return Err(rmcp::ErrorData::new(
                        ErrorCode::INVALID_PARAMS,
                        format!(
                            "Definition name cannot be empty at name index {name_index} in definition index {index}."
                        ),
                        None,
                    ));
                }

                definition_requests.push(DefinitionRequest {
                    name,
                    database_path: database_path.clone(),
                    relative_file_path: relative_file_path.clone(),
                    project_root: project_root.clone(),
                });
            }
        }

        Ok(Self {
            definition_requests,
        })
    }
}
