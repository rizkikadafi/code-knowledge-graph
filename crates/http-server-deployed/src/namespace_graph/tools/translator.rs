use super::schema::GraphToolCall;
use crate::namespace_graph::brahmand_query_engine::{build_clickhouse_query, ClickHouseQuery};
use anyhow::Result;

/// Translates LLM tool calls into ClickHouse SQL queries
#[derive(Debug, Default)]
pub struct ToolTranslator;

impl ToolTranslator {
    pub fn new() -> Self {
        Self
    }

    pub fn translate(&self, tool_call: &GraphToolCall) -> Result<ClickHouseQuery> {
        build_clickhouse_query(tool_call)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::namespace_graph::brahmand_query_engine::QueryDescription;
    use crate::namespace_graph::tools::schema::{
        AggFunction, Aggregation, Direction, GraphToolCall, NodeLabel, NodeSelector, OrderBy,
        OrderDirection, QueryType, RelationshipSelector, RelationshipType,
    };
    use std::collections::HashMap;

    fn traversal_fixture() -> GraphToolCall {
        GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "issue".into(),
                    label: Some(NodeLabel::Issue),
                    filters: [(
                        "state".into(),
                        crate::namespace_graph::tools::schema::Filter::Simple(
                            crate::namespace_graph::tools::schema::FilterValue::String(
                                "opened".into(),
                            ),
                        ),
                    )]
                    .into_iter()
                    .collect(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "project".into(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![RelationshipSelector {
                rel_type: RelationshipType::Single("BELONGS_TO".into()),
                from: "issue".into(),
                to: "project".into(),
                min_hops: 1,
                max_hops: 1,
                direction: Direction::Outgoing,
                filters: HashMap::new(),
            }],
            aggregations: Vec::new(),
            path: None,
            limit: Some(25),
            order_by: Some(OrderBy {
                node: "issue".into(),
                property: "created_at".into(),
                direction: OrderDirection::DESC,
            }),
            aggregation_sort: None,
        }
    }

    #[test]
    fn translates_simple_traversal() {
        let translator = ToolTranslator::new();
        let result = translator.translate(&traversal_fixture()).unwrap();

        assert!(result.sql.contains("FROM gl_issue AS issue"));
        assert!(result.sql.contains("ISSUE_IN_PROJECT"));
        assert!(result.sql.contains("INNER JOIN"));
        assert!(matches!(result.description, QueryDescription::Traversal));
    }

    #[test]
    fn translates_aggregation() {
        let mut call = traversal_fixture();
        call.query_type = QueryType::Aggregation;
        call.aggregations = vec![Aggregation {
            function: AggFunction::Count,
            target: Some("issue".into()),
            group_by: Some("project".into()),
            property: None,
            alias: None,
        }];
        let translator = ToolTranslator::new();
        let result = translator.translate(&call).unwrap();

        assert!(result.sql.contains("issue_count"));
        assert!(matches!(result.description, QueryDescription::Aggregation));
    }

    #[test]
    fn translates_multi_relationship_union() {
        let mut call = traversal_fixture();
        call.nodes.push(NodeSelector {
            id: "other_issue".into(),
            label: Some(NodeLabel::Issue),
            filters: HashMap::new(),
            node_ids: None,
            id_range: None,
            id_property: None,
        });
        call.relationships = vec![RelationshipSelector {
            rel_type: RelationshipType::Multiple(vec!["BLOCKS".into(), "RELATES_TO".into()]),
            from: "issue".into(),
            to: "other_issue".into(),
            min_hops: 1,
            max_hops: 1,
            direction: Direction::Outgoing,
            filters: HashMap::new(),
        }];

        let translator = ToolTranslator::new();
        let result = translator.translate(&call).unwrap();

        assert!(result.sql.contains("UNION ALL"));
        assert!(matches!(result.description, QueryDescription::Traversal));
    }

    #[test]
    fn translates_variable_length_traversal() {
        let mut call = traversal_fixture();
        call.relationships[0].max_hops = 3;

        let translator = ToolTranslator::new();
        let result = translator.translate(&call).unwrap();

        assert!(result.sql.contains("EXISTS"));
        assert!(result.sql.contains("JOIN ISSUE_IN_PROJECT"));
    }
    #[test]
    fn translates_path() {
        let mut call = traversal_fixture();
        call.query_type = QueryType::PathFinding;
        call.path = Some(crate::namespace_graph::tools::schema::PathConfig {
            path_type: crate::namespace_graph::tools::schema::PathType::Shortest,
            from: "issue".into(),
            to: "project".into(),
            max_depth: 3,
            rel_types: Some(vec!["BELONGS_TO".into()]),
        });

        let translator = ToolTranslator::new();
        let result = translator.translate(&call).unwrap();

        assert!(result.sql.contains("WITH RECURSIVE"));
        assert!(matches!(result.description, QueryDescription::Path));
    }
}
