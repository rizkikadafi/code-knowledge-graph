use serde::{Deserialize, Serialize};
use serde_json::json;

/// Tool definition for LLM consumption
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

/// Registry of available graph query tools
pub struct ToolRegistry;

impl ToolRegistry {
    /// Get all available tool definitions for LLM
    pub fn get_all_tools() -> Vec<ToolDefinition> {
        vec![
            Self::get_graph_schema(),
            Self::find_nodes(),
            Self::traverse_relationships(),
            Self::explore_neighborhood(),
            Self::find_paths(),
            Self::aggregate_nodes(),
        ]
    }

    /// Get the knowledge graph schema
    fn get_graph_schema() -> ToolDefinition {
        ToolDefinition {
            name: "get_graph_schema".to_string(),
            description: "Retrieve the complete schema of the knowledge graph from the data model. Returns all node types (tables) with their properties, and all relationship types connecting them. This is essential for understanding what data exists in the graph and how entities are connected. Use this first when exploring an unfamiliar graph to discover available node labels (e.g., gl_group, gl_project, gl_user, gl_issue, gl_mr, gl_epic, gl_branch) and relationship types (e.g., PROJECT_TO_GROUP, AUTHORED_ISSUE, CLOSES, ISSUE_IN_PROJECT, etc.). The schema is generated from the static data model definition.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            })
        }
    }

    /// Generic node finding
    fn find_nodes() -> ToolDefinition {
        ToolDefinition {
            name: "find_nodes".to_string(),
            description: "Find nodes in the graph by label (type) and property filters. This is the most flexible way to search for entities. You can filter by any combination of node properties like id, state, name, title, etc. Returns all matching nodes with their full property sets. Use this to find any type of entity in the graph: gl_group, gl_project, gl_user, gl_issue, gl_mr, gl_epic, gl_branch, and others. Always specify the node_label to narrow your search. Use get_graph_schema first to see all available node types.".to_string(),
            parameters: json!({
                "type": "object",
                "required": ["node_label"],
                "properties": {
                    "node_label": {
                        "type": "string",
                        "description": "The table name of nodes to find (e.g., 'gl_group', 'gl_project', 'gl_user', 'gl_issue', 'gl_mr', 'gl_epic', 'gl_branch'). IMPORTANT: Use the exact table names from the schema (gl_* prefix). Use get_graph_schema first to see all available node types."
                    },
                    "node_ids": {
                        "type": "array",
                        "items": {"type": "integer"},
                        "description": "Specific node IDs to retrieve. Use this when you know exact IDs."
                    },
                    "property_filters": {
                        "type": "object",
                        "additionalProperties": true,
                        "description": "Filter nodes by property values. SIMPLE FILTERS: Use property name as key and expected value directly. Example: {'state_id': 1, 'title': 'Bug fix'}. ADVANCED FILTERS: Use object with 'op' and 'value' fields. Supported operators: 'eq' (equal), 'gt' (greater than), 'lt' (less than), 'gte' (>=), 'lte' (<=), 'in' (value in list), 'contains' (string contains), 'starts_with', 'ends_with', 'is_null', 'is_not_null'. Example: {'created_at': {'op': 'gte', 'value': '2024-01-01'}, 'state_id': {'op': 'in', 'value': [1, 2]}}. NOTE: Do NOT use MongoDB-style operators like $ne, $gt, $lt - use the 'op' field syntax instead."
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Maximum number of nodes to return",
                        "default": 30,
                        "minimum": 1,
                        "maximum": 30
                    },
                    "order_by": {
                        "type": "object",
                        "properties": {
                            "property": {
                                "type": "string",
                                "description": "Property name to order by (e.g., 'id', 'created_at')"
                            },
                            "direction": {
                                "type": "string",
                                "enum": ["asc", "desc"],
                                "description": "Sort direction"
                            }
                        }
                    }
                }
            })
        }
    }

