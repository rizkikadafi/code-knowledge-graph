use std::collections::HashMap;

use anyhow::{anyhow, Context, Result};

use crate::siphon_proto::siphon::v1::{value, ReplicationEvent, Value};

use super::delta_writer::{ColumnType, ColumnValue, RawChange, RowOp, TableSpec};

pub fn collect_fields(
    event: &ReplicationEvent,
    column_names: &[String],
) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for column in &event.columns {
        if let Some(name) = column_names.get(column.column_index as usize) {
            let value = column
                .value
                .as_ref()
                .map(render_value)
                .unwrap_or_else(|| "NULL".to_string());
            map.insert(name.clone(), value);
        }
    }
    map
}

pub fn parse_change(
    spec: &TableSpec,
    fields: &HashMap<String, String>,
    operation: RowOp,
) -> Result<Option<RawChange>> {
    // For single primary key, use the key field
    // For composite keys, use the first key as the main key and add others to composite_key
    let first_pk = spec
        .primary_key
        .first()
        .ok_or_else(|| anyhow!("No primary key defined"))?;
    let id_value = match fields.get(*first_pk) {
        Some(value) if value != "NULL" => value,
        _ => return Ok(None),
    };
    let key = id_value
        .parse::<i64>()
        .with_context(|| format!("Failed to parse primary key '{}'", id_value))?;

    match operation {
        RowOp::Delete => {
            let mut change = RawChange::delete(key);
            // For composite keys, add all key fields including the first one
            if spec.primary_key.len() > 1 {
                for pk in spec.primary_key {
                    if let Some(value) = fields.get(*pk) {
                        if value != "NULL" {
                            let pk_value = value.parse::<i64>().with_context(|| {
                                format!("Failed to parse composite key field '{}'", pk)
                            })?;
                            change = change.with_composite_key(pk, pk_value);
                        }
                    }
                }
            }
            Ok(Some(change))
        }
        RowOp::Upsert => {
            let mut change = RawChange::upsert(key);
            // For composite keys, add all key fields including the first one
            if spec.primary_key.len() > 1 {
                for pk in spec.primary_key {
                    if let Some(value) = fields.get(*pk) {
                        if value != "NULL" {
                            let pk_value = value.parse::<i64>().with_context(|| {
                                format!("Failed to parse composite key field '{}'", pk)
                            })?;
                            change = change.with_composite_key(pk, pk_value);
                        }
                    }
                }
            }
            // Add regular column updates (excluding primary key columns)
            for column in spec.columns {
                if let Some(raw_value) = fields.get(column.name) {
                    let parsed = parse_column_value(column.ty, raw_value)?;
                    change.push_update(column.name, parsed);
                }
            }
            Ok(Some(change))
        }
    }
}

fn parse_column_value(column_type: ColumnType, raw: &str) -> Result<Option<ColumnValue>> {
    if raw.eq_ignore_ascii_case("NULL") {
        return Ok(None);
    }

    let value = match column_type {
        ColumnType::String => ColumnValue::String(raw.to_string()),
        ColumnType::Boolean => {
            let normalized = raw.to_ascii_lowercase();
            let bool_value = match normalized.as_str() {
                "true" | "t" | "1" => true,
                "false" | "f" | "0" => false,
                other => return Err(anyhow!("Unable to parse boolean value '{}'", other)),
            };
            ColumnValue::Boolean(bool_value)
        }
        ColumnType::Int64 => ColumnValue::Int64(raw.parse::<i64>()?),
        ColumnType::Int64List => ColumnValue::Int64List(parse_int64_list(raw)?),
    };

    Ok(Some(value))
}

fn parse_int64_list(raw: &str) -> Result<Vec<i64>> {
    let trimmed = raw.trim();
    let slice = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .or_else(|| trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
        .context(format!("Invalid INT64 array representation: {raw}"))?;

    if slice.trim().is_empty() {
        return Ok(Vec::new());
    }

    slice
        .split(',')
        .map(|part| {
            let item = part.trim();
            item.parse::<i64>()
                .with_context(|| format!("Failed to parse INT64 value '{item}' in array {raw}"))
        })
        .collect()
}

fn render_value(proto_value: &Value) -> String {
    match proto_value.value.as_ref() {
        Some(value::Value::StringValue(v)) => v
            .strip_prefix("\\x")
            .map(|stripped| stripped.to_string())
            .unwrap_or_else(|| v.clone()),
        Some(value::Value::Int64Value(v)) => v.to_string(),
        Some(value::Value::Int16Value(v)) => v.to_string(),
        Some(value::Value::DoubleValue(v)) => v.to_string(),
        Some(value::Value::TimestampValue(ts)) => format!("{}_{}", ts.seconds, ts.nanos),
        Some(value::Value::BooleanValue(v)) => v.to_string(),
        Some(value::Value::Int64ArrayValue(arr)) => {
            let vals: Vec<String> = arr.values.iter().map(|v| v.to_string()).collect();
            format!("[{}]", vals.join(","))
        }
        Some(value::Value::Int16ArrayValue(arr)) => {
            let vals: Vec<String> = arr.values.iter().map(|v| v.to_string()).collect();
            format!("[{}]", vals.join(","))
        }
        Some(value::Value::TextArrayValue(arr)) => format!("{:?}", arr.values),
        Some(value::Value::ToastMarker(_)) => "TOASTED".to_string(),
        None => "NULL".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitlab_lake::delta_writer::{ColumnSpec, ColumnType, TableSpec};

    const TEST_COLUMNS: &[ColumnSpec] = &[
        ColumnSpec::new("title", ColumnType::String, true),
        ColumnSpec::new("description", ColumnType::String, true),
        ColumnSpec::new("state_id", ColumnType::Int64, false),
    ];

    const TEST_SPEC: TableSpec = TableSpec {
        name: "issues",
        primary_key: &["id"],
        columns: TEST_COLUMNS,
        partition_columns: &[],
    };

    #[test]
    fn parse_change_skips_missing_columns() {
        let mut fields = HashMap::new();
        fields.insert("id".into(), "1".into());
        fields.insert("title".into(), "Updated".into());
        // `description` intentionally omitted to simulate sparse update.
        fields.insert("state_id".into(), "2".into());

        let change = parse_change(&TEST_SPEC, &fields, RowOp::Upsert)
            .expect("parse should succeed")
            .expect("change should exist");

        assert_eq!(change.key, 1);
        assert_eq!(change.updates.len(), 2);
        assert!(change.updates.iter().any(|update| update.name == "title"));
        assert!(change
            .updates
            .iter()
            .any(|update| update.name == "state_id"));
        assert!(!change
            .updates
            .iter()
            .any(|update| update.name == "description"));
    }
}
