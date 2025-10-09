use super::schema::*;
use anyhow::{Context, Result};
use std::collections::HashMap;

/// Translates LLM tool calls into Cypher queries
pub struct ToolTranslator {
    /// Track which node variables have been used
    node_vars: HashMap<String, NodeLabel>,
    /// Mapping from original node IDs to sanitized variable names
    sanitized_ids: HashMap<String, String>,
}

impl ToolTranslator {
    pub fn new() -> Self {
        Self {
            node_vars: HashMap::new(),
            sanitized_ids: HashMap::new(),
        }
    }

    /// Sanitize variable names to avoid Cypher reserved keywords
    /// Kuzu/Cypher reserved keywords that cannot be used as variable names
    fn sanitize_var_name(&self, var_name: &str) -> String {
        const RESERVED_KEYWORDS: &[&str] = &[
            "group", "order", "match", "return", "where", "with", "union",
            "create", "delete", "set", "remove", "merge", "call", "yield",
            "distinct", "as", "by", "limit", "skip", "asc", "desc",
            "and", "or", "not", "null", "true", "false", "in", "is",
            "starts", "ends", "contains", "case", "when", "then", "else", "end"
        ];

        let lowercase = var_name.to_lowercase();
        if RESERVED_KEYWORDS.contains(&lowercase.as_str()) {
            format!("{}_var", var_name)
        } else {
            var_name.to_string()
        }
    }

    /// Get sanitized ID for a node/variable, using the cached mapping
    fn get_sanitized_id(&self, original_id: &str) -> String {
        self.sanitized_ids.get(original_id)
            .cloned()
            .unwrap_or_else(|| self.sanitize_var_name(original_id))
    }

    /// Translate a GraphToolCall into a Cypher query
    pub fn translate(&mut self, tool_call: &GraphToolCall) -> Result<String> {
        // Clear state from previous translation
        self.node_vars.clear();
        self.sanitized_ids.clear();

        // Collect node information and sanitize IDs
        for node in &tool_call.nodes {
            if let Some(label) = &node.label {
                self.node_vars.insert(node.id.clone(), label.clone());
            }
            let sanitized = self.sanitize_var_name(&node.id);
            self.sanitized_ids.insert(node.id.clone(), sanitized);
        }

        // Also sanitize IDs used in relationships
        for rel in &tool_call.relationships {
            if !self.sanitized_ids.contains_key(&rel.from) {
                let sanitized = self.sanitize_var_name(&rel.from);
                self.sanitized_ids.insert(rel.from.clone(), sanitized);
            }
            if !self.sanitized_ids.contains_key(&rel.to) {
                let sanitized = self.sanitize_var_name(&rel.to);
                self.sanitized_ids.insert(rel.to.clone(), sanitized);
            }
        }

        // Sanitize aggregation group_by variables
        for agg in &tool_call.aggregations {
            if let Some(ref group_by) = agg.group_by {
                if !self.sanitized_ids.contains_key(group_by) {
                    let sanitized = self.sanitize_var_name(group_by);
                    self.sanitized_ids.insert(group_by.clone(), sanitized);
                }
            }
        }

        match tool_call.query_type {
            QueryType::Traversal => self.translate_traversal(tool_call),
            QueryType::Aggregation => self.translate_aggregation(tool_call),
            QueryType::PathFinding => self.translate_path_finding(tool_call),
            QueryType::Pattern => self.translate_pattern(tool_call),
        }
    }

    fn translate_traversal(&self, tool_call: &GraphToolCall) -> Result<String> {
        let match_clause = self.build_match_clause(tool_call)?;
        let where_clause = self.build_where_clause(tool_call)?;
        let return_clause = self.build_return_clause(tool_call)?;
        let order_clause = self.build_order_clause(tool_call)?;
        let limit_clause = self.build_limit_clause(tool_call)?;

        let mut query = format!("MATCH {}", match_clause);

        if !where_clause.is_empty() {
            query.push_str(&format!("\nWHERE {}", where_clause));
        }

        query.push_str(&format!("\nRETURN {}", return_clause));

        if !order_clause.is_empty() {
            query.push_str(&format!("\n{}", order_clause));
        }

        if !limit_clause.is_empty() {
            query.push_str(&format!("\n{}", limit_clause));
        }

        Ok(query)
    }

