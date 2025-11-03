use std::collections::{HashMap, HashSet};

use anyhow::{anyhow, bail, Context, Result};

use crate::namespace_graph::tools::schema::{
    AggFunction, Aggregation, Direction, Filter, FilterValue, GraphToolCall, NodeLabel,
    NodeSelector, OrderBy, OrderDirection, PathType, PropertyFilter, QueryType,
    RelationshipSelector, RelationshipType,
};

use super::schema::{lookup_node, lookup_relationship, NodeSchemaInfo, RelationshipFilter};
use super::sql_builder::{JoinType, SqlBuilder};

#[derive(Debug, Clone)]
pub struct ClickHouseQuery {
    pub sql: String,
    pub description: QueryDescription,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryDescription {
    Traversal,
    Aggregation,
    Path,
    Pattern,
}

#[derive(Debug, Clone, Default)]
struct NodeStats {
    filter_count: usize,
    has_id_list: bool,
    id_count: usize,
    has_range: bool,
}

impl NodeStats {
    fn score(&self) -> i32 {
        let mut score = 0;
        if self.has_id_list {
            score += 100 + self.id_count as i32;
        }
        if self.has_range {
            score += 40;
        }
        score += (self.filter_count as i32) * 10;
        score
    }
}

fn compute_node_stats(tool_call: &GraphToolCall) -> HashMap<String, NodeStats> {
    let mut stats = HashMap::new();
    for node in &tool_call.nodes {
        let mut entry = NodeStats::default();
        entry.filter_count = node.filters.len();
        if let Some(ids) = &node.node_ids {
            if !ids.is_empty() {
                entry.has_id_list = true;
                entry.id_count = ids.len();
            }
        }
        if node.id_range.is_some() {
            entry.has_range = true;
        }
        stats.insert(node.id.clone(), entry);
    }
    stats
}

fn pick_anchor_node(tool_call: &GraphToolCall, stats: &HashMap<String, NodeStats>) -> String {
    let mut best_score = i32::MIN;
    let mut best_tiebreak = i32::MIN;
    let mut best_id = tool_call
        .nodes
        .first()
        .map(|n| n.id.clone())
        .unwrap_or_else(|| String::new());

    for (idx, node) in tool_call.nodes.iter().enumerate() {
        let node_stats = stats.get(&node.id).cloned().unwrap_or_default();
        let mut score = node_stats.score();
        if let Some(ids) = &node.node_ids {
            if !ids.is_empty() {
                score += 50 + ids.len() as i32;
            }
        }
        if node.id_range.is_some() {
            score += 30;
        }
        if !node.filters.is_empty() {
            score += 10;
        }
        if let Some(path_cfg) = &tool_call.path {
            if path_cfg.from == node.id || path_cfg.to == node.id {
                score += 5;
            }
        }
        let tie_break = -(idx as i32);

        if score > best_score || (score == best_score && tie_break > best_tiebreak) {
            best_score = score;
            best_tiebreak = tie_break;
            best_id = node.id.clone();
        }
    }

    best_id
}

pub fn build_clickhouse_query(tool_call: &GraphToolCall) -> Result<ClickHouseQuery> {
    let sanitized_ids = sanitize_ids(tool_call);

    match tool_call.query_type {
        QueryType::Traversal => Ok(ClickHouseQuery {
            sql: build_traversal_query(tool_call, &sanitized_ids)?,
            description: QueryDescription::Traversal,
        }),
        QueryType::Pattern => Ok(ClickHouseQuery {
            sql: build_traversal_query(tool_call, &sanitized_ids)?,
            description: QueryDescription::Pattern,
        }),
        QueryType::Aggregation => Ok(ClickHouseQuery {
            sql: build_aggregation_query(tool_call, &sanitized_ids)?,
            description: QueryDescription::Aggregation,
        }),
        QueryType::PathFinding => Ok(ClickHouseQuery {
            sql: build_path_query(tool_call, &sanitized_ids)?,
            description: QueryDescription::Path,
        }),
    }
}

fn build_traversal_query(
    tool_call: &GraphToolCall,
    sanitized: &HashMap<String, String>,
) -> Result<String> {
    let mut ctx = QueryContext::new(tool_call, sanitized)?;
    ctx.ensure_anchor()?;
    ctx.join_relationships()?;
    ctx.attach_unjoined_nodes();
    ctx.apply_node_filters()?;
    ctx.select_all_nodes();

    if let Some(order) = &tool_call.order_by {
        ctx.apply_order(order)?;
    }
    ctx.apply_limit(tool_call.limit);

    Ok(ctx.builder.build())
}

fn build_aggregation_query(
    tool_call: &GraphToolCall,
    sanitized: &HashMap<String, String>,
) -> Result<String> {
    if tool_call.aggregations.is_empty() {
        bail!("Aggregation query must include at least one aggregation expression");
    }

    let mut ctx = QueryContext::new(tool_call, sanitized)?;
    ctx.ensure_anchor()?;
    ctx.join_relationships()?;
    ctx.attach_unjoined_nodes();
    ctx.apply_node_filters()?;
    ctx.select_aggregation_columns()?;
    ctx.apply_aggregation_order()?;
    ctx.apply_limit(tool_call.limit);

    Ok(ctx.builder.build())
}

fn build_path_query(
    tool_call: &GraphToolCall,
    sanitized: &HashMap<String, String>,
) -> Result<String> {
    let path_cfg = tool_call
        .path
        .as_ref()
        .context("PathFinding query requires path configuration")?;

    if path_cfg.max_depth == 0 {
        bail!("Path depth must be at least 1");
    }

    let ctx = QueryContext::new(tool_call, sanitized)?;
    let from_binding = ctx.binding(&path_cfg.from)?.clone();
    let to_binding = ctx.binding(&path_cfg.to)?.clone();

    let relationship_selector = RelationshipSelector {
        rel_type: path_cfg
            .rel_types
            .clone()
            .map(RelationshipType::Multiple)
            .unwrap_or(RelationshipType::Wildcard),
        from: path_cfg.from.clone(),
        to: path_cfg.to.clone(),
        min_hops: 1,
        max_hops: path_cfg.max_depth,
        direction: Direction::Outgoing,
        filters: HashMap::new(),
    };

    let specs = ctx.relationship_specs(&relationship_selector)?;
    if specs.is_empty() {
        bail!("No relationship tables found for path query");
    }

    let rel_union_sql =
        build_relationship_union_body(&specs, &relationship_selector, MatchDirection::Forward)?;

    let mut sql = String::new();
    sql.push_str("WITH RECURSIVE path_edges AS (\n");
    sql.push_str(&rel_union_sql);
    sql.push_str("\n)\n");
    sql.push_str(", path_cte AS (\n");
    sql.push_str("  SELECT from_id, to_id, 1 AS depth\n  FROM path_edges\n");
    if let Some(cond) = build_id_condition("from_id", from_binding.selector) {
        sql.push_str(&format!("  WHERE {}\n", cond));
    }
    sql.push_str(
        "  UNION ALL\n  SELECT p.from_id, e.to_id, p.depth + 1\n  FROM path_cte p\n  JOIN path_edges e ON e.from_id = p.to_id\n  WHERE p.depth < ",
    );
    sql.push_str(&path_cfg.max_depth.to_string());
    sql.push_str("\n)\n");

    let mut builder = SqlBuilder::new();
    builder.set_select(vec![
        "path_cte.from_id AS from_id".to_string(),
        "path_cte.to_id AS to_id".to_string(),
        match path_cfg.path_type {
            PathType::Shortest | PathType::AllShortest => {
                "MIN(path_cte.depth) AS path_length".to_string()
            }
            PathType::Any => "path_cte.depth AS path_length".to_string(),
        },
    ]);
    builder.set_from("path_cte");
    if let Some(cond) = build_id_condition("path_cte.to_id", to_binding.selector) {
        builder.add_where(cond);
    }
    if matches!(
        path_cfg.path_type,
        PathType::Shortest | PathType::AllShortest
    ) {
        builder.add_group_by("path_cte.from_id");
        builder.add_group_by("path_cte.to_id");
        builder.add_order_by("path_length ASC".to_string());
        builder.set_limit(Some(10));
    }

    sql.push_str(&builder.build());
    Ok(sql)
}

struct QueryContext<'a> {
    tool_call: &'a GraphToolCall,
    bindings: HashMap<String, NodeBinding<'a>>,
    builder: SqlBuilder,
    relationship_counter: usize,
    selected_columns: HashMap<String, HashSet<String>>,
    anchor_node: String,
    node_stats: HashMap<String, NodeStats>,
    alias_lookup: HashMap<String, String>,
    aggregation_aliases: Vec<String>,
}

