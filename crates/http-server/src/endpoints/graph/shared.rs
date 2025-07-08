use crate::endpoints::shared::StatusResponse;
use database::querying::QueryResultRow;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use ts_rs::TS;

#[derive(Serialize, Deserialize, TS, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct DirectoryNodeProperties {
    pub path: String,
    pub absolute_path: String,
    pub repository_name: String,
}

#[derive(Serialize, Deserialize, TS, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct FileNodeProperties {
    pub path: String,
    pub absolute_path: String,
    pub repository_name: String,
    pub language: String,
    pub extension: String,
}

#[derive(Serialize, Deserialize, TS, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct DefinitionNodeProperties {
    pub path: String,
    pub fqn: String,
    pub definition_type: String,
    pub primary_line_number: i32,
    pub primary_start_byte: i64,
    pub primary_end_byte: i64,
    pub total_locations: i32,
}

#[derive(Serialize, Deserialize, TS, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct CustomNodeProperties {
    pub custom_node_type: String,
    pub name: String,
    #[ts(type = "Record<string, any>")]
    pub properties: HashMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize, TS, Debug, Clone)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
#[serde(tag = "node_type")]
pub enum TypedGraphNode {
    DirectoryNode {
        id: String,
        label: String,
        properties: DirectoryNodeProperties,
    },
    FileNode {
        id: String,
        label: String,
        properties: FileNodeProperties,
    },
    DefinitionNode {
        id: String,
        label: String,
        properties: DefinitionNodeProperties,
    },
    CustomNode {
        id: String,
        label: String,
        properties: CustomNodeProperties,
    },
}

impl TypedGraphNode {
    pub fn id(&self) -> &String {
        match self {
            TypedGraphNode::DirectoryNode { id, .. } => id,
            TypedGraphNode::FileNode { id, .. } => id,
            TypedGraphNode::DefinitionNode { id, .. } => id,
            TypedGraphNode::CustomNode { id, .. } => id,
        }
    }
}

#[derive(Serialize, Deserialize, TS, Default, Debug)]
#[ts(export, export_to = "../../../packages/gkg/src/api.ts")]
pub struct GraphRelationship {
    pub id: String,
    pub source: String,
    pub target: String,
    pub relationship_type: String,
    #[ts(type = "Record<string, any>")]
    pub properties: HashMap<String, serde_json::Value>,
}

#[derive(Debug)]
pub struct NodeData {
    pub id: String,
    pub node_type: String,
    pub name: String,
    pub path: String,
    pub absolute_path: String,
    pub repository_name: String,
    pub fqn: String,
    pub definition_type: String,
    pub language: String,
    pub extension: String,
    pub primary_line_number: i64,
    pub primary_start_byte: i64,
    pub primary_end_byte: i64,
    pub total_locations: i64,
}

pub fn extract_node_data(
    row: &dyn QueryResultRow,
    start_index: usize,
) -> Result<NodeData, Box<dyn std::error::Error>> {
    Ok(NodeData {
        id: row.get_string_value(start_index)?,
        node_type: row.get_string_value(start_index + 1)?,
        name: row.get_string_value(start_index + 2)?,
        path: row.get_string_value(start_index + 3)?,
        absolute_path: row.get_string_value(start_index + 4)?,
        repository_name: row.get_string_value(start_index + 5)?,
        fqn: row.get_string_value(start_index + 6)?,
        definition_type: row.get_string_value(start_index + 7)?,
        language: row.get_string_value(start_index + 8)?,
        extension: row.get_string_value(start_index + 9)?,
        primary_line_number: row.get_int_value(start_index + 10)?,
        primary_start_byte: row.get_int_value(start_index + 11)?,
        primary_end_byte: row.get_int_value(start_index + 12)?,
        total_locations: row.get_int_value(start_index + 13)?,
    })
}

pub fn create_typed_node(data: NodeData) -> Result<TypedGraphNode, Box<dyn std::error::Error>> {
    let label = if data.node_type == "DefinitionNode" && !data.fqn.is_empty() {
        data.fqn.clone()
    } else if data.node_type == "CustomNode" && !data.name.is_empty() {
        data.name.clone()
    } else {
        data.name.clone()
    };

    let node = match data.node_type.as_str() {
        "DirectoryNode" => TypedGraphNode::DirectoryNode {
            id: data.id,
            label,
            properties: DirectoryNodeProperties {
                path: data.path,
                absolute_path: data.absolute_path,
                repository_name: data.repository_name,
            },
        },
        "FileNode" => TypedGraphNode::FileNode {
            id: data.id,
            label,
            properties: FileNodeProperties {
                path: data.path,
                absolute_path: data.absolute_path,
                repository_name: data.repository_name,
                language: data.language,
                extension: data.extension,
            },
        },
        "DefinitionNode" => TypedGraphNode::DefinitionNode {
            id: data.id,
            label,
            properties: DefinitionNodeProperties {
                path: data.path,
                fqn: data.fqn,
                definition_type: data.definition_type,
                primary_line_number: data.primary_line_number as i32,
                primary_start_byte: data.primary_start_byte,
                primary_end_byte: data.primary_end_byte,
                total_locations: data.total_locations as i32,
            },
        },
        "CustomNode" => {
            // Parse properties from JSON string if present in data.extension (overloaded field)
            let mut properties = HashMap::new();
            if !data.extension.is_empty() {
                if let Ok(props) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&data.extension) {
                    properties = props;
                }
            }
            
            // Use definition_type as custom_node_type, fallback to "UNKNOWN" if empty
            let custom_node_type = if !data.definition_type.is_empty() {
                data.definition_type
            } else {
                "UNKNOWN".to_string()
            };
            
            TypedGraphNode::CustomNode {
                id: data.id,
                label,
                properties: CustomNodeProperties {
                    custom_node_type,
                    name: data.name,
                    properties,
                },
            }
        },
        node_type if node_type.starts_with("CustomNode_") => {
            // Parse properties from JSON string if present in data.extension (overloaded field)
            let mut properties = HashMap::new();
            if !data.extension.is_empty() {
                if let Ok(props) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&data.extension) {
                    properties = props;
                }
            }
            
            // Extract the custom node type from the label (e.g., "CustomNode_API_ENDPOINT" -> "API_ENDPOINT")
            let custom_node_type = node_type.strip_prefix("CustomNode_").unwrap_or(node_type).to_string();
            
            TypedGraphNode::CustomNode {
                id: data.id,
                label,
                properties: CustomNodeProperties {
                    custom_node_type,
                    name: data.name,
                    properties,
                },
            }
        },
        _ => TypedGraphNode::DirectoryNode {
            id: data.id,
            label,
            properties: DirectoryNodeProperties {
                path: data.path,
                absolute_path: data.absolute_path,
                repository_name: data.repository_name,
            },
        },
    };

    Ok(node)
}

#[macro_export]
macro_rules! decode_url_param {
    ($param:expr, $param_name:literal, $error_handler:expr) => {
        match urlencoding::decode($param) {
            Ok(decoded) => decoded.into_owned(),
            Err(_) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json($error_handler(
                        concat!("invalid_", $param_name, "_encoding").to_string(),
                    )),
                )
                    .into_response();
            }
        }
    };
}

pub fn create_error_response(status: String) -> StatusResponse {
    StatusResponse { status }
}