    fn translate_aggregation(&self, tool_call: &GraphToolCall) -> Result<String> {
        let match_clause = self.build_match_clause(tool_call)?;
        let where_clause = self.build_where_clause(tool_call)?;

        let mut query = format!("MATCH {}", match_clause);

        if !where_clause.is_empty() {
            query.push_str(&format!("\nWHERE {}", where_clause));
        }

        // Build aggregation return clause
        let mut return_parts = Vec::new();

        // Group by variables - only return .* (which includes id) if grouping exists
        let mut group_by_vars = Vec::new();
        for agg in &tool_call.aggregations {
            if let Some(ref group_by) = agg.group_by {
                if !group_by_vars.contains(group_by) {
                    group_by_vars.push(group_by.clone());
                    let safe_id = self.get_sanitized_id(group_by);
                    return_parts.push(format!("{}.*", safe_id));
                }
            }
        }

        // Aggregation functions
        for agg in &tool_call.aggregations {
            let agg_expr = self.build_aggregation_expr(agg)?;
            return_parts.push(agg_expr);
        }

        query.push_str(&format!("\nRETURN {}", return_parts.join(", ")));

        Ok(query)
    }

    fn translate_path_finding(&self, tool_call: &GraphToolCall) -> Result<String> {
        let path_config = tool_call.path.as_ref()
            .context("PathFinding query requires path configuration")?;

        let from_node = tool_call.nodes.iter()
            .find(|n| n.id == path_config.from)
            .context("Path 'from' node not found")?;

        let to_node = tool_call.nodes.iter()
            .find(|n| n.id == path_config.to)
            .context("Path 'to' node not found")?;

        let from_label = from_node.label.as_ref()
            .context("Path 'from' node must have a label")?;
        let to_label = to_node.label.as_ref()
            .context("Path 'to' node must have a label")?;

        // Build node filters
        let from_where = self.build_node_filters(from_node)?;
        let to_where = self.build_node_filters(to_node)?;

        // Build relationship pattern
        let rel_pattern = if let Some(rel_types) = &path_config.rel_types {
            format!(":{}", rel_types.join("|"))
        } else {
            String::new()
        };

        let depth_pattern = if path_config.max_depth > 1 {
            format!("*1..{}", path_config.max_depth)
        } else {
            String::new()
        };

        // Build the relationship pattern for path finding
        // NOTE: Kuzu doesn't support SHORTEST/ALL SHORTEST path modifiers in the same way as Neo4j
        // The path_type field (Shortest, AllShortest, Any) is currently ignored
        // All path queries use variable-length paths which return all matching paths
        // TODO: Implement proper shortest path support when Kuzu adds this feature
        // See: https://docs.kuzudb.com/cypher/query-clauses/match/#variable-length-relationships
        let pattern = format!(
            "({from}:{from_label})-[r{rel_pattern}{depth_pattern}]->({to}:{to_label})",
            from = path_config.from,
            from_label = from_label.as_str(),
            to = path_config.to,
            to_label = to_label.as_str(),
        );

        let mut where_parts = Vec::new();
        if !from_where.is_empty() {
            where_parts.push(from_where);
        }
        if !to_where.is_empty() {
            where_parts.push(to_where);
        }

        let mut query = format!("MATCH {}", pattern);

        if !where_parts.is_empty() {
            query.push_str(&format!("\nWHERE {}", where_parts.join(" AND ")));
        }

        query.push_str(&format!("\nRETURN {}.*,  {}.*", path_config.from, path_config.to));

        if let Some(limit) = tool_call.limit {
            query.push_str(&format!("\nLIMIT {}", limit));
        }

        Ok(query)
    }