impl<'a> QueryContext<'a> {
    fn new(tool_call: &'a GraphToolCall, sanitized: &HashMap<String, String>) -> Result<Self> {
        let node_stats = compute_node_stats(tool_call);
        let anchor_node = pick_anchor_node(tool_call, &node_stats);

        let mut bindings = HashMap::new();
        for node in &tool_call.nodes {
            let label = ensure_supported_label(node)?;
            let schema = lookup_node(&label)?;
            let alias = sanitized
                .get(&node.id)
                .cloned()
                .unwrap_or_else(|| sanitize_var_name(&node.id));
            bindings.insert(
                node.id.clone(),
                NodeBinding {
                    selector: node,
                    schema,
                    alias,
                },
            );
        }

        let alias_lookup = bindings
            .iter()
            .map(|(id, binding)| (binding.alias.clone(), id.clone()))
            .collect();

        Ok(Self {
            tool_call,
            bindings,
            builder: SqlBuilder::new(),
            relationship_counter: 0,
            selected_columns: HashMap::new(),
            anchor_node,
            node_stats,
            alias_lookup,
            aggregation_aliases: Vec::new(),
        })
    }

    fn ensure_anchor(&mut self) -> Result<()> {
        let anchor = self.anchor_node.clone();
        self.ensure_node_joined(&anchor)
    }