    /// Traverse relationships
    fn traverse_relationships() -> ToolDefinition {
        ToolDefinition {
            name: "traverse_relationships".to_string(),
            description: "Follow relationships between nodes to discover connected entities. Specify source nodes, relationship types to follow, and the target node labels you're looking for. Supports multi-hop traversal (variable-length paths) to explore indirect connections. Use this to answer questions like: 'What projects contain these issues?', 'Which users authored these merge requests?', 'What issues block this issue?', 'Show me the organization hierarchy', etc. This is the primary tool for navigating the graph structure.

MULTI-HOP CHAINS: To traverse A→B→C, provide multiple relationships in sequence. Each relationship creates the next hop.
Example: User→Issues→Projects: [{type: 'AUTHORED_ISSUE'}, {type: 'ISSUE_IN_PROJECT'}] generates (user:gl_user)-[:AUTHORED_ISSUE]->(issue:gl_issue)-[:ISSUE_IN_PROJECT]->(project:gl_project)
Example: Issue→Blockers→Authors: [{type: 'LINKED_TO'}, {type: 'AUTHORED_ISSUE', direction: 'incoming'}] generates (i1:gl_issue)-[:LINKED_TO]->(i2:gl_issue)<-[:AUTHORED_ISSUE]-(user:gl_user)
Example: User→Groups→Parent Groups: [{type: 'GROUP_MEMBER'}, {type: 'PARENT_GROUP'}] generates (user:gl_user)-[:GROUP_MEMBER]->(group:gl_group)-[:PARENT_GROUP]->(parent:gl_group)

VARIABLE-LENGTH: Use max_hops > 1 on a single relationship for indirect connections through repeated hops.
Example: Find all transitive blockers: {type: 'LINKED_TO', max_hops: 3} generates (issue)-[:LINKED_TO*1..3]->(blockers:gl_issue)

Available relationship types include: PROJECT_TO_GROUP, PARENT_GROUP, PROJECT_MEMBER, GROUP_MEMBER, AUTHORED_ISSUE, ASSIGNED_TO_ISSUE, AUTHORED_MR, ASSIGNED_TO_MR, CLOSES, ISSUE_IN_PROJECT, MR_TO_PROJECT, HAS_BRANCH, SOURCE_BRANCH, TARGET_BRANCH, PUSHED_TO_BRANCH, EPIC_TO_GROUP, PARENT_EPIC, EPIC_HAS_ISSUE, RELATED_EPIC, HAS_DESCRIPTION, NOTE_ON, AUTHORED_EPIC, ASSIGNED_TO_EPIC, etc.".to_string(),
            parameters: json!({
                "type": "object",
                "required": ["from_nodes", "relationships"],
                "properties": {
                    "from_nodes": {
                        "type": "object",
                        "required": ["label"],
                        "properties": {
                            "label": {
                                "type": "string",
                                "description": "Node table name to start from (e.g., 'gl_issue', 'gl_mr', 'gl_project', 'gl_user'). Use exact table names from schema."
                            },
                            "node_ids": {
                                "type": "array",
                                "items": {"type": "integer"},
                                "description": "Specific starting node IDs. If omitted, starts from all nodes of this label."
                            },
                            "property_filters": {
                                "type": "object",
                                "additionalProperties": true,
                                "description": "Filter starting nodes by properties"
                            }
                        },
                        "description": "Starting point nodes for traversal"
                    },
                    "relationships": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["type"],
                            "properties": {
                                "type": {
                                    "type": "string",
                                    "description": "Relationship type to follow (e.g., 'PROJECT_TO_GROUP', 'AUTHORED_ISSUE', 'CLOSES', 'ISSUE_IN_PROJECT', 'MR_TO_PROJECT', 'HAS_DESCRIPTION', 'NOTE_ON'). Use '*' for any relationship type. See get_graph_schema for all available relationships."
                                },
                                "direction": {
                                    "type": "string",
                                    "enum": ["outgoing", "incoming", "both"],
                                    "description": "Direction to traverse",
                                    "default": "outgoing"
                                },
                                "min_hops": {
                                    "type": "integer",
                                    "description": "Minimum relationship hops (for multi-hop traversal)",
                                    "default": 1,
                                    "minimum": 0,
                                    "maximum": 3
                                },
                                "max_hops": {
                                    "type": "integer",
                                    "description": "Maximum relationship hops (for multi-hop traversal). SECURITY: Limited to 3 hops to prevent resource exhaustion.",
                                    "default": 1,
                                    "minimum": 1,
                                    "maximum": 3
                                }
                            }
                        },
                        "description": "Relationships to traverse. Can specify multiple to create a path."
                    },
                    "to_nodes": {
                        "type": "object",
                        "properties": {
                            "label": {
                                "type": "string",
                                "description": "Target node table name (e.g., 'gl_project', 'gl_user', 'gl_issue', 'gl_mr'). Filters results to only nodes of this type. Use exact table names from schema."
                            },
                            "property_filters": {
                                "type": "object",
                                "additionalProperties": true,
                                "description": "Filter destination nodes by properties"
                            }
                        },
                        "description": "Optional constraints on destination nodes"
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Maximum number of results to return",
                        "default": 30,
                        "minimum": 1,
                        "maximum": 30
                    }
                }
            })
        }
    }

    /// Explore neighborhood
    fn explore_neighborhood() -> ToolDefinition {
        ToolDefinition {
            name: "explore_neighborhood".to_string(),
            description: "Discover all nodes connected to a starting node within N hops, regardless of relationship type or direction. This provides a comprehensive view of everything connected to an entity, useful for understanding full context. Returns all discovered nodes grouped by their labels/types and shows the relationships between them. Use this when you want to see 'everything related to X' without knowing specific relationship types. For example: 'Show me everything connected to this project', 'What's the full context around this issue?', 'Map out this user's network'.

USE WHEN: You want broad discovery around a single entity. This is exploratory - use traverse_relationships when you know which relationships to follow.
Example: explore_neighborhood on a project with max_hops=2 finds: issues in project, MRs in project, users who authored them, groups that own it, etc.".to_string(),
            parameters: json!({
                "type": "object",
                "required": ["start_node"],
                "properties": {
                    "start_node": {
                        "type": "object",
                        "required": ["label", "node_id"],
                        "properties": {
                            "label": {
                                "type": "string",
                                "description": "Table name of the starting node (e.g., 'gl_issue', 'gl_project', 'gl_user', 'gl_group'). Use exact table names from schema."
                            },
                            "node_id": {
                                "type": "integer",
                                "description": "ID of the starting node"
                            }
                        },
                        "description": "The node to explore from"
                    },
                    "max_hops": {
                        "type": "integer",
                        "description": "How many relationship hops to explore. SECURITY: Maximum 3 hops enforced.",
                        "default": 2,
                        "minimum": 1,
                        "maximum": 3
                    },
                    "node_label_filter": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Optional: Only return nodes with these table names. Example: ['gl_issue', 'gl_mr'] to only see work items. Use exact table names from schema."
                    },
                    "relationship_type_filter": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Optional: Only follow these relationship types. Example: ['CLOSES', 'ISSUE_IN_PROJECT'] to only see issue relationships. See get_graph_schema for all available relationships."
                    },
                    "exclude_node_labels": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Optional: Exclude nodes with these table names from results. Use exact table names from schema."
                    }
                }
            })
        }
    }

    /// Find paths between nodes
    fn find_paths() -> ToolDefinition {
        ToolDefinition {
            name: "find_paths".to_string(),
            description: "Find paths (sequences of nodes and relationships) connecting two nodes in the graph. This reveals how entities are related through intermediate connections. Useful for impact analysis ('how does this issue affect that project?'), dependency tracking ('what's the chain from this blocker to that feature?'), and relationship discovery ('how are these two users connected?'). Returns the path(s) as ordered sequences of nodes and relationships. The path can cross different node types and relationship types.

USE WHEN: You know two specific entities and want to find HOW they're connected (the path between them), not just IF they're connected.
Example: Path from issue 42 to user 51 might reveal: issue→project→group→user through PROJECT_TO_GROUP and GROUP_MEMBER relationships.".to_string(),
            parameters: json!({
                "type": "object",
                "required": ["from_node", "to_node"],
                "properties": {
                    "from_node": {
                        "type": "object",
                        "required": ["label", "node_id"],
                        "properties": {
                            "label": {
                                "type": "string",
                                "description": "Table name of the starting node (e.g., 'gl_issue', 'gl_project'). Use exact table names from schema."
                            },
                            "node_id": {
                                "type": "integer",
                                "description": "ID of the starting node"
                            }
                        },
                        "description": "Source node"
                    },
                    "to_node": {
                        "type": "object",
                        "required": ["label", "node_id"],
                        "properties": {
                            "label": {
                                "type": "string",
                                "description": "Table name of the destination node (e.g., 'gl_issue', 'gl_project'). Use exact table names from schema."
                            },
                            "node_id": {
                                "type": "integer",
                                "description": "ID of the destination node"
                            }
                        },
                        "description": "Destination node"
                    },
                    "max_depth": {
                        "type": "integer",
                        "description": "Maximum path length to search (number of relationship hops). SECURITY: Maximum 3 hops enforced.",
                        "default": 3,
                        "minimum": 1,
                        "maximum": 3
                    },
                    "relationship_types": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Optional: Only use these relationship types in the path (e.g., 'PROJECT_TO_GROUP', 'AUTHORED_ISSUE', 'CLOSES', 'ISSUE_IN_PROJECT'). Leave empty to consider all relationships. See get_graph_schema for all available relationships."
                    },
                    "find_all": {
                        "type": "boolean",
                        "description": "If true, find all shortest paths. If false, find just one shortest path.",
                        "default": false
                    }
                }
            })
        }
    }

    /// Aggregate nodes
    fn aggregate_nodes() -> ToolDefinition {
        ToolDefinition {
            name: "aggregate_nodes".to_string(),
            description: "Perform aggregations (count, sum, average, min, max) on nodes, optionally grouped by relationships to other nodes. Use this for analytics and metrics: 'How many issues per project?', 'What's the average age of open merge requests?', 'Count users by group', 'Sum up story points by milestone'. Supports grouping by related nodes (e.g., group Issues by their Project) and filtering by node properties. Returns aggregated metrics with group identifiers.

COMMON PATTERNS:
- Count by relationship: Use group_by to count nodes grouped by what they connect to. Example: Count issues per project, count MRs per user.
- Find distributions: Use without group_by to get overall stats. Example: Total open issues, average MR age.
- Identify outliers: Order by aggregation DESC to find top/bottom. Example: Projects with most issues, users with least activity.

STRATEGY: Use aggregate first to identify interesting groups, then use find_nodes or traverse_relationships to explore details.".to_string(),
            parameters: json!({
                "type": "object",
                "required": ["node_label", "aggregations"],
                "properties": {
                    "node_label": {
                        "type": "string",
                        "description": "Table name of nodes to aggregate (e.g., 'gl_issue', 'gl_mr', 'gl_user', 'gl_project'). Use exact table names from schema."
                    },
                    "property_filters": {
                        "type": "object",
                        "additionalProperties": true,
                        "description": "Filter nodes before aggregating. Example: {'state': 'opened'} to only count open items."
                    },
                    "aggregations": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["function"],
                            "properties": {
                                "function": {
                                    "type": "string",
                                    "enum": ["count", "sum", "avg", "min", "max", "collect"],
                                    "description": "Aggregation function to apply"
                                },
                                "property": {
                                    "type": "string",
                                    "description": "Property to aggregate (required for sum, avg, min, max). Example: 'weight', 'created_at'"
                                }
                            }
                        },
                        "description": "Aggregation functions to apply"
                    },
                    "group_by": {
                        "type": "object",
                        "properties": {
                            "relationship": {
                                "type": "string",
                                "description": "Relationship to follow for grouping (e.g., 'ISSUE_IN_PROJECT' to group Issues by Project, 'PROJECT_TO_GROUP' to group Projects by Group). See get_graph_schema for all available relationships."
                            },
                            "target_label": {
                                "type": "string",
                                "description": "Table name of nodes to group by (e.g., 'gl_project', 'gl_user', 'gl_group'). Use exact table names from schema."
                            },
                            "direction": {
                                "type": "string",
                                "enum": ["outgoing", "incoming"],
                                "description": "Direction to follow the relationship",
                                "default": "outgoing"
                            }
                        },
                        "description": "Optional grouping by related nodes"
                    },
                    "order_by": {
                        "type": "object",
                        "properties": {
                            "aggregation": {
                                "type": "string",
                                "description": "Which aggregation result to order by (e.g., 'count', 'sum')"
                            },
                            "direction": {
                                "type": "string",
                                "enum": ["asc", "desc"],
                                "description": "Sort direction",
                                "default": "desc"
                            }
                        },
                        "description": "Optional ordering of results"
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Maximum number of groups to return",
                        "default": 30,
                        "minimum": 1,
                        "maximum": 30
                    }
                }
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_tools_have_valid_schemas() {
        let tools = ToolRegistry::get_all_tools();
        assert_eq!(tools.len(), 6, "Should have exactly 6 generic tools");

        for tool in &tools {
            assert!(!tool.name.is_empty());
            assert!(!tool.description.is_empty());
            assert!(
                tool.description.len() > 100,
                "Tool {} description should be detailed (at least 100 chars)",
                tool.name
            );

            // Verify parameters is a valid JSON object
            assert!(tool.parameters.is_object());
        }
    }

    #[test]
    fn test_get_graph_schema_tool() {
        let tools = ToolRegistry::get_all_tools();
        let schema_tool = tools
            .iter()
            .find(|t| t.name == "get_graph_schema")
            .expect("get_graph_schema tool should exist");

        assert!(schema_tool.description.contains("schema"));
        assert!(schema_tool.description.contains("node types"));

        let params = schema_tool.parameters.as_object().unwrap();
        assert!(params.contains_key("properties"));
    }

    #[test]
    fn test_find_nodes_tool() {
        let tools = ToolRegistry::get_all_tools();
        let find_nodes = tools
            .iter()
            .find(|t| t.name == "find_nodes")
            .expect("find_nodes tool should exist");

        assert!(find_nodes.description.contains("Find nodes"));
        assert!(find_nodes.description.contains("flexible"));

        let params = find_nodes.parameters.as_object().unwrap();
        let props = params.get("properties").unwrap().as_object().unwrap();
        assert!(props.contains_key("node_label"));
        assert!(props.contains_key("property_filters"));

        // Should have required fields
        let required = params.get("required").unwrap().as_array().unwrap();
        assert!(required.iter().any(|v| v.as_str() == Some("node_label")));
    }

    #[test]
    fn test_traverse_relationships_tool() {
        let tools = ToolRegistry::get_all_tools();
        let traverse = tools
            .iter()
            .find(|t| t.name == "traverse_relationships")
            .expect("traverse_relationships tool should exist");

        assert!(traverse.description.contains("relationships"));
        assert!(traverse.description.contains("multi-hop"));

        let params = traverse.parameters.as_object().unwrap();
        let props = params.get("properties").unwrap().as_object().unwrap();
        assert!(props.contains_key("from_nodes"));
        assert!(props.contains_key("relationships"));
        assert!(props.contains_key("to_nodes"));
    }

    #[test]
    fn test_tool_names_are_unique() {
        let tools = ToolRegistry::get_all_tools();
        let mut names = std::collections::HashSet::new();

        for tool in &tools {
            assert!(
                names.insert(&tool.name),
                "Duplicate tool name found: {}",
                tool.name
            );
        }
    }
}
