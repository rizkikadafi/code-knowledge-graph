use anyhow::{Error, Result};
use database::{DatabaseConnection, DatabaseResult, DatabaseRow};
use serde_json::Map;
use std::sync::Arc;
use workspace_manager::WorkspaceManager;

pub struct QueryingService {
    connection: Box<dyn DatabaseConnection>,
    workspace_manager: Arc<WorkspaceManager>,
}

impl QueryingService {
    pub fn new(
        connection: Box<dyn DatabaseConnection>,
        workspace_manager: Arc<WorkspaceManager>,
    ) -> Self {
        Self {
            connection,
            workspace_manager,
        }
    }

    pub fn execute_query(
        &self,
        project_path: &str,
        query: &str,
        params: Map<String, serde_json::Value>,
    ) -> Result<Box<dyn DatabaseResult>, Error> {
        let project = self.workspace_manager.get_project_for_path(project_path);

        if project.is_none() {
            return Err(Error::msg(format!(
                "Project not found for path: {project_path}"
            )));
        }

        self.connection.query(
            project.unwrap().database_path.to_str().unwrap(),
            query,
            params,
        )
    }

    pub fn execute_query_json(
        &self,
        project_path: &str,
        query: &str,
        params: Map<String, serde_json::Value>,
    ) -> Result<serde_json::Value, Error> {
        let mut result = self.execute_query(project_path, query, params)?;
        let mut rows = Vec::new();

        while let Some(row) = result.next() {
            let json = self.to_json_value(result.get_column_names(), row.as_ref());

            if json.is_err() {
                break;
            }

            rows.push(json.unwrap());
        }

        Ok(serde_json::json!(rows))
    }

    fn to_json_value(
        &self,
        column_names: Vec<String>,
        row: &dyn DatabaseRow,
    ) -> Result<serde_json::Value, Error> {
        let mut json = serde_json::Map::new();

        for i in 0..column_names.len() {
            let value = row.get_string_value(i);

            if value.is_err() {
                break;
            }

            json.insert(
                column_names[i].clone(),
                serde_json::Value::String(value.unwrap()),
            );
        }

        Ok(serde_json::Value::Object(json))
    }
}