    fn ensure_node_joined(&mut self, node_id: &str) -> Result<()> {
        let binding = self.binding(node_id)?.clone();
        if self.builder.has_alias(&binding.alias) {
            return Ok(());
        }

        let table_expr = format!("{} AS {}", binding.table_name(), binding.alias);
        if !self.builder.is_from_set() {
            self.builder.set_from(table_expr);
        } else {
            self.builder
                .add_join(JoinType::Cross, table_expr, None::<String>);
        }
        self.builder.record_alias(binding.alias.clone());
        Ok(())
    }

    fn join_relationships(&mut self) -> Result<()> {
        let mut pending = self.ordered_relationship_indices();
        let mut progress = true;

        while !pending.is_empty() && progress {
            progress = false;
            let mut next = Vec::new();
            for idx in pending {
                if self.try_join_relationship(&self.tool_call.relationships[idx])? {
                    progress = true;
                } else {
                    next.push(idx);
                }
            }
            if progress {
                next.sort_by(|a, b| {
                    self.relationship_priority(*b)
                        .cmp(&self.relationship_priority(*a))
                });
            }
            pending = next;
        }

        for idx in pending {
            self.handle_unjoined_relationship(&self.tool_call.relationships[idx])?;
        }

        Ok(())
    }

    fn try_join_relationship(&mut self, rel: &RelationshipSelector) -> Result<bool> {
        let from_binding = self.binding(&rel.from)?.clone();
        let to_binding = self.binding(&rel.to)?.clone();
        let from_joined = self.builder.has_alias(&from_binding.alias);
        let to_joined = self.builder.has_alias(&to_binding.alias);

        if rel.max_hops > 1 || rel.min_hops > 1 {
            return Ok(false);
        }

        if !from_joined && !to_joined {
            return Ok(false);
        }

        let specs = self.relationship_specs(rel)?;
        if specs.is_empty() {
            return Ok(false);
        }

        let (anchor_binding, other_binding, match_direction) = if from_joined {
            (
                from_binding,
                to_binding,
                match rel.direction {
                    Direction::Outgoing => MatchDirection::Forward,
                    Direction::Incoming => MatchDirection::Reverse,
                    Direction::Both => MatchDirection::Both,
                },
            )
        } else {
            (
                to_binding,
                from_binding,
                match rel.direction {
                    Direction::Outgoing => MatchDirection::Reverse,
                    Direction::Incoming => MatchDirection::Forward,
                    Direction::Both => MatchDirection::Both,
                },
            )
        };

        self.join_relationship_via_table(
            &anchor_binding,
            &other_binding,
            rel,
            &specs,
            match_direction,
        )?;
        Ok(true)
    }

