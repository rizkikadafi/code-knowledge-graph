use std::path::PathBuf;
use std::sync::Arc;

use crate::tools::get_references::input::GetReferencesToolInput;
use crate::tools::get_references::output::GetReferencesToolOutput;
use database::querying::{QueryLibrary, QueryingService};
use rmcp::model::ErrorCode;

pub struct GetReferencesService {
    querying_service: Arc<dyn QueryingService>,
}

impl GetReferencesService {
    pub fn new(querying_service: Arc<dyn QueryingService>) -> Self {
        Self { querying_service }
    }

    pub fn get_references(
        &self,
        input: GetReferencesToolInput,
    ) -> Result<GetReferencesToolOutput, rmcp::ErrorData> {
        let mut result = self
            .querying_service
            .execute_query(
                input.database_path.clone(),
                "MATCH (d:DefinitionNode) return d.name, d.primary_file_path".to_string(),
                serde_json::Map::new(),
            )
            .unwrap();
        while let Some(row) = result.next() {
            println!(
                "row: {:?} {:?}",
                row.get_string_value(0).unwrap(),
                row.get_string_value(1).unwrap()
            );
        }

        let definition_nodes = self.find_definition_nodes(
            &input.database_path,
            &input.definition_name,
            &input.relative_file_path,
        )?;

        println!("definition_nodes: {:?}", definition_nodes);

        let definition_references_query = "
            MATCH (s:DefinitionNode)<-[r:DEFINITION_RELATIONSHIPS]-(t:DefinitionNode)
            WHERE s.id IN $definition_nodes and r.type in $reference_types
            RETURN t.name as name, t.primary_file_path as primary_file_path
        ";

        let mut params = serde_json::Map::new();
        params.insert(
            "definition_nodes".to_string(),
            serde_json::Value::Array(
                definition_nodes
                    .iter()
                    .map(|node| serde_json::Value::Number(node.to_string().parse().unwrap()))
                    .collect(),
            ),
        );
        params.insert(
            "reference_types".to_string(),
            serde_json::Value::Array(
                self.get_reference_relationship_type_ids()
                    .iter()
                    .map(|id| serde_json::Value::Number(id.to_string().parse().unwrap()))
                    .collect(),
            ),
        );

        let mut defnition_references = self
            .querying_service
            .execute_query(
                input.database_path,
                definition_references_query.to_string(),
                params,
            )
            .map_err(|e| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    format!("Could not execute definition references query: {e}."),
                    None,
                )
            })?;

        while let Some(row) = defnition_references.next() {
            println!(
                "row: {:?} {:?}",
                row.get_string_value(0).unwrap(),
                row.get_string_value(1).unwrap()
            );
        }

        todo!()
    }

    fn find_definition_nodes(
        &self,
        database_path: &PathBuf,
        definition_name: &str,
        file_path: &str,
    ) -> Result<Vec<u64>, rmcp::ErrorData> {
        let query = QueryLibrary::get_definitions_by_name_query();

        let mut params = serde_json::Map::new();
        params.insert(
            "name".to_string(),
            serde_json::Value::String(definition_name.to_string()),
        );
        params.insert(
            "file_path".to_string(),
            serde_json::Value::String(file_path.to_string()),
        );

        let mut result = self
            .querying_service
            .execute_query(database_path.clone(), query.query, params)
            .map_err(|e| {
                rmcp::ErrorData::new(
                    ErrorCode::INVALID_REQUEST,
                    format!("Could not execute definitions query: {e}."),
                    None,
                )
            })?;

        let mut result_vec = Vec::new();
        while let Some(row) = result.next() {
            result_vec.push(row.get_uint_value(0).unwrap());
        }

        Ok(result_vec)
    }

    fn get_reference_relationship_type_ids(&self) -> Vec<u8> {
        use database::graph::{RelationshipType, RelationshipTypeMapping};

        let mapping = RelationshipTypeMapping::new();
        vec![
            mapping.get_type_id(RelationshipType::Calls),
            mapping.get_type_id(RelationshipType::PropertyReference),
            mapping.get_type_id(RelationshipType::AmbiguouslyCalls),
        ]
    }
}