    fn translate_pattern(&self, tool_call: &GraphToolCall) -> Result<String> {
        // Pattern queries are similar to traversal but may have more complex structures
        self.translate_traversal(tool_call)
    }

    fn build_match_clause(&self, tool_call: &GraphToolCall) -> Result<String> {
        if tool_call.relationships.is_empty() {
            // Simple node match without relationships - wrap each node in parentheses
            let node_patterns: Vec<String> = tool_call.nodes.iter()
                .map(|node| Ok(format!("({})", self.build_node_pattern(node)?)))
                .collect::<Result<Vec<_>>>()?;
            return Ok(node_patterns.join(", "));
        }

        // Build relationship path
        let mut pattern = String::new();
        let mut processed_nodes = std::collections::HashSet::new();

        for (idx, rel) in tool_call.relationships.iter().enumerate() {
            // Add 'from' node if not yet processed
            if !processed_nodes.contains(&rel.from) {
                if idx > 0 {
                    pattern.push_str(", ");
                }
                let from_node = tool_call.nodes.iter()
                    .find(|n| n.id == rel.from)
                    .context(format!("Node '{}' not found", rel.from))?;
                pattern.push_str(&format!("({})", self.build_node_pattern(from_node)?));
                processed_nodes.insert(&rel.from);
            }

            // Add relationship
            let rel_pattern = self.build_relationship_pattern(rel)?;
            pattern.push_str(&rel_pattern);

            // Add 'to' node if not yet processed
            if !processed_nodes.contains(&rel.to) {
                let to_node = tool_call.nodes.iter()
                    .find(|n| n.id == rel.to)
                    .context(format!("Node '{}' not found", rel.to))?;
                pattern.push_str(&format!("({})", self.build_node_pattern(to_node)?));
                processed_nodes.insert(&rel.to);
            }
        }

        // Add any unconnected nodes
        for node in &tool_call.nodes {
            if !processed_nodes.contains(&node.id) {
                if !pattern.is_empty() {
                    pattern.push_str(", ");
                }
                pattern.push_str(&format!("({})", self.build_node_pattern(node)?));
            }
        }

        Ok(pattern)
    }

    fn build_node_pattern(&self, node: &NodeSelector) -> Result<String> {
        let label_str = if let Some(label) = &node.label {
            let label_name = label.as_str();
            // No need to quote - we use gl_* prefixed names which are not reserved keywords
            format!(":{}", label_name)
        } else {
            String::new()
        };

        let safe_id = self.get_sanitized_id(&node.id);
        Ok(format!("{}{}", safe_id, label_str))
    }

    fn build_relationship_pattern(&self, rel: &RelationshipSelector) -> Result<String> {
        let rel_type_str = match &rel.rel_type {
            RelationshipType::Single(t) => format!(":{}", t),
            RelationshipType::Multiple(types) => format!(":{}", types.join("|")),
            RelationshipType::Wildcard => String::new(),
        };

        let hops_str = if rel.min_hops == 1 && rel.max_hops == 1 {
            String::new()
        } else if rel.min_hops == rel.max_hops {
            format!("*{}", rel.min_hops)
        } else {
            format!("*{}..{}", rel.min_hops, rel.max_hops)
        };

        // Build the relationship pattern based on direction
        let pattern = match rel.direction {
            Direction::Outgoing => {
                // Outgoing: -[:TYPE]->
                format!("-[{}{}]->", rel_type_str, hops_str)
            },
            Direction::Incoming => {
                // Incoming: <-[:TYPE]-
                format!("<-[{}{}]-", rel_type_str, hops_str)
            },
            Direction::Both => {
                // Kuzu supports undirected relationships for both single-hop and variable-length paths
                // See: https://docs.kuzudb.com/cypher/query-clauses/match/#match-undirected-relationships
                // Example: MATCH (a:User)-[e*2..2]-(b) works correctly
                format!("-[{}{}]-", rel_type_str, hops_str)
            },
        };

        Ok(pattern)
    }