    fn join_relationship_via_table(
        &mut self,
        anchor_binding: &NodeBinding<'_>,
        other_binding: &NodeBinding<'_>,
        selector: &RelationshipSelector,
        specs: &[RelationshipSpec],
        direction: MatchDirection,
    ) -> Result<()> {
        let rel_alias = format!("rel{}", self.relationship_counter);
        self.relationship_counter += 1;
        let table_sql = build_relationship_join_table(specs, selector, &rel_alias, direction)?;

        let mut on_conditions = vec![format!(
            "{alias}.from_id = {anchor}.{pk}",
            alias = rel_alias,
            anchor = anchor_binding.alias,
            pk = anchor_binding.primary_key()
        )];

        if self.builder.has_alias(&other_binding.alias) {
            on_conditions.push(format!(
                "{alias}.to_id = {other}.{pk}",
                alias = rel_alias,
                other = other_binding.alias,
                pk = other_binding.primary_key()
            ));
        }

        self.builder.add_join(
            JoinType::Inner,
            table_sql,
            Some(on_conditions.join(" AND ")),
        );
        self.builder.record_alias(rel_alias.clone());

        if !self.builder.has_alias(&other_binding.alias) {
            let node_table = format!("{} AS {}", other_binding.table_name(), other_binding.alias);
            self.builder.add_join(
                JoinType::Inner,
                node_table,
                Some(format!(
                    "{alias}.to_id = {other}.{pk}",
                    alias = rel_alias,
                    other = other_binding.alias,
                    pk = other_binding.primary_key()
                )),
            );
            self.builder.record_alias(other_binding.alias.clone());
        } else {
            self.builder.add_where(format!(
                "{alias}.to_id = {other}.{pk}",
                alias = rel_alias,
                other = other_binding.alias,
                pk = other_binding.primary_key()
            ));
        }

        Ok(())
    }

    fn handle_unjoined_relationship(&mut self, rel: &RelationshipSelector) -> Result<()> {
        let from_binding = self.binding(&rel.from)?.clone();
        let to_binding = self.binding(&rel.to)?.clone();
        self.ensure_node_joined(&from_binding.selector.id)?;
        self.ensure_node_joined(&to_binding.selector.id)?;
        self.add_variable_length_condition(&from_binding, &to_binding, rel)
    }

    fn add_variable_length_condition(
        &mut self,
        from_binding: &NodeBinding<'_>,
        to_binding: &NodeBinding<'_>,
        selector: &RelationshipSelector,
    ) -> Result<()> {
        let specs = self.relationship_specs(selector)?;
        if specs.is_empty() {
            return Ok(());
        }

        let orientations: Vec<Orientation> = match selector.direction {
            Direction::Outgoing => vec![Orientation::Forward],
            Direction::Incoming => vec![Orientation::Reverse],
            Direction::Both => vec![Orientation::Forward, Orientation::Reverse],
        };

        let mut clauses = Vec::new();
        for orientation in orientations {
            for spec in &specs {
                let (start_binding, end_binding) = match orientation {
                    Orientation::Forward => (from_binding.clone(), to_binding.clone()),
                    Orientation::Reverse => (to_binding.clone(), from_binding.clone()),
                };
                for depth in selector.min_hops.max(1)..=selector.max_hops.max(1) {
                    clauses.push(build_exists_clause(
                        &start_binding,
                        &end_binding,
                        spec,
                        selector,
                        depth,
                        orientation,
                    )?);
                }
            }
        }

        if clauses.is_empty() {
            return Ok(());
        }

        let condition = if clauses.len() == 1 {
            clauses.pop().unwrap()
        } else {
            format!("({})", clauses.join(" OR "))
        };
        self.builder.add_where(condition);
        Ok(())
    }

    fn attach_unjoined_nodes(&mut self) {
        let ids: Vec<String> = self.bindings.keys().cloned().collect();
        for node_id in ids {
            let binding = match self.binding(&node_id) {
                Ok(binding) => binding.clone(),
                Err(_) => continue,
            };
            if self.builder.has_alias(&binding.alias) {
                continue;
            }
            let table_expr = format!("{} AS {}", binding.table_name(), binding.alias);
            self.builder
                .add_join(JoinType::Cross, table_expr, None::<String>);
            self.builder.record_alias(binding.alias.clone());
        }
    }

