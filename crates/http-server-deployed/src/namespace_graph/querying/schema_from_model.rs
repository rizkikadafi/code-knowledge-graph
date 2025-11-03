use crate::namespace_graph::data_model::{NAMESPACE_NODE_TABLES, NAMESPACE_RELATIONSHIP_TABLES};
use anyhow::Result;
use database::schema::types::KuzuDataType;
use serde::{Deserialize, Serialize};

/// Complete graph schema
#[derive(Debug, Serialize, Deserialize)]
pub struct GraphSchema {
    pub node_tables: Vec<NodeTableInfo>,
    pub relationship_tables: Vec<RelTableInfo>,
}

/// Information about a node table
#[derive(Debug, Serialize, Deserialize)]
pub struct NodeTableInfo {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_key: Option<String>,
    pub properties: Vec<PropertyInfo>,
}

/// Information about a relationship table
#[derive(Debug, Serialize, Deserialize)]
pub struct RelTableInfo {
    pub name: String,
    pub properties: Vec<PropertyInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_column: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_column: Option<String>,
}

/// Information about a property/column
#[derive(Debug, Serialize, Deserialize)]
pub struct PropertyInfo {
    pub name: String,
    pub data_type: String,
}

/// Generate schema from data_model.rs instead of querying Kuzu
/// This is more efficient, consistent, and LLM-friendly
pub fn get_schema_from_model() -> Result<GraphSchema> {
    let node_tables = NAMESPACE_NODE_TABLES
        .iter()
        .map(|table| {
            let properties = table
                .columns
                .iter()
                .map(|col| PropertyInfo {
                    name: col.name.to_string(),
                    data_type: format_data_type(&col.data_type),
                })
                .collect();

            NodeTableInfo {
                name: table.name.to_string(),
                primary_key: table.get_primary_key().map(|pk| pk.to_string()),
                properties,
            }
        })
        .collect();

    let relationship_tables = NAMESPACE_RELATIONSHIP_TABLES
        .iter()
        .map(|rel_table| {
            let properties = rel_table
                .columns
                .iter()
                .map(|col| PropertyInfo {
                    name: col.name.to_string(),
                    data_type: format_data_type(&col.data_type),
                })
                .collect();

            // Extract from/to information from the first from_to_pair
            let (from_table, to_table) = rel_table
                .from_to_pairs
                .first()
                .map(|(from, to)| (Some(from.name.to_string()), Some(to.name.to_string())))
                .unwrap_or((None, None));
            let (from_column, to_column) = rel_table
                .from_to_pairs
                .first()
                .map(|(from, to)| {
                    (
                        Some(format!("from_{}", from.name)),
                        Some(format!("to_{}", to.name)),
                    )
                })
                .unwrap_or((None, None));

            let stored_direction = match (&from_table, &to_table) {
                (Some(from), Some(to)) => Some(format!("{from} → {to}")),
                _ => None,
            };

            RelTableInfo {
                name: rel_table.name.to_string(),
                properties,
                from_table: from_table.clone(),
                to_table: to_table.clone(),
                stored_direction,
                from_column,
                to_column,
            }
        })
        .collect();

    Ok(GraphSchema {
        node_tables,
        relationship_tables,
    })
}

impl GraphSchema {
    /// Render schema in a human-readable Markdown format for LLM consumption.
    pub fn to_markdown(&self) -> String {
        use std::fmt::Write;

        let mut output = String::new();

        writeln!(&mut output, "# Knowledge Graph Schema").ok();
        writeln!(
            &mut output,
            "This summary reflects the ClickHouse-backed namespace graph. Use the stored directions when traversing relationships.\n"
        )
        .ok();

        writeln!(
            &mut output,
            "## Node Tables ({} total)\n",
            self.node_tables.len()
        )
        .ok();

        for table in &self.node_tables {
            writeln!(&mut output, "### {}\n", table.name).ok();
            if let Some(pk) = &table.primary_key {
                writeln!(&mut output, "- Primary key: `{}`", pk).ok();
            }
            writeln!(&mut output, "- Columns:").ok();
            for prop in &table.properties {
                writeln!(&mut output, "  - `{}` `{}`", prop.name, prop.data_type).ok();
            }
            output.push('\n');
        }

        writeln!(
            &mut output,
            "## Relationship Tables ({} total)\n",
            self.relationship_tables.len()
        )
        .ok();

        for rel in &self.relationship_tables {
            writeln!(&mut output, "### {}\n", rel.name).ok();
            if let Some(direction) = rel.stored_direction.as_deref() {
                writeln!(&mut output, "- Stored direction: {}", direction).ok();
            }
            if let (Some(from), Some(to)) = (&rel.from_table, &rel.to_table) {
                writeln!(&mut output, "- From table: `{}` → To table: `{}`", from, to).ok();
                writeln!(
                    &mut output,
                    "- Traversal: from `{}` use `direction='outgoing'`; from `{}` use `direction='incoming'`.",
                    from,
                    to
                )
                .ok();
            }
            if let Some(from_col) = rel.from_column.as_deref() {
                writeln!(&mut output, "- Source column: `{}`", from_col).ok();
            }
            if let Some(to_col) = rel.to_column.as_deref() {
                writeln!(&mut output, "- Target column: `{}`", to_col).ok();
            }
            if rel.properties.is_empty() {
                writeln!(&mut output, "- Columns: (none)").ok();
            } else {
                writeln!(&mut output, "- Columns:").ok();
                for prop in &rel.properties {
                    writeln!(&mut output, "  - `{}` `{}`", prop.name, prop.data_type).ok();
                }
            }
            output.push('\n');
        }

        output.trim_end().to_string()
    }
}

