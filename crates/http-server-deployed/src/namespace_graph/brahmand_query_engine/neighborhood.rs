use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use serde_json::{Map as JsonMap, Value as JsonValue};

use crate::namespace_graph::data_model::NAMESPACE_RELATIONSHIP_TABLES;
use crate::namespace_graph::querying::types::QueryError;
use crate::namespace_graph::querying::{QueryResponse, QueryingService};
use crate::namespace_graph::tools::schema::{NodeLabel, RelationshipType};

use super::schema::{lookup_node, lookup_relationship, NodeSchemaInfo};

#[derive(Debug, Clone)]
pub struct NeighborhoodRequest {
    pub start_label: NodeLabel,
    pub start_id: i64,
    pub max_hops: u32,
    pub limit: Option<u32>,
    pub include_labels: Option<HashSet<NodeLabel>>,
    pub exclude_labels: Option<HashSet<NodeLabel>>,
    pub relationship_types: Option<HashSet<String>>, // Uppercase names
}

#[derive(Debug, Clone)]
pub struct NeighborhoodResult {
    pub sql: Vec<String>,
    pub nodes: Vec<JsonValue>,
    pub relationships: Vec<JsonValue>,
}

pub fn explore_neighborhood(
    service: &QueryingService,
    db_path: &PathBuf,
    request: NeighborhoodRequest,
) -> Result<NeighborhoodResult, QueryError> {
    let max_depth = request.max_hops.max(1);
    let limit_value = request.limit.unwrap_or(30);
    let query_limit = if limit_value == 0 {
        None
    } else {
        Some(limit_value)
    };

    let edge_union = build_edge_union_sql(request.relationship_types.as_ref())?;
    if edge_union.is_empty() {
        return Err(QueryError::new(
            "No relationship tables available to explore neighborhood",
        ));
    }

    let recursive_sql = build_recursive_sql(&edge_union, request.start_id, max_depth, query_limit);

    let executed_sql = vec![recursive_sql.clone()];
    let response = service
        .execute_sql(db_path.clone(), &recursive_sql, None)
        .map_err(|e| QueryError::new(format!("ClickHouse query failed: {}", e)))?;

    build_neighborhood_response(service, db_path, &request, response, executed_sql)
}

fn build_edge_union_sql(filter: Option<&HashSet<String>>) -> Result<String, QueryError> {
    let mut selects = Vec::new();

    for rel_table in NAMESPACE_RELATIONSHIP_TABLES {
        let base_name_upper = rel_table.name.to_ascii_uppercase();

        for (from_table, to_table) in rel_table.from_to_pairs {
            let Some(from_label) = NodeLabel::from_str(from_table.name) else {
                continue;
            };
            let Some(to_label) = NodeLabel::from_str(to_table.name) else {
                continue;
            };

            let infos = lookup_relationship(
                &RelationshipType::Single(rel_table.name.to_string()),
                Some(&from_label),
                Some(&to_label),
            )
            .map_err(|e| {
                QueryError::new(format!(
                    "Failed to resolve relationship {}: {}",
                    rel_table.name, e
                ))
            })?;

            for info in infos {
                let physical_upper = info.table_name.to_ascii_uppercase();
                if let Some(filter_set) = filter {
                    if !filter_set.contains(&base_name_upper)
                        && !filter_set.contains(&physical_upper)
                    {
                        continue;
                    }
                }

                let from_col = format!("from_{}", info.from_label.as_str());
                let to_col = format!("to_{}", info.to_label.as_str());

                selects.push(format!(
                    "SELECT \
                        CAST({from_col} AS Int64) AS src_id, \
                        '{src_label}' AS src_label, \
                        CAST({to_col} AS Int64) AS dst_id, \
                        '{dst_label}' AS dst_label, \
                        '{rel_table}' AS rel_name \
                    FROM {table}",
                    from_col = from_col,
                    to_col = to_col,
                    src_label = info.from_label.as_str(),
                    dst_label = info.to_label.as_str(),
                    rel_table = rel_table.name,
                    table = info.table_name,
                ));

                // Include reverse orientation to support bidirectional traversal.
                selects.push(format!(
                    "SELECT \
                        CAST({to_col} AS Int64) AS src_id, \
                        '{dst_label}' AS src_label, \
                        CAST({from_col} AS Int64) AS dst_id, \
                        '{src_label}' AS dst_label, \
                        '{rel_table}' AS rel_name \
                    FROM {table}",
                    from_col = from_col,
                    to_col = to_col,
                    src_label = info.from_label.as_str(),
                    dst_label = info.to_label.as_str(),
                    rel_table = rel_table.name,
                    table = info.table_name,
                ));
            }
        }
    }

    Ok(selects.join("\n    UNION ALL\n    "))
}