    fn apply_node_filters(&mut self) -> Result<()> {
        for node in &self.tool_call.nodes {
            let (alias, primary_key) = {
                let binding = self.binding(&node.id)?;
                (binding.alias.clone(), binding.primary_key())
            };

            if let Some(ids) = &node.node_ids {
                if !ids.is_empty() {
                    let values = ids
                        .iter()
                        .map(|id| id.to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.builder.add_where(format!(
                        "{alias}.{pk} IN ({values})",
                        alias = alias,
                        pk = primary_key
                    ));
                    self.record_column(&alias, primary_key);
                }
            }

            if let Some(range) = &node.id_range {
                self.builder.add_where(format!(
                    "{alias}.{pk} BETWEEN {start} AND {end}",
                    alias = alias,
                    pk = primary_key,
                    start = range.start,
                    end = range.end
                ));
                self.record_column(&alias, primary_key);
            }

            for (prop, filter) in &node.filters {
                if let Ok(cond) = build_filter_condition(&alias, prop, filter) {
                    self.builder.add_where(cond);
                    self.record_column(&alias, prop);
                }
            }
        }
        Ok(())
    }

    fn record_column(&mut self, alias: &str, column: &str) {
        if column.is_empty() || column == "*" {
            return;
        }
        self.selected_columns
            .entry(alias.to_string())
            .or_default()
            .insert(column.to_string());
    }

    fn select_all_nodes(&mut self) {
        let mut select_items = Vec::new();
        for binding in self.bindings.values() {
            select_items.push(format!(
                "{alias}.{pk} AS {alias}_id",
                alias = binding.alias,
                pk = binding.primary_key()
            ));
            select_items.push(format!("{}.*", binding.alias));
        }
        self.builder.set_select(select_items);
    }

    fn select_aggregation_columns(&mut self) -> Result<()> {
        let mut select_items = Vec::new();
        let mut group_by_items = Vec::new();
        self.aggregation_aliases.clear();

        for agg in &self.tool_call.aggregations {
            if let Some(group) = &agg.group_by {
                let (alias, primary_key) = {
                    let binding = self.binding(group)?;
                    (binding.alias.clone(), binding.primary_key())
                };
                let expr = format!("{alias}.{primary_key}");
                if !group_by_items.contains(&expr) {
                    group_by_items.push(expr.clone());
                    select_items.push(format!("{} AS {}_id", expr, alias));
                    self.record_column(&alias, primary_key);
                }
            }
        }

        for agg in &self.tool_call.aggregations {
            let select = build_aggregation_expr(self, agg)?;
            self.aggregation_aliases.push(select.alias.clone());
            select_items.push(select.sql);
        }

        self.builder.set_select(select_items);
        for expr in group_by_items {
            self.builder.add_group_by(expr);
        }
        Ok(())
    }

    fn apply_order(&mut self, order: &OrderBy) -> Result<()> {
        let alias = {
            let binding = self.binding(&order.node)?;
            binding.alias.clone()
        };
        let direction = match order.direction {
            OrderDirection::ASC => "ASC",
            OrderDirection::DESC => "DESC",
        };
        self.builder
            .add_order_by(format!("{alias}.{} {}", order.property, direction));
        self.record_column(&alias, &order.property);
        Ok(())
    }

    fn apply_limit(&mut self, limit: Option<u32>) {
        if let Some(limit) = limit {
            self.builder.set_limit(Some(limit));
        }
    }

    fn apply_aggregation_order(&mut self) -> Result<()> {
        if let Some(sort) = &self.tool_call.aggregation_sort {
            if sort.agg_index >= self.aggregation_aliases.len() {
                bail!(
                    "Aggregation order references invalid aggregation index {}",
                    sort.agg_index
                );
            }
            let alias = &self.aggregation_aliases[sort.agg_index];
            if alias.is_empty() {
                bail!("Aggregation order target alias is empty");
            }
            let direction = match sort.direction {
                OrderDirection::ASC => "ASC",
                OrderDirection::DESC => "DESC",
            };
            self.builder
                .add_order_by(format!("{} {}", alias, direction));
        }
        Ok(())
    }

    fn binding(&self, node_id: &str) -> Result<&NodeBinding<'a>> {
        self.bindings
            .get(node_id)
            .ok_or_else(|| anyhow!("Unknown node identifier '{}' in query planning", node_id))
    }

    fn binding_by_alias(&self, alias: &str) -> Option<&NodeBinding<'a>> {
        self.alias_lookup
            .get(alias)
            .and_then(|id| self.bindings.get(id))
    }

    fn relationship_specs(&self, rel: &RelationshipSelector) -> Result<Vec<RelationshipSpec>> {
        let from_label = self.binding(&rel.from)?.schema.label.clone();
        let to_label = self.binding(&rel.to)?.schema.label.clone();
        let infos = lookup_relationship(&rel.rel_type, Some(&from_label), Some(&to_label))?;

        let mut specs = Vec::new();
        for info in infos {
            specs.push(RelationshipSpec {
                table_name: info.table_name.clone(),
                from_column: format!("from_{}", info.from_label.as_str()),
                to_column: format!("to_{}", info.to_label.as_str()),
                additional_filters: info.additional_filters.clone(),
            });
        }
        Ok(specs)
    }

    fn ordered_relationship_indices(&self) -> Vec<usize> {
        let mut indices: Vec<_> = (0..self.tool_call.relationships.len()).collect();
        indices.sort_by(|a, b| {
            self.relationship_priority(*b)
                .cmp(&self.relationship_priority(*a))
        });
        indices
    }

    fn relationship_priority(&self, idx: usize) -> i32 {
        let rel = &self.tool_call.relationships[idx];
        let mut score = 0;
        if rel.from == self.anchor_node {
            score += 200;
        }
        if rel.to == self.anchor_node {
            score += 200;
        }
        score += self
            .node_stats
            .get(&rel.from)
            .map_or(0, |stats| stats.score());
        score += self
            .node_stats
            .get(&rel.to)
            .map_or(0, |stats| stats.score());
        if rel.direction == Direction::Both {
            score -= 5;
        }
        score -= (rel.min_hops.saturating_sub(1) as i32) * 20;
        score
    }
}

