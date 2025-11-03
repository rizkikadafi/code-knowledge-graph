use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The main tool call structure that LLMs will use to query the graph
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct GraphToolCall {
    /// Type of query: traversal, aggregation, path_finding, pattern
    pub query_type: QueryType,

    /// Nodes to match in the query
    pub nodes: Vec<NodeSelector>,

    /// Relationships between nodes
    #[serde(default)]
    pub relationships: Vec<RelationshipSelector>,

    /// Aggregations to perform (for aggregation queries)
    #[serde(default)]
    pub aggregations: Vec<Aggregation>,

    /// Path finding configuration (for path queries)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathConfig>,

    /// Optional limit on results
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,

    /// Optional ordering
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_by: Option<OrderBy>,

    /// Optional ordering for aggregation outputs
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aggregation_sort: Option<AggregationSort>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum QueryType {
    Traversal,
    Aggregation,
    PathFinding,
    Pattern,
}

/// Represents a node in the graph query
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct NodeSelector {
    /// Variable identifier for this node (e.g., "i", "mr", "user")
    pub id: String,

    /// Label/type of the node (e.g., "Issue", "MergeRequest", "User")
    /// If None, matches any node type
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<NodeLabel>,

    /// Property filters - supports both simple equality and advanced operators
    /// Simple: {"state": "opened"}
    /// Advanced: {"created_at": {"op": "gte", "value": "2024-01-01"}}
    #[serde(default)]
    pub filters: HashMap<String, Filter>,

    /// Specific node IDs to filter by
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_ids: Option<Vec<i64>>,

    /// ID range filter
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_range: Option<IdRange>,

    /// Which property to use as ID (default: "id")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_property: Option<String>,
}

/// GitLab entity labels - synchronized with data_model.rs NAMESPACE_NODE_TABLES
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum NodeLabel {
    Group,
    Project,
    Branch,
    User,
    Issue,
    IssueDescription,
    IssueNote,
    MergeRequest,
    MrDescription,
    MrNote,
    Epic,
    EpicDescription,
    CiPipeline,
    CiStage,
    CiJob,
    CiPipelineVariable,
    CiRunner,
    CiRunnerMachine,
    Vulnerability,
    VulnerabilityFinding,
    VulnerabilityScanner,
    VulnerabilityIdentifier,
    VulnerabilityFeedback,
}

impl NodeLabel {
    /// Returns the Kuzu table name for this label
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeLabel::Group => "gl_group",
            NodeLabel::Project => "gl_project",
            NodeLabel::Branch => "gl_branch",
            NodeLabel::User => "gl_user",
            NodeLabel::Issue => "gl_issue",
            NodeLabel::IssueDescription => "gl_issue_description",
            NodeLabel::IssueNote => "gl_issue_note",
            NodeLabel::MergeRequest => "gl_mr",
            NodeLabel::MrDescription => "gl_mr_description",
            NodeLabel::MrNote => "gl_mr_note",
            NodeLabel::Epic => "gl_epic",
            NodeLabel::EpicDescription => "gl_epic_description",
            NodeLabel::CiPipeline => "gl_ci_pipeline",
            NodeLabel::CiStage => "gl_ci_stage",
            NodeLabel::CiJob => "gl_ci_job",
            NodeLabel::CiPipelineVariable => "gl_ci_pipeline_variable",
            NodeLabel::CiRunner => "gl_ci_runner",
            NodeLabel::CiRunnerMachine => "gl_ci_runner_machine",
            NodeLabel::Vulnerability => "gl_vulnerability",
            NodeLabel::VulnerabilityFinding => "gl_vulnerability_finding",
            NodeLabel::VulnerabilityScanner => "gl_vulnerability_scanner",
            NodeLabel::VulnerabilityIdentifier => "gl_vulnerability_identifier",
            NodeLabel::VulnerabilityFeedback => "gl_vulnerability_feedback",
        }
    }

    /// Parse from string - accepts both the enum name and the table name
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "Group" | "gl_group" => Some(NodeLabel::Group),
            "Project" | "gl_project" => Some(NodeLabel::Project),
            "Branch" | "gl_branch" => Some(NodeLabel::Branch),
            "User" | "gl_user" => Some(NodeLabel::User),
            "Issue" | "gl_issue" => Some(NodeLabel::Issue),
            "IssueDescription" | "gl_issue_description" => Some(NodeLabel::IssueDescription),
            "IssueNote" | "gl_issue_note" => Some(NodeLabel::IssueNote),
            "MergeRequest" | "gl_mr" => Some(NodeLabel::MergeRequest),
            "MrDescription" | "gl_mr_description" => Some(NodeLabel::MrDescription),
            "MrNote" | "gl_mr_note" => Some(NodeLabel::MrNote),
            "Epic" | "gl_epic" => Some(NodeLabel::Epic),
            "EpicDescription" | "gl_epic_description" => Some(NodeLabel::EpicDescription),
            "CiPipeline" | "gl_ci_pipeline" => Some(NodeLabel::CiPipeline),
            "CiStage" | "gl_ci_stage" => Some(NodeLabel::CiStage),
            "CiJob" | "gl_ci_job" => Some(NodeLabel::CiJob),
            "CiPipelineVariable" | "gl_ci_pipeline_variable" => Some(NodeLabel::CiPipelineVariable),
            "CiRunner" | "gl_ci_runner" => Some(NodeLabel::CiRunner),
            "CiRunnerMachine" | "gl_ci_runner_machine" => Some(NodeLabel::CiRunnerMachine),
            "Vulnerability" | "gl_vulnerability" => Some(NodeLabel::Vulnerability),
            "VulnerabilityFinding" | "gl_vulnerability_finding" => {
                Some(NodeLabel::VulnerabilityFinding)
            }
            "VulnerabilityScanner" | "gl_vulnerability_scanner" => {
                Some(NodeLabel::VulnerabilityScanner)
            }
            "VulnerabilityIdentifier" | "gl_vulnerability_identifier" => {
                Some(NodeLabel::VulnerabilityIdentifier)
            }
            "VulnerabilityFeedback" | "gl_vulnerability_feedback" => {
                Some(NodeLabel::VulnerabilityFeedback)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum FilterValue {
    Int64(i64),
    String(String),
    Boolean(bool),
    List(Vec<FilterValue>),
}

/// Advanced filter operators for property matching
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", content = "value", rename_all = "lowercase")]
pub enum PropertyFilter {
    /// Equality: property = value
    Eq(FilterValue),

    /// Greater than: property > value
    Gt(FilterValue),

    /// Less than: property < value
    Lt(FilterValue),

    /// Greater than or equal: property >= value
    Gte(FilterValue),

    /// Less than or equal: property <= value
    Lte(FilterValue),

    /// In list: property IN [values]
    In(Vec<FilterValue>),

    /// String contains (case-insensitive in Kuzu)
    Contains(String),

    /// String starts with
    #[serde(rename = "starts_with")]
    StartsWith(String),

    /// String ends with
    #[serde(rename = "ends_with")]
    EndsWith(String),

    /// Is null
    #[serde(rename = "is_null")]
    IsNull,

    /// Is not null
    #[serde(rename = "is_not_null")]
    IsNotNull,
}

/// Unified filter that supports both simple equality and advanced operators
/// This maintains backward compatibility with existing simple filters
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Filter {
    /// Simple value = equality filter (backward compatible)
    /// Example: {"state": "opened"}
    Simple(FilterValue),

    /// Advanced operator-based filter
    /// Example: {"created_at": {"op": "gte", "value": "2024-01-01"}}
    Advanced(PropertyFilter),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IdRange {
    pub start: i64,
    pub end: i64,
}

/// Represents a relationship traversal
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RelationshipSelector {
    /// Relationship type(s) - supports wildcards
    #[serde(rename = "type")]
    pub rel_type: RelationshipType,

    /// Source node variable ID
    pub from: String,

    /// Target node variable ID
    pub to: String,

    /// Minimum hops (default: 1)
    #[serde(default = "default_min_hops")]
    pub min_hops: u32,

    /// Maximum hops (default: 1)
    #[serde(default = "default_max_hops")]
    pub max_hops: u32,

    /// Direction: outgoing, incoming, both
    #[serde(default)]
    pub direction: Direction,

    /// Optional filters on relationship properties
    #[serde(default)]
    pub filters: HashMap<String, Filter>,
}

fn default_min_hops() -> u32 {
    1
}

fn default_max_hops() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum RelationshipType {
    Single(String),
    Multiple(Vec<String>),
    Wildcard, // Represented as "*" in JSON
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
    Outgoing,
    Incoming,
    Both,
}

/// Aggregation function
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Aggregation {
    /// Aggregation function: count, sum, avg, min, max, collect
    pub function: AggFunction,

    /// Node variable to aggregate over
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,

    /// Node variable to group by (optional - if None, aggregates all matching nodes)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_by: Option<String>,

    /// Property to aggregate (for sum, avg, min, max)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub property: Option<String>,

    /// Optional alias for the aggregation output
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AggFunction {
    Count,
    Sum,
    Avg,
    Min,
    Max,
    Collect,
}

impl AggFunction {
    pub fn as_str(&self) -> &'static str {
        match self {
            AggFunction::Count => "count",
            AggFunction::Sum => "sum",
            AggFunction::Avg => "avg",
            AggFunction::Min => "min",
            AggFunction::Max => "max",
            AggFunction::Collect => "collect",
        }
    }
}

/// Path finding configuration
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PathConfig {
    /// Path type: shortest, all_shortest, any
    #[serde(rename = "type")]
    pub path_type: PathType,

    /// Source node variable
    pub from: String,

    /// Target node variable
    pub to: String,

    /// Maximum path depth
    pub max_depth: u32,

    /// Optional relationship types to traverse
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rel_types: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PathType {
    Shortest,
    AllShortest,
    Any,
}

/// Result ordering
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OrderBy {
    pub node: String,
    pub property: String,
    #[serde(default)]
    pub direction: OrderDirection,
}

/// Aggregation sorting (refers to aggregation index within the request)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AggregationSort {
    pub agg_index: usize,
    #[serde(default)]
    pub direction: OrderDirection,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum OrderDirection {
    #[default]
    ASC,
    DESC,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deserialize_simple_traversal() {
        let json = r#"{
            "query_type": "traversal",
            "nodes": [
                {
                    "id": "i",
                    "label": "Issue",
                    "filters": {
                        "state": "opened"
                    }
                },
                {
                    "id": "p",
                    "label": "Project"
                }
            ],
            "relationships": [
                {
                    "type": "BELONGS_TO",
                    "from": "i",
                    "to": "p"
                }
            ]
        }"#;

        let tool_call: GraphToolCall = serde_json::from_str(json).unwrap();
        assert_eq!(tool_call.query_type, QueryType::Traversal);
        assert_eq!(tool_call.nodes.len(), 2);
        assert_eq!(tool_call.relationships.len(), 1);
    }

    #[test]
    fn test_deserialize_with_node_ids() {
        let json = r#"{
            "query_type": "traversal",
            "nodes": [
                {
                    "id": "i",
                    "label": "Issue",
                    "node_ids": [100, 200, 300]
                }
            ],
            "relationships": []
        }"#;

        let tool_call: GraphToolCall = serde_json::from_str(json).unwrap();
        let node = &tool_call.nodes[0];
        assert_eq!(node.node_ids, Some(vec![100, 200, 300]));
    }

    #[test]
    fn test_deserialize_aggregation() {
        let json = r#"{
            "query_type": "aggregation",
            "nodes": [
                {
                    "id": "i",
                    "label": "Issue"
                },
                {
                    "id": "p",
                    "label": "Project"
                }
            ],
            "relationships": [
                {
                    "type": "BELONGS_TO",
                    "from": "i",
                    "to": "p"
                }
            ],
            "aggregations": [
                {
                    "function": "count",
                    "target": "i",
                    "group_by": "p"
                }
            ]
        }"#;

        let tool_call: GraphToolCall = serde_json::from_str(json).unwrap();
        assert_eq!(tool_call.query_type, QueryType::Aggregation);
        assert_eq!(tool_call.aggregations.len(), 1);
        assert_eq!(tool_call.aggregations[0].function, AggFunction::Count);
    }

    #[test]
    fn test_deserialize_path_finding() {
        let json = r#"{
            "query_type": "path_finding",
            "nodes": [
                {
                    "id": "start",
                    "label": "Issue",
                    "node_ids": [100]
                },
                {
                    "id": "end",
                    "label": "Issue",
                    "node_ids": [200]
                }
            ],
            "path": {
                "type": "shortest",
                "from": "start",
                "to": "end",
                "max_depth": 5
            },
            "relationships": []
        }"#;

        let tool_call: GraphToolCall = serde_json::from_str(json).unwrap();
        assert_eq!(tool_call.query_type, QueryType::PathFinding);
        assert!(tool_call.path.is_some());
        let path = tool_call.path.unwrap();
        assert_eq!(path.path_type, PathType::Shortest);
        assert_eq!(path.max_depth, 5);
    }

    #[test]
    fn test_deserialize_variable_length_relationship() {
        let json = r#"{
            "query_type": "traversal",
            "nodes": [
                {
                    "id": "start",
                    "label": "Issue",
                    "node_ids": [100]
                },
                {
                    "id": "blocked",
                    "label": "Issue"
                }
            ],
            "relationships": [
                {
                    "type": "BLOCKS",
                    "from": "start",
                    "to": "blocked",
                    "min_hops": 1,
                    "max_hops": 3
                }
            ]
        }"#;

        let tool_call: GraphToolCall = serde_json::from_str(json).unwrap();
        let rel = &tool_call.relationships[0];
        assert_eq!(rel.min_hops, 1);
        assert_eq!(rel.max_hops, 3);
    }
}