    fn build_where_clause(&self, tool_call: &GraphToolCall) -> Result<String> {
        let mut conditions = Vec::new();

        // Add node filters
        for node in &tool_call.nodes {
            let node_conditions = self.build_node_filters(node)?;
            if !node_conditions.is_empty() {
                conditions.push(node_conditions);
            }
        }

        // Add relationship filters
        for (idx, rel) in tool_call.relationships.iter().enumerate() {
            if !rel.filters.is_empty() {
                let rel_var = format!("r{}", idx);
                for (key, filter) in &rel.filters {
                    let predicate = self.build_filter_predicate(&rel_var, key, filter)?;
                    conditions.push(predicate);
                }
            }
        }

        Ok(conditions.join(" AND "))
    }

    fn build_node_filters(&self, node: &NodeSelector) -> Result<String> {
        let mut conditions = Vec::new();

        // Handle node_ids filter
        if let Some(ids) = &node.node_ids {
            let id_prop = node.id_property.as_deref().unwrap_or("id");
            let ids_str = ids.iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let safe_id = self.get_sanitized_id(&node.id);
            conditions.push(format!("{}.{} IN [{}]", safe_id, id_prop, ids_str));
        }

        // Handle id_range filter
        if let Some(range) = &node.id_range {
            let id_prop = node.id_property.as_deref().unwrap_or("id");
            let safe_id = self.get_sanitized_id(&node.id);
            conditions.push(format!("{}.{} >= {} AND {}.{} <= {}",
                safe_id, id_prop, range.start,
                safe_id, id_prop, range.end));
        }

        // Handle property filters (supports both simple and advanced)
        for (key, filter) in &node.filters {
            let safe_id = self.get_sanitized_id(&node.id);
            let predicate = self.build_filter_predicate(&safe_id, key, filter)?;
            conditions.push(predicate);
        }

        Ok(conditions.join(" AND "))
    }

    /// Build a filter predicate for a single property
    fn build_filter_predicate(&self, node_var: &str, property: &str, filter: &Filter) -> Result<String> {
        let prop_ref = format!("{}.{}", node_var, property);

        Ok(match filter {
            Filter::Simple(value) => {
                // Simple equality filter (backward compatible)
                format!("{} = {}", prop_ref, self.format_filter_value(value))
            }
            Filter::Advanced(prop_filter) => {
                // Advanced operator-based filter
                match prop_filter {
                    PropertyFilter::Eq(v) => format!("{} = {}", prop_ref, self.format_filter_value(v)),
                    PropertyFilter::Gt(v) => format!("{} > {}", prop_ref, self.format_filter_value(v)),
                    PropertyFilter::Lt(v) => format!("{} < {}", prop_ref, self.format_filter_value(v)),
                    PropertyFilter::Gte(v) => format!("{} >= {}", prop_ref, self.format_filter_value(v)),
                    PropertyFilter::Lte(v) => format!("{} <= {}", prop_ref, self.format_filter_value(v)),
                    PropertyFilter::In(values) => {
                        let vals = values.iter()
                            .map(|v| self.format_filter_value(v))
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!("{} IN [{}]", prop_ref, vals)
                    }
                    PropertyFilter::Contains(s) => {
                        format!("{} CONTAINS '{}'", prop_ref, s.replace('\'', "\\'"))
                    }
                    PropertyFilter::StartsWith(s) => {
                        format!("{} STARTS WITH '{}'", prop_ref, s.replace('\'', "\\'"))
                    }
                    PropertyFilter::EndsWith(s) => {
                        format!("{} ENDS WITH '{}'", prop_ref, s.replace('\'', "\\'"))
                    }
                    PropertyFilter::IsNull => format!("{} IS NULL", prop_ref),
                    PropertyFilter::IsNotNull => format!("{} IS NOT NULL", prop_ref),
                }
            }
        })
    }