#[derive(Clone)]
struct NodeBinding<'a> {
    selector: &'a NodeSelector,
    schema: NodeSchemaInfo,
    alias: String,
}

impl<'a> NodeBinding<'a> {
    fn table_name(&self) -> &'static str {
        self.schema.table.name
    }

    fn primary_key(&self) -> &'static str {
        self.schema.primary_key
    }
}

#[derive(Clone, Copy)]
enum Orientation {
    Forward,
    Reverse,
}

#[derive(Clone, Copy)]
enum MatchDirection {
    Forward,
    Reverse,
    Both,
}

#[derive(Clone)]
struct RelationshipSpec {
    table_name: String,
    from_column: String,
    to_column: String,
    additional_filters: Vec<RelationshipFilter>,
}

fn build_relationship_join_table(
    specs: &[RelationshipSpec],
    selector: &RelationshipSelector,
    alias: &str,
    direction: MatchDirection,
) -> Result<String> {
    let body = build_relationship_union_body(specs, selector, direction)?;
    Ok(format!("({}) AS {}", body, alias))
}

fn build_relationship_union_body(
    specs: &[RelationshipSpec],
    selector: &RelationshipSelector,
    direction: MatchDirection,
) -> Result<String> {
    let mut selects = Vec::new();
    let orientations: Vec<Orientation> = match direction {
        MatchDirection::Forward => vec![Orientation::Forward],
        MatchDirection::Reverse => vec![Orientation::Reverse],
        MatchDirection::Both => vec![Orientation::Forward, Orientation::Reverse],
    };

    for orientation in orientations {
        for spec in specs {
            selects.push(build_relationship_select(spec, selector, orientation)?);
        }
    }

    let body = if selects.len() == 1 {
        selects.pop().unwrap()
    } else {
        selects.join(" UNION ALL ")
    };

    Ok(body)
}

fn build_relationship_select(
    spec: &RelationshipSpec,
    selector: &RelationshipSelector,
    orientation: Orientation,
) -> Result<String> {
    let (from_expr, to_expr) = match orientation {
        Orientation::Forward => (&spec.from_column, &spec.to_column),
        Orientation::Reverse => (&spec.to_column, &spec.from_column),
    };

    let mut conditions = Vec::new();
    for filter in &spec.additional_filters {
        conditions.push(format!(
            "t.{col} = '{val}'",
            col = filter.column,
            val = filter.value.as_sql_literal()
        ));
    }
    for (prop, filter) in &selector.filters {
        conditions.push(build_filter_condition("t", prop, filter)?);
    }

    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };

    Ok(format!(
        "SELECT t.{from_col} AS from_id, t.{to_col} AS to_id FROM {table} AS t{where}",
        from_col = from_expr,
        to_col = to_expr,
        table = spec.table_name,
        where = where_clause
    ))
}