/// Format KuzuDataType for LLM-friendly output
fn format_data_type(data_type: &KuzuDataType) -> String {
    match data_type {
        KuzuDataType::String => "STRING".to_string(),
        KuzuDataType::Int32 => "INT32".to_string(),
        KuzuDataType::Int64 => "INT64".to_string(),
        KuzuDataType::UInt32 => "UINT32".to_string(),
        KuzuDataType::UInt8 => "UINT8".to_string(),
        KuzuDataType::Float => "FLOAT".to_string(),
        KuzuDataType::Double => "DOUBLE".to_string(),
        KuzuDataType::Boolean => "BOOL".to_string(),
        KuzuDataType::Date => "DATE".to_string(),
        KuzuDataType::Timestamp => "TIMESTAMP".to_string(),
        KuzuDataType::StringArray => "STRING[]".to_string(),
        KuzuDataType::Int64Array => "INT64[]".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schema_generation() {
        let schema = get_schema_from_model().unwrap();

        // Verify we have the expected node tables
        assert!(schema.node_tables.len() > 0);

        // Check for key tables
        let group_table = schema
            .node_tables
            .iter()
            .find(|t| t.name == "gl_group")
            .expect("gl_group table should exist");
        assert_eq!(group_table.primary_key.as_deref(), Some("group_id"));
        assert!(group_table.properties.iter().any(|p| p.name == "group_id"));
        assert!(group_table.properties.iter().any(|p| p.name == "full_path"));

        let user_table = schema
            .node_tables
            .iter()
            .find(|t| t.name == "gl_user")
            .expect("gl_user table should exist");
        assert!(user_table.properties.iter().any(|p| p.name == "id"));
        assert!(user_table.properties.iter().any(|p| p.name == "username"));

        // Verify relationships
        assert!(schema.relationship_tables.len() > 0);

        let authored_issue = schema
            .relationship_tables
            .iter()
            .find(|r| r.name == "AUTHORED_ISSUE")
            .expect("AUTHORED_ISSUE relationship should exist");
        assert_eq!(authored_issue.from_table, Some("gl_user".to_string()));
        assert_eq!(authored_issue.to_table, Some("gl_issue".to_string()));
        assert_eq!(
            authored_issue.stored_direction.as_deref(),
            Some("gl_user → gl_issue")
        );
        assert_eq!(authored_issue.from_column.as_deref(), Some("from_gl_user"));
        assert_eq!(authored_issue.to_column.as_deref(), Some("to_gl_issue"));
    }

    #[test]
    fn test_schema_is_compact() {
        let schema = get_schema_from_model().unwrap();
        let json = serde_json::to_string(&schema).unwrap();

        // Schema should be reasonably compact (adjust threshold as needed)
        // This is just to ensure we're not generating unnecessarily verbose output
        assert!(
            json.len() < 50000,
            "Schema JSON should be compact for LLM token efficiency"
        );
    }

    #[test]
    fn test_schema_markdown_contains_direction_info() {
        let schema = get_schema_from_model().unwrap();
        let markdown = schema.to_markdown();

        assert!(markdown.contains("## Relationship Tables"));
        assert!(markdown.contains("PARENT_GROUP"));
        assert!(markdown.contains("Stored direction"));
        assert!(markdown.contains("Source column"));
        assert!(markdown.contains("direction='incoming'"));
    }
}