    fn format_filter_value(&self, value: &FilterValue) -> String {
        match value {
            FilterValue::Int64(v) => v.to_string(),
            FilterValue::String(s) => format!("'{}'", s.replace('\'', "\\'")),
            FilterValue::Boolean(b) => b.to_string(),
            FilterValue::List(items) => {
                let items_str = items.iter()
                    .map(|item| self.format_filter_value(item))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("[{}]", items_str)
            }
        }
    }

    fn build_return_clause(&self, tool_call: &GraphToolCall) -> Result<String> {
        // Return all node IDs, types, and full properties
        let mut return_parts = Vec::new();

        for node in &tool_call.nodes {
            let safe_id = self.get_sanitized_id(&node.id);

            // Return node ID
            return_parts.push(format!("id({}) AS {}_id", safe_id, safe_id));

            // Return node labels
            return_parts.push(format!("labels({}) AS {}_labels", safe_id, safe_id));

            // Return all node properties
            return_parts.push(format!("{}.*", safe_id));
        }

        // Note: We don't return relationship variables because we don't name them in the MATCH clause
        // If we need relationship info in the future, we should add named relationships to the MATCH clause

        Ok(return_parts.join(", "))
    }

    fn build_aggregation_expr(&self, agg: &Aggregation) -> Result<String> {
        let target = agg.target.as_deref().unwrap_or("");
        let safe_target = if !target.is_empty() {
            self.get_sanitized_id(target)
        } else {
            String::new()
        };

        let expr = match agg.function {
            AggFunction::Count => {
                if !target.is_empty() {
                    format!("COUNT({}) AS {}_count", safe_target, safe_target)
                } else {
                    "COUNT(*) AS count".to_string()
                }
            }
            AggFunction::Sum => {
                let prop = agg.property.as_deref()
                    .context("Sum aggregation requires a property")?;
                format!("SUM({}.{}) AS {}_sum", safe_target, prop, prop)
            }
            AggFunction::Avg => {
                let prop = agg.property.as_deref()
                    .context("Avg aggregation requires a property")?;
                format!("AVG({}.{}) AS {}_avg", safe_target, prop, prop)
            }
            AggFunction::Min => {
                let prop = agg.property.as_deref()
                    .context("Min aggregation requires a property")?;
                format!("MIN({}.{}) AS {}_min", safe_target, prop, prop)
            }
            AggFunction::Max => {
                let prop = agg.property.as_deref()
                    .context("Max aggregation requires a property")?;
                format!("MAX({}.{}) AS {}_max", safe_target, prop, prop)
            }
            AggFunction::Collect => {
                let prop = agg.property.as_deref();
                if let Some(prop) = prop {
                    format!("COLLECT({}.{}) AS {}_list", safe_target, prop, prop)
                } else {
                    format!("COLLECT({}) AS {}_list", safe_target, safe_target)
                }
            }
        };

        Ok(expr)
    }

    fn build_order_clause(&self, tool_call: &GraphToolCall) -> Result<String> {
        if let Some(order) = &tool_call.order_by {
            let direction = match order.direction {
                OrderDirection::ASC => "ASC",
                OrderDirection::DESC => "DESC",
            };
            let safe_node = self.get_sanitized_id(&order.node);
            Ok(format!("ORDER BY {}.{} {}", safe_node, order.property, direction))
        } else {
            Ok(String::new())
        }
    }

    fn build_limit_clause(&self, tool_call: &GraphToolCall) -> Result<String> {
        if let Some(limit) = tool_call.limit {
            Ok(format!("LIMIT {}", limit))
        } else {
            Ok(String::new())
        }
    }
}