fn build_exists_clause(
    start_binding: &NodeBinding<'_>,
    end_binding: &NodeBinding<'_>,
    spec: &RelationshipSpec,
    selector: &RelationshipSelector,
    depth: u32,
    orientation: Orientation,
) -> Result<String> {
    let mut sql = String::new();
    sql.push_str("EXISTS (\n");
    sql.push_str(&format!("  SELECT 1\n  FROM {} AS r0\n", spec.table_name));

    for idx in 1..depth {
        let (prev_col, next_col) = match orientation {
            Orientation::Forward => (&spec.to_column, &spec.from_column),
            Orientation::Reverse => (&spec.from_column, &spec.to_column),
        };
        sql.push_str(&format!(
            "  JOIN {table} AS r{idx} ON r{prev_idx}.{prev_col} = r{idx}.{next_col}\n",
            table = spec.table_name,
            idx = idx,
            prev_idx = idx - 1,
            prev_col = prev_col,
            next_col = next_col
        ));
    }

    let (start_col, end_col) = match orientation {
        Orientation::Forward => (&spec.from_column, &spec.to_column),
        Orientation::Reverse => (&spec.to_column, &spec.from_column),
    };

    let mut conditions = vec![
        format!(
            "r0.{start_col} = {start_alias}.{start_pk}",
            start_col = start_col,
            start_alias = start_binding.alias,
            start_pk = start_binding.primary_key()
        ),
        format!(
            "r{last}.{end_col} = {end_alias}.{end_pk}",
            last = depth - 1,
            end_col = end_col,
            end_alias = end_binding.alias,
            end_pk = end_binding.primary_key()
        ),
    ];

    for filter in &spec.additional_filters {
        conditions.push(format!(
            "r0.{col} = '{val}'",
            col = filter.column,
            val = filter.value.as_sql_literal()
        ));
    }

    for (prop, filter) in &selector.filters {
        conditions.push(build_filter_condition("r0", prop, filter)?);
    }

    sql.push_str("  WHERE ");
    sql.push_str(&conditions.join(" AND "));
    sql.push_str("\n)");
    Ok(sql)
}

struct AggregationSelect {
    sql: String,
    alias: String,
}

fn build_aggregation_expr(
    ctx: &mut QueryContext<'_>,
    agg: &Aggregation,
) -> Result<AggregationSelect> {
    let target_alias = if let Some(target) = &agg.target {
        ctx.binding(target)?.alias.clone()
    } else {
        "*".to_string()
    };

    let select = match agg.function {
        AggFunction::Count => {
            if target_alias == "*" {
                let alias_name = agg.alias.clone().unwrap_or_else(|| "count".to_string());
                AggregationSelect {
                    sql: format!("COUNT(*) AS {}", alias_name),
                    alias: alias_name,
                }
            } else if let Some(binding) = ctx.binding_by_alias(&target_alias) {
                let pk = binding.primary_key();
                ctx.record_column(&target_alias, pk);
                let alias_name = agg
                    .alias
                    .clone()
                    .unwrap_or_else(|| format!("{}_count", target_alias));
                AggregationSelect {
                    sql: format!("COUNT(DISTINCT {}.{}) AS {}", target_alias, pk, alias_name),
                    alias: alias_name,
                }
            } else {
                let alias_name = agg
                    .alias
                    .clone()
                    .unwrap_or_else(|| format!("{}_count", target_alias));
                AggregationSelect {
                    sql: format!("COUNT({}) AS {}", target_alias, alias_name),
                    alias: alias_name,
                }
            }
        }
        AggFunction::Sum | AggFunction::Avg | AggFunction::Min | AggFunction::Max => {
            let property = agg
                .property
                .as_ref()
                .context("Aggregation requires a property")?;
            ctx.record_column(&target_alias, property);
            let func = match agg.function {
                AggFunction::Sum => "SUM",
                AggFunction::Avg => "AVG",
                AggFunction::Min => "MIN",
                AggFunction::Max => "MAX",
                _ => unreachable!(),
            };
            let alias_name = agg
                .alias
                .clone()
                .unwrap_or_else(|| format!("{}_{}", property, func.to_lowercase()));
            AggregationSelect {
                sql: format!("{}({}.{}) AS {}", func, target_alias, property, alias_name),
                alias: alias_name,
            }
        }
        AggFunction::Collect => {
            if let Some(property) = &agg.property {
                ctx.record_column(&target_alias, property);
                let alias_name = agg
                    .alias
                    .clone()
                    .unwrap_or_else(|| format!("{}_list", property));
                AggregationSelect {
                    sql: format!(
                        "arrayDistinct(groupArray({}.{})) AS {}",
                        target_alias, property, alias_name
                    ),
                    alias: alias_name,
                }
            } else {
                let alias_name = agg
                    .alias
                    .clone()
                    .unwrap_or_else(|| format!("{}_list", target_alias));
                AggregationSelect {
                    sql: format!(
                        "arrayDistinct(groupArray({})) AS {}",
                        target_alias, alias_name
                    ),
                    alias: alias_name,
                }
            }
        }
    };

    Ok(select)
}