fn build_recursive_sql(
    edge_union_sql: &str,
    start_id: i64,
    max_depth: u32,
    limit: Option<u32>,
) -> String {
    let mut sql = String::new();
    let max_depth = max_depth.max(1);
    let indented_union = edge_union_sql
        .lines()
        .map(|line| format!("    {}", line))
        .collect::<Vec<_>>()
        .join("\n");

    writeln!(
        &mut sql,
        "WITH RECURSIVE edge_pool AS (\n{union}\n),",
        union = indented_union
    )
    .unwrap();

    writeln!(
        &mut sql,
        "path AS (\n        SELECT\n            src_label,\n            src_id,\n            dst_label,\n            dst_id,\n            rel_name,\n            1 AS depth,\n            array(\n                concat(src_label, ':', toString(src_id)),\n                concat(dst_label, ':', toString(dst_id))\n            ) AS visited\n        FROM edge_pool\n        WHERE src_id = {start_id}\n      UNION ALL\n        SELECT\n            edge.src_label,\n            edge.src_id,\n            edge.dst_label,\n            edge.dst_id,\n            edge.rel_name,\n            path.depth + 1 AS depth,\n            arrayConcat(path.visited, [concat(edge.dst_label, ':', toString(edge.dst_id))])\n        FROM path\n        INNER JOIN edge_pool AS edge ON edge.src_id = path.dst_id\n        WHERE path.depth < {max_depth}\n          AND NOT has(path.visited, concat(edge.dst_label, ':', toString(edge.dst_id)))\n    )\nSELECT\n    src_label,\n    src_id,\n    dst_label,\n    dst_id,\n    rel_name,\n    min(depth) AS depth\nFROM path\nGROUP BY src_label, src_id, dst_label, dst_id, rel_name\nORDER BY depth ASC",
        start_id = start_id,
        max_depth = max_depth
    )
    .unwrap();

    if let Some(limit) = limit.filter(|v| *v > 0) {
        writeln!(&mut sql, "\nLIMIT {}", limit).unwrap();
    } else {
        sql.push('\n');
    }

    sql
}