impl Default for ToolTranslator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_traversal() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: [("state".to_string(), Filter::Simple(FilterValue::String("opened".to_string())))]
                        .iter().cloned().collect(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("BELONGS_TO".to_string()),
                    from: "i".to_string(),
                    to: "p".to_string(),
                    min_hops: 1,
                    max_hops: 1,
                    direction: Direction::Outgoing,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("MATCH"));
        assert!(cypher.contains("(i:gl_issue)"));
        assert!(cypher.contains("(p:gl_project)"));
        assert!(cypher.contains("[:BELONGS_TO]->"));
        assert!(cypher.contains("i.state = 'opened'"));
        assert!(cypher.contains("RETURN"));
    }

    #[test]
    fn test_node_ids_filter() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: Some(vec![100, 200, 300]),
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("i.id IN [100, 200, 300]"));
    }

    #[test]
    fn test_variable_length_relationship() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "start".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: Some(vec![100]),
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "blocked".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("BLOCKS".to_string()),
                    from: "start".to_string(),
                    to: "blocked".to_string(),
                    min_hops: 1,
                    max_hops: 3,
                    direction: Direction::Outgoing,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("[:BLOCKS*1..3]->"));
    }

    #[test]
    fn test_aggregation() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Aggregation,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("BELONGS_TO".to_string()),
                    from: "i".to_string(),
                    to: "p".to_string(),
                    min_hops: 1,
                    max_hops: 1,
                    direction: Direction::Outgoing,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![
                Aggregation {
                    function: AggFunction::Count,
                    target: Some("i".to_string()),
                    group_by: Some("p".to_string()),
                    property: None,
                }
            ],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("COUNT(i)"));
        assert!(cypher.contains("p.*")); // p.* includes p.id
    }

    #[test]
    fn test_order_by_clause() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![],
            path: None,
            limit: Some(10),
            order_by: Some(OrderBy {
                node: "i".to_string(),
                property: "id".to_string(),
                direction: OrderDirection::DESC,
            }),
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("ORDER BY i.id DESC"));
        assert!(cypher.contains("LIMIT 10"));
    }

    #[test]
    fn test_id_range_filter() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: Some(IdRange { start: 10, end: 20 }),
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("i.id >= 10"));
        assert!(cypher.contains("i.id <= 20"));
    }

    #[test]
    fn test_incoming_relationship() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("BELONGS_TO".to_string()),
                    from: "p".to_string(),
                    to: "i".to_string(),
                    min_hops: 1,
                    max_hops: 1,
                    direction: Direction::Incoming,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("<-")); // Incoming arrow
        assert!(cypher.contains("[:BELONGS_TO]"));
        // Verify the complete pattern: should be (p)<-[:BELONGS_TO]-(i)
        assert!(cypher.contains("<-[:BELONGS_TO]-"));
    }

    #[test]
    fn test_multiple_relationship_types() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i1".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "i2".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Multiple(vec![
                        "BLOCKS".to_string(),
                        "RELATES_TO".to_string(),
                    ]),
                    from: "i1".to_string(),
                    to: "i2".to_string(),
                    min_hops: 1,
                    max_hops: 1,
                    direction: Direction::Outgoing,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains(":BLOCKS|RELATES_TO"));
    }

    #[test]
    fn test_wildcard_relationship() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "start".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "end".to_string(),
                    label: None,
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Wildcard,
                    from: "start".to_string(),
                    to: "end".to_string(),
                    min_hops: 1,
                    max_hops: 2,
                    direction: Direction::Outgoing,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        // Should have variable-length path without type restriction
        assert!(cypher.contains("-[*1..2]->"));
    }

    #[test]
    fn test_path_finding_query() {
        let tool_call = GraphToolCall {
            query_type: QueryType::PathFinding,
            nodes: vec![
                NodeSelector {
                    id: "from".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: Some(vec![1]),
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "to".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: Some(vec![2]),
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![],
            path: Some(PathConfig {
                path_type: PathType::Shortest,
                from: "from".to_string(),
                to: "to".to_string(),
                max_depth: 3,
                rel_types: None,
            }),
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("MATCH"));
        assert!(cypher.contains("from:gl_issue"));
        assert!(cypher.contains("to:gl_issue"));
        assert!(cypher.contains("*1..3")); // Variable-length path
    }

    #[test]
    fn test_path_finding_with_rel_types() {
        let tool_call = GraphToolCall {
            query_type: QueryType::PathFinding,
            nodes: vec![
                NodeSelector {
                    id: "from".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: Some(vec![1]),
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "to".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: Some(vec![2]),
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![],
            path: Some(PathConfig {
                path_type: PathType::Shortest,
                from: "from".to_string(),
                to: "to".to_string(),
                max_depth: 2,
                rel_types: Some(vec!["BLOCKS".to_string()]),
            }),
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains(":BLOCKS"));
    }

    #[test]
    fn test_aggregation_sum() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Aggregation,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("BELONGS_TO".to_string()),
                    from: "i".to_string(),
                    to: "p".to_string(),
                    min_hops: 1,
                    max_hops: 1,
                    direction: Direction::Outgoing,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![
                Aggregation {
                    function: AggFunction::Sum,
                    target: Some("i".to_string()),
                    group_by: Some("p".to_string()),
                    property: Some("weight".to_string()),
                }
            ],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("SUM(i.weight)"));
    }

    #[test]
    fn test_aggregation_avg_min_max() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Aggregation,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("BELONGS_TO".to_string()),
                    from: "i".to_string(),
                    to: "p".to_string(),
                    min_hops: 1,
                    max_hops: 1,
                    direction: Direction::Outgoing,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![
                Aggregation {
                    function: AggFunction::Avg,
                    target: Some("i".to_string()),
                    group_by: Some("p".to_string()),
                    property: Some("id".to_string()),
                },
                Aggregation {
                    function: AggFunction::Min,
                    target: Some("i".to_string()),
                    group_by: Some("p".to_string()),
                    property: Some("id".to_string()),
                },
                Aggregation {
                    function: AggFunction::Max,
                    target: Some("i".to_string()),
                    group_by: Some("p".to_string()),
                    property: Some("id".to_string()),
                },
            ],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("AVG(i.id)"));
        assert!(cypher.contains("MIN(i.id)"));
        assert!(cypher.contains("MAX(i.id)"));
    }

    #[test]
    fn test_aggregation_collect() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Aggregation,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "p".to_string(),
                    label: Some(NodeLabel::Project),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("BELONGS_TO".to_string()),
                    from: "i".to_string(),
                    to: "p".to_string(),
                    min_hops: 1,
                    max_hops: 1,
                    direction: Direction::Outgoing,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![
                Aggregation {
                    function: AggFunction::Collect,
                    target: Some("i".to_string()),
                    group_by: Some("p".to_string()),
                    property: Some("title".to_string()),
                }
            ],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("COLLECT(i.title)"));
    }

    #[test]
    fn test_multiple_filters() {
        let mut filters = HashMap::new();
        filters.insert("state".to_string(), Filter::Simple(FilterValue::String("opened".to_string())));
        filters.insert("project_id".to_string(), Filter::Simple(FilterValue::Int64(123)));

        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters,
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        assert!(cypher.contains("i.state = 'opened'"));
        assert!(cypher.contains("i.project_id = 123"));
    }

    #[test]
    fn test_table_names_with_gl_prefix() {
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "g".to_string(),
                    label: Some(NodeLabel::Group),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "u".to_string(),
                    label: Some(NodeLabel::User),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        // gl_* prefixed table names don't need quoting (not reserved keywords)
        assert!(cypher.contains("gl_group"));
        assert!(cypher.contains("gl_user"));
    }

    #[test]
    fn test_reserved_keyword_sanitization() {
        // Test that reserved keywords like "group", "order", "match" are sanitized
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "group".to_string(),  // Reserved keyword!
                    label: Some(NodeLabel::Group),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "order".to_string(),  // Reserved keyword!
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        // Should contain sanitized versions, not the reserved keywords
        assert!(cypher.contains("group_var"));
        assert!(cypher.contains("order_var"));
        // Should NOT contain bare reserved keywords as variable names
        assert!(!cypher.contains("(group:"));
        assert!(!cypher.contains("(order:"));
    }

    #[test]
    fn test_aggregation_without_grouping() {
        // Test aggregation without group_by - should just return aggregate values
        let tool_call = GraphToolCall {
            query_type: QueryType::Aggregation,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: [("state".to_string(), Filter::Simple(FilterValue::String("opened".to_string())))]
                        .iter()
                        .cloned()
                        .collect(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![],
            aggregations: vec![
                Aggregation {
                    function: AggFunction::Count,
                    target: Some("i".to_string()),
                    group_by: None,  // No grouping!
                    property: None,
                }
            ],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        // Should contain COUNT(i) but NOT return any group_var
        assert!(cypher.contains("COUNT(i)"));
        assert!(!cypher.contains("group_var"));
        assert!(!cypher.contains("p.*"));
        // Should have MATCH and WHERE for state filter
        assert!(cypher.contains("MATCH"));
        assert!(cypher.contains("state = 'opened'"));
    }

    #[test]
    fn test_reserved_keyword_in_aggregation() {
        // Test that reserved keywords in aggregations are sanitized
        let tool_call = GraphToolCall {
            query_type: QueryType::Aggregation,
            nodes: vec![
                NodeSelector {
                    id: "i".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "group".to_string(),  // Reserved keyword as group_by!
                    label: Some(NodeLabel::Group),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("ISSUE_IN_PROJECT".to_string()),
                    from: "i".to_string(),
                    to: "group".to_string(),
                    min_hops: 1,
                    max_hops: 1,
                    direction: Direction::Outgoing,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![
                Aggregation {
                    function: AggFunction::Count,
                    target: Some("i".to_string()),
                    group_by: Some("group".to_string()),  // Reserved keyword!
                    property: None,
                }
            ],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let cypher = translator.translate(&tool_call).unwrap();

        // Should use sanitized version
        assert!(cypher.contains("group_var"));
        // Should NOT have bare "group" as a variable in RETURN
        assert!(!cypher.to_lowercase().contains("return group."));
    }

    #[test]
    fn test_direction_both_single_hop_allowed() {
        // Direction::Both should be allowed for single-hop relationships
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i1".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "i2".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("RELATES_TO".to_string()),
                    from: "i1".to_string(),
                    to: "i2".to_string(),
                    min_hops: 1,
                    max_hops: 1,  // Single hop
                    direction: Direction::Both,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let result = translator.translate(&tool_call);

        // Should succeed
        assert!(result.is_ok());
        let cypher = result.unwrap();
        // Should use undirected pattern -[:TYPE]-
        assert!(cypher.contains("-[:RELATES_TO]-"));
    }

    #[test]
    fn test_direction_both_variable_length_allowed() {
        // Direction::Both is now supported for variable-length relationships in Kuzu
        // See: https://docs.kuzudb.com/cypher/query-clauses/match/#match-undirected-relationships
        let tool_call = GraphToolCall {
            query_type: QueryType::Traversal,
            nodes: vec![
                NodeSelector {
                    id: "i1".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
                NodeSelector {
                    id: "i2".to_string(),
                    label: Some(NodeLabel::Issue),
                    filters: HashMap::new(),
                    node_ids: None,
                    id_range: None,
                    id_property: None,
                },
            ],
            relationships: vec![
                RelationshipSelector {
                    rel_type: RelationshipType::Single("RELATES_TO".to_string()),
                    from: "i1".to_string(),
                    to: "i2".to_string(),
                    min_hops: 1,
                    max_hops: 3,  // Variable length!
                    direction: Direction::Both,
                    filters: HashMap::new(),
                }
            ],
            aggregations: vec![],
            path: None,
            limit: None,
            order_by: None,
        };

        let mut translator = ToolTranslator::new();
        let result = translator.translate(&tool_call);

        // Should succeed
        assert!(result.is_ok());
        let cypher = result.unwrap();
        // Should use undirected variable-length pattern -[:TYPE*1..3]-
        assert!(cypher.contains("-[:RELATES_TO*1..3]-"));
    }
}