fn build_filter_condition(alias: &str, property: &str, filter: &Filter) -> Result<String> {
    let qualified = format!("{}.{}", alias, property);
    Ok(match filter {
        Filter::Simple(value) => format!("{} = {}", qualified, format_filter_value(value)),
        Filter::Advanced(prop) => match prop {
            PropertyFilter::Eq(value) => format!("{} = {}", qualified, format_filter_value(value)),
            PropertyFilter::Gt(value) => format!("{} > {}", qualified, format_filter_value(value)),
            PropertyFilter::Lt(value) => format!("{} < {}", qualified, format_filter_value(value)),
            PropertyFilter::Gte(value) => {
                format!("{} >= {}", qualified, format_filter_value(value))
            }
            PropertyFilter::Lte(value) => {
                format!("{} <= {}", qualified, format_filter_value(value))
            }
            PropertyFilter::In(values) => {
                let list = values
                    .iter()
                    .map(format_filter_value)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} IN ({})", qualified, list)
            }
            PropertyFilter::Contains(value) => {
                format!("{} LIKE '%{}%'", qualified, escape_like(value))
            }
            PropertyFilter::StartsWith(value) => {
                format!("{} LIKE '{}%'", qualified, escape_like(value))
            }
            PropertyFilter::EndsWith(value) => {
                format!("{} LIKE '%{}'", qualified, escape_like(value))
            }
            PropertyFilter::IsNull => format!("{} IS NULL", qualified),
            PropertyFilter::IsNotNull => format!("{} IS NOT NULL", qualified),
        },
    })
}

fn format_filter_value(value: &FilterValue) -> String {
    match value {
        FilterValue::Int64(v) => v.to_string(),
        FilterValue::String(s) => format!("'{}'", s.replace("'", "''")),
        FilterValue::Boolean(b) => (if *b { "TRUE" } else { "FALSE" }).to_string(),
        FilterValue::List(values) => {
            let list = values
                .iter()
                .map(format_filter_value)
                .collect::<Vec<_>>()
                .join(", ");
            format!("({})", list)
        }
    }
}

fn escape_like(value: &str) -> String {
    value.replace('%', "\\%").replace('_', "\\_")
}

fn build_id_condition(column: &str, selector: &NodeSelector) -> Option<String> {
    selector.node_ids.as_ref().map(|ids| {
        let values = ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        format!("{} IN ({})", column, values)
    })
}

fn ensure_supported_label(node: &NodeSelector) -> Result<NodeLabel> {
    node.label
        .as_ref()
        .cloned()
        .context("Node selector must include a label")
}

fn sanitize_ids(tool_call: &GraphToolCall) -> HashMap<String, String> {
    let mut sanitized = HashMap::new();

    for node in &tool_call.nodes {
        sanitized.insert(node.id.clone(), sanitize_var_name(&node.id));
    }

    for rel in &tool_call.relationships {
        sanitized
            .entry(rel.from.clone())
            .or_insert_with(|| sanitize_var_name(&rel.from));
        sanitized
            .entry(rel.to.clone())
            .or_insert_with(|| sanitize_var_name(&rel.to));
    }

    if let Some(path) = &tool_call.path {
        sanitized
            .entry(path.from.clone())
            .or_insert_with(|| sanitize_var_name(&path.from));
        sanitized
            .entry(path.to.clone())
            .or_insert_with(|| sanitize_var_name(&path.to));
    }

    for agg in &tool_call.aggregations {
        if let Some(target) = &agg.target {
            sanitized
                .entry(target.clone())
                .or_insert_with(|| sanitize_var_name(target));
        }
        if let Some(group) = &agg.group_by {
            sanitized
                .entry(group.clone())
                .or_insert_with(|| sanitize_var_name(group));
        }
    }

    sanitized
}

fn sanitize_var_name(name: &str) -> String {
    const RESERVED: &[&str] = &[
        "group", "order", "match", "return", "where", "with", "union", "create", "delete", "set",
        "remove", "merge", "call", "yield", "distinct", "as", "by", "limit", "skip", "asc", "desc",
        "and", "or", "not", "null", "true", "false", "in", "is",
    ];

    let lowered = name.to_ascii_lowercase();
    if RESERVED.contains(&lowered.as_str()) {
        format!("{}_var", name)
    } else {
        name.to_string()
    }
}

trait RelationshipFilterValueExt {
    fn as_sql_literal(&self) -> String;
}

impl RelationshipFilterValueExt for super::schema::FilterValue {
    fn as_sql_literal(&self) -> String {
        match self {
            super::schema::FilterValue::String(v) => v.replace("'", "''"),
        }
    }
}
