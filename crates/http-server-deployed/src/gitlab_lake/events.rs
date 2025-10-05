use crate::siphon_proto::siphon::v1::{value, ReplicationEvent, Value};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct UserEvent {
    pub id: i64,
    pub username: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub state: Option<String>,
    pub admin: bool,
    pub organization_id: Option<i64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NamespaceEvent {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub namespace_type: Option<String>,
    pub parent_id: Option<i64>,
    pub organization_id: Option<i64>,
    pub traversal_ids: Vec<i64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ProjectEvent {
    pub id: i64,
    pub name: String,
    pub path: Option<String>,
    pub namespace_id: i64,
    pub visibility_level: Option<i16>,
    pub description: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct IssueEvent {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
    pub project_id: Option<i64>,
    pub namespace_id: i64,
    pub author_id: Option<i64>,
    pub state_id: i16,
    pub iid: Option<i64>,
    pub confidential: bool,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub closed_at: Option<String>,
    pub closed_by_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct MergeRequestEvent {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
    pub target_project_id: i64,
    pub source_project_id: Option<i64>,
    pub author_id: Option<i64>,
    pub state_id: i16,
    pub iid: Option<i64>,
    pub draft: bool,
    pub source_branch: String,
    pub target_branch: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub merged_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MergeRequestClosesIssueEvent {
    pub id: i64,
    pub merge_request_id: i64,
    pub issue_id: i64,
    pub project_id: i64,
    pub from_mr_description: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy)]
pub enum IssueLinkType {
    RelatesTo = 0,
    Blocks = 1,
    IsBlockedBy = 2,
}

#[derive(Debug, Clone)]
pub struct IssueLinkEvent {
    pub id: i64,
    pub source_id: i64,
    pub target_id: i64,
    pub link_type: IssueLinkType,
    pub namespace_id: i64,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NoteEvent {
    pub id: i64,
    pub note: Option<String>,
    pub noteable_type: Option<String>,
    pub noteable_id: Option<i64>,
    pub author_id: Option<i64>,
    pub project_id: Option<i64>,
    pub namespace_id: Option<i64>,
    pub system: bool,
    pub confidential: bool,
    pub internal: bool,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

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

fn render_value(proto_value: &Value) -> String {
    match proto_value.value.as_ref() {
        Some(value::Value::StringValue(v)) => {
            if v.starts_with("\\x") {
                v[2..].to_string()
            } else {
                v.clone()
            }
        }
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

pub fn parse_int64_array(s: &str) -> Vec<i64> {
    if s == "NULL" || s.is_empty() || s == "[]" {
        return Vec::new();
    }

    let trimmed = s.trim_start_matches('[').trim_end_matches(']');
    if trimmed.is_empty() {
        return Vec::new();
    }

    trimmed
        .split(',')
        .filter_map(|v| v.trim().parse::<i64>().ok())
        .collect()
}