fn build_neighborhood_response(
    service: &QueryingService,
    db_path: &PathBuf,
    request: &NeighborhoodRequest,
    response: QueryResponse,
    mut executed_sql: Vec<String>,
) -> Result<NeighborhoodResult, QueryError> {
    let include_labels = request.include_labels.as_ref();
    let exclude_labels = request.exclude_labels.as_ref();

    let mut node_ids: HashMap<NodeLabel, HashSet<i64>> = HashMap::new();
    node_ids
        .entry(request.start_label.clone())
        .or_default()
        .insert(request.start_id);

    let mut relationships = Vec::new();
    let mut relationship_keys: HashSet<String> = HashSet::new();

    for row in response.rows {
        let src_label_str = row
            .get("src_label")
            .and_then(|v| v.as_str())
            .ok_or_else(|| QueryError::new("Missing src_label in neighborhood query result"))?;
        let dst_label_str = row
            .get("dst_label")
            .and_then(|v| v.as_str())
            .ok_or_else(|| QueryError::new("Missing dst_label in neighborhood query result"))?;

        let Some(src_label) = NodeLabel::from_str(src_label_str) else {
            continue;
        };
        let Some(dst_label) = NodeLabel::from_str(dst_label_str) else {
            continue;
        };

        let src_id = row
            .get("src_id")
            .and_then(value_to_i64)
            .ok_or_else(|| QueryError::new("Invalid src_id value"))?;
        let dst_id = row
            .get("dst_id")
            .and_then(value_to_i64)
            .ok_or_else(|| QueryError::new("Invalid dst_id value"))?;

        let rel_name = row
            .get("rel_name")
            .and_then(|v| v.as_str())
            .unwrap_or("UNKNOWN")
            .to_string();
        let depth = row.get("depth").and_then(|v| v.as_u64()).unwrap_or(1);

        let is_src_start = src_label == request.start_label && src_id == request.start_id;

        let include_src =
            should_include_node(&src_label, is_src_start, include_labels, exclude_labels);
        let include_dst = should_include_node(&dst_label, false, include_labels, exclude_labels);

        if include_src {
            node_ids
                .entry(src_label.clone())
                .or_default()
                .insert(src_id);
        }
        if include_dst {
            node_ids
                .entry(dst_label.clone())
                .or_default()
                .insert(dst_id);
        }

        if include_src && include_dst {
            let rel_key = format!(
                "{}::{}:{}->{}:{}",
                rel_name,
                src_label.as_str(),
                src_id,
                dst_label.as_str(),
                dst_id
            );
            if relationship_keys.insert(rel_key) {
                let mut rel_obj = JsonMap::new();
                rel_obj.insert("_label".into(), JsonValue::String(rel_name.clone()));
                rel_obj.insert(
                    "_src".into(),
                    JsonValue::String(node_key(&src_label, src_id)),
                );
                rel_obj.insert(
                    "_dst".into(),
                    JsonValue::String(node_key(&dst_label, dst_id)),
                );
                rel_obj.insert(
                    "src_label".into(),
                    JsonValue::String(src_label.as_str().to_string()),
                );
                rel_obj.insert(
                    "dst_label".into(),
                    JsonValue::String(dst_label.as_str().to_string()),
                );
                rel_obj.insert("depth".into(), JsonValue::from(depth));

                relationships.push(JsonValue::Object(rel_obj));
            }
        }
    }

    let mut nodes_map: HashMap<String, JsonValue> = HashMap::new();

    for (label, ids) in node_ids {
        let fetched = fetch_nodes_for_label(service, db_path, &label, &ids, &mut executed_sql)?;
        for (id, node) in fetched {
            nodes_map.insert(node_key(&label, id), node);
        }
    }

    let mut nodes: Vec<_> = nodes_map.into_iter().collect();
    nodes.sort_by(|a, b| a.0.cmp(&b.0));
    let nodes = nodes.into_iter().map(|(_, v)| v).collect();

    Ok(NeighborhoodResult {
        sql: executed_sql,
        nodes,
        relationships,
    })
}

fn fetch_nodes_for_label(
    service: &QueryingService,
    db_path: &PathBuf,
    label: &NodeLabel,
    ids: &HashSet<i64>,
    executed_sql: &mut Vec<String>,
) -> Result<Vec<(i64, JsonValue)>, QueryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let schema =
        lookup_node(label).map_err(|e| QueryError::new(format!("Node lookup failed: {}", e)))?;

    let mut sorted_ids: Vec<i64> = ids.iter().copied().collect();
    sorted_ids.sort_unstable();

    let select_columns: Vec<String> = schema
        .table
        .columns
        .iter()
        .map(|col| col.name.to_string())
        .collect();
    let select_clause = select_columns.join(", ");
    let id_list = sorted_ids
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(", ");

    let query = format!(
        "SELECT {} FROM {} WHERE {} IN ({})",
        select_clause, schema.table.name, schema.primary_key, id_list
    );
    executed_sql.push(query.clone());

    let response = service
        .execute_sql(db_path.clone(), &query, None)
        .map_err(|e| QueryError::new(format!("ClickHouse query failed: {}", e)))?;

    let mut results = Vec::new();
    for row in response.rows {
        if let Some(id_value) = row.get(schema.primary_key) {
            if let Some(id) = value_to_i64(id_value) {
                let node_json = normalize_graph_json_value(build_node_json(label, &schema, &row));
                results.push((id, node_json));
            }
        }
    }

    Ok(results)
}

