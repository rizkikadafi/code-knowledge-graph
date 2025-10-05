use std::collections::HashMap;
use tracing::{debug, error, info, warn};

use crate::gitlab_client::GitLabClient;
use crate::index::DataRoot;
use crate::siphon_proto::siphon::v1::{value, LogicalReplicationEvents, ReplicationEvent, Value};

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct BranchPushEvent {
    pub event_id: i64,
    pub project_id: Option<i64>,
    pub author_id: i64,
    pub ref_name: Option<String>,
    pub ref_type: RefType,
    pub action: PushAction,
    pub commit_from: Option<String>,
    pub commit_to: Option<String>,
    pub commit_count: i64,
    pub commit_title: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy)]
pub enum RefType {
    Branch = 0,
    Tag = 1,
}

#[derive(Debug, Clone, Copy)]
pub enum PushAction {
    Created = 0,
    Removed = 1,
    Pushed = 2,
}

#[derive(Clone, Debug)]
struct EventInfo {
    project_id: Option<i64>,
    author_id: i64,
    created_at: String,
}

pub struct BranchPushProcessor {
    events_cache: HashMap<i64, EventInfo>,
    gitlab_client: GitLabClient,
    data_root: DataRoot,
}

impl BranchPushProcessor {
    pub fn new(gitlab_client: GitLabClient, data_root: DataRoot) -> Self {
        info!("Initialized BranchPushProcessor");
        Self {
            events_cache: HashMap::new(),
            gitlab_client,
            data_root,
        }
    }

    pub fn process_events(&mut self, events: &LogicalReplicationEvents) {
        match events.table.as_str() {
            "events" => self.process_event_table(events),
            "push_event_payloads" => self.process_push_payloads(events),
            _ => {}
        }
    }

    fn process_event_table(&mut self, events: &LogicalReplicationEvents) {
        for event in &events.events {
            let fields = collect_fields(event, &events.columns);

            if let Some(action) = fields.get("action").and_then(|v| v.parse::<i8>().ok()) {
                if action == 5 {
                    if let Some(event_id) = fields.get("id").and_then(|v| v.parse::<i64>().ok()) {
                        self.events_cache.insert(
                            event_id,
                            EventInfo {
                                project_id: fields.get("project_id").and_then(|v| v.parse().ok()),
                                author_id: fields
                                    .get("author_id")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0),
                                created_at: fields.get("created_at").cloned().unwrap_or_default(),
                            },
                        );
                        debug!(event_id = event_id, "Cached push event");
                    }
                }
            }
        }
    }

    fn process_push_payloads(&mut self, events: &LogicalReplicationEvents) {
        for event in &events.events {
            let fields = collect_fields(event, &events.columns);

            if let Some(event_id) = fields.get("event_id").and_then(|v| v.parse::<i64>().ok()) {
                let ref_type_val = fields
                    .get("ref_type")
                    .and_then(|v| v.parse::<i8>().ok())
                    .unwrap_or(0);
                let ref_type = if ref_type_val == 1 {
                    RefType::Tag
                } else {
                    RefType::Branch
                };

                if matches!(ref_type, RefType::Branch) {
                    let event_info = self.events_cache.get(&event_id);

                    let push_event = BranchPushEvent {
                        event_id,
                        project_id: event_info
                            .and_then(|e| e.project_id)
                            .or_else(|| fields.get("project_id").and_then(|v| v.parse().ok())),
                        author_id: event_info.map(|e| e.author_id).unwrap_or(0),
                        ref_name: fields.get("ref").cloned(),
                        ref_type,
                        action: match fields
                            .get("action")
                            .and_then(|v| v.parse::<i8>().ok())
                            .unwrap_or(2)
                        {
                            0 => PushAction::Created,
                            1 => PushAction::Removed,
                            _ => PushAction::Pushed,
                        },
                        commit_from: fields.get("commit_from").cloned(),
                        commit_to: fields.get("commit_to").cloned(),
                        commit_count: fields
                            .get("commit_count")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0),
                        commit_title: fields.get("commit_title").cloned(),
                        created_at: event_info.map(|e| e.created_at.clone()).unwrap_or_default(),
                    };

                    self.handle_branch_push(push_event);
                }
            }
        }
    }

    fn handle_branch_push(&self, event: BranchPushEvent) {
        if !matches!(event.action, PushAction::Pushed) {
            debug!(
                event_id = event.event_id,
                action = ?event.action,
                "Skipping non-push action"
            );
            return;
        }

        let project_id = match event.project_id {
            Some(id) => id,
            None => {
                warn!(event_id = event.event_id, "Push event missing project_id");
                return;
            }
        };

        let gitlab_client = self.gitlab_client.clone();
        let data_root = self.data_root.clone();
        let commit_sha = event.commit_to.clone();
        let branch_name = event.ref_name.clone();

        tokio::spawn(async move {
            info!(
                project_id = project_id,
                branch = ?branch_name,
                "Fetching Gitaly connection info from GitLab"
            );

            let gitaly_info = match gitlab_client.get_gitaly_connection_info(project_id).await {
                Ok(info) => info,
                Err(e) => {
                    error!(
                        ?e,
                        project_id = project_id,
                        "Failed to fetch Gitaly connection info from GitLab"
                    );
                    return;
                }
            };

            info!(
                project_id = project_id,
                branch = ?branch_name,
                commit_to = ?commit_sha,
                gitaly_address = %gitaly_info.address,
                gitaly_storage = %gitaly_info.storage,
                gitaly_path = %gitaly_info.path,
                "Triggering knowledge graph re-index for branch push"
            );

            let gitaly_config = gitaly::GitalyConfig {
                address: gitaly_info.address,
                storage_name: gitaly_info.storage,
                relative_path: gitaly_info.path,
                token: gitaly_info.token,
            };

            match crate::index::fetch_and_index_full(
                &gitaly_config,
                project_id as u64,
                commit_sha.as_deref(),
                &data_root,
            )
            .await
            {
                Ok(_) => info!(
                    project_id = project_id,
                    "Successfully completed knowledge graph re-index"
                ),
                Err(e) => error!(?e, project_id = project_id, "Failed to re-index project"),
            }
        });
    }
}

fn collect_fields(event: &ReplicationEvent, column_names: &[String]) -> HashMap<String, String> {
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
        Some(value::Value::Int64ArrayValue(arr)) => format!("{:?}", arr.values),
        Some(value::Value::Int16ArrayValue(arr)) => format!("{:?}", arr.values),
        Some(value::Value::TextArrayValue(arr)) => format!("{:?}", arr.values),
        Some(value::Value::ToastMarker(_)) => "TOASTED".to_string(),
        None => "NULL".to_string(),
    }
}