fn should_include_node(
    label: &NodeLabel,
    is_start: bool,
    include_filter: Option<&HashSet<NodeLabel>>,
    exclude_filter: Option<&HashSet<NodeLabel>>,
) -> bool {
    if let Some(exclude) = exclude_filter {
        if exclude.contains(label) && !is_start {
            return false;
        }
    }

    if is_start {
        return true;
    }

    if let Some(include) = include_filter {
        include.contains(label)
    } else {
        true
    }
}

fn node_key(label: &NodeLabel, id: i64) -> String {
    format!("{}:{}", label.as_str(), id)
}

fn build_node_json(
    label: &NodeLabel,
    schema: &NodeSchemaInfo,
    row: &HashMap<String, JsonValue>,
) -> JsonValue {
    let mut obj = JsonMap::new();
    obj.insert(
        "_label".into(),
        JsonValue::String(label.as_str().to_string()),
    );

    if let Some(id_value) = row.get(schema.primary_key) {
        if let Some(id) = value_to_i64(id_value) {
            obj.insert("_id".into(), JsonValue::String(node_key(label, id)));
        }
        obj.insert(schema.primary_key.to_string(), id_value.clone());
    }

    for column in schema.table.columns {
        if let Some(value) = row.get(column.name) {
            obj.insert(column.name.to_string(), value.clone());
        }
    }

    JsonValue::Object(obj)
}

fn value_to_i64(value: &JsonValue) -> Option<i64> {
    if let Some(v) = value.as_i64() {
        return Some(v);
    }
    if let Some(v) = value.as_u64() {
        return i64::try_from(v).ok();
    }
    value.as_str().and_then(|s| s.parse::<i64>().ok())
}

pub fn normalize_graph_json_value(value: JsonValue) -> JsonValue {
    match value {
        JsonValue::Object(map) => {
            let mut normalized = JsonMap::with_capacity(map.len());
            for (key, val) in map {
                let normalized_value = normalize_graph_json_value(val);
                if normalized_value.is_null() {
                    continue;
                }
                normalized.insert(normalize_key(&key), normalized_value);
            }
            JsonValue::Object(normalized)
        }
        JsonValue::Array(items) => JsonValue::Array(
            items
                .into_iter()
                .map(normalize_graph_json_value)
                .filter(|v| !v.is_null())
                .collect(),
        ),
        other => other,
    }
}

fn normalize_key(key: &str) -> String {
    match key {
        "_ID" => "_id".to_string(),
        "_LABEL" => "_label".to_string(),
        "_SRC" => "_src".to_string(),
        "_DST" => "_dst".to_string(),
        "_NODES" => "_nodes".to_string(),
        "_RELS" => "_rels".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recursive_sql_is_clickhouse_compliant() {
        let union_sql = "SELECT 1 AS src_id, 'label_a' AS src_label, 2 AS dst_id, 'label_b' AS dst_label, 'REL' AS rel_name";
        let sql = build_recursive_sql(union_sql, 42, 3, Some(10));

        assert!(sql.starts_with("WITH RECURSIVE edge_pool AS"));
        assert!(sql.contains("WHERE src_id = 42"));
        assert!(sql.contains("path.depth < 3"));
        assert!(sql.trim_end().ends_with("LIMIT 10"));
    }

    #[test]
    fn recursive_sql_without_limit_adds_trailing_newline() {
        let union_sql = "SELECT 1";
        let sql = build_recursive_sql(union_sql, 1, 1, None);
        assert!(sql.ends_with('\n'));
    }
}
