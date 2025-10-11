use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Utc;
use tracing::{debug, info, warn};

use crate::nats_kv::CodeIndexKv;
use crate::nats_kv::PendingEntry;
use crate::siphon_proto::siphon::v1::{
    replication_event, value, LogicalReplicationEvents, ReplicationEvent, Value,
};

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
    inserted_at: Instant,
}

pub struct BranchPushProcessor {
    events_cache: HashMap<i64, EventInfo>,
    project_namespaces: HashMap<i64, i64>,
    namespace_roots: HashMap<i64, i64>,
    kv: Arc<CodeIndexKv>,
    worker_id: String,
}

const EVENTS_CACHE_RETENTION: Duration = Duration::from_secs(5 * 60);

impl BranchPushProcessor {
    pub fn new(kv: Arc<CodeIndexKv>, worker_id: String) -> Self {
        info!("Initialized BranchPushProcessor");
        Self {
            events_cache: HashMap::new(),
            project_namespaces: HashMap::new(),
            namespace_roots: HashMap::new(),
            kv,
            worker_id,
        }
    }

    pub async fn process_events(&mut self, events: &LogicalReplicationEvents) -> Result<()> {
        self.prune_event_cache();

        match events.table.as_str() {
            "events" => self.process_event_table(events),
            "push_event_payloads" => self.process_push_payloads(events).await?,
            "projects" => self.process_projects(events),
            "namespaces" => self.process_namespaces(events),
            _ => {}
        }
        Ok(())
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
                                inserted_at: Instant::now(),
                            },
                        );
                        debug!(event_id, "cached push event metadata");
                    }
                }
            }
        }
    }

    fn process_projects(&mut self, events: &LogicalReplicationEvents) {
        for event in &events.events {
            let op = replication_op(event.operation);
            let fields = collect_fields(event, &events.columns);
            let Some(project_id) = fields.get("id").and_then(|v| v.parse::<i64>().ok()) else {
                continue;
            };

            match op {
                ReplicationOp::Delete => {
                    self.project_namespaces.remove(&project_id);
                }
                ReplicationOp::Insert | ReplicationOp::Update | ReplicationOp::Snapshot => {
                    if let Some(namespace_id) = fields
                        .get("namespace_id")
                        .and_then(|v| v.parse::<i64>().ok())
                    {
                        self.project_namespaces.insert(project_id, namespace_id);
                    }
                }
                ReplicationOp::Other => {}
            }
        }
    }

    fn process_namespaces(&mut self, events: &LogicalReplicationEvents) {
        for event in &events.events {
            let op = replication_op(event.operation);
            let fields = collect_fields(event, &events.columns);
            let Some(namespace_id) = fields.get("id").and_then(|v| v.parse::<i64>().ok()) else {
                continue;
            };

            match op {
                ReplicationOp::Delete => {
                    self.namespace_roots.remove(&namespace_id);
                }
                ReplicationOp::Insert | ReplicationOp::Update | ReplicationOp::Snapshot => {
                    if let Some(raw) = fields.get("traversal_ids") {
                        if let Some(ids) = parse_traversal_ids(raw) {
                            if let Some(root) = ids.first() {
                                self.namespace_roots.insert(namespace_id, *root);
                            }
                        }
                    }
                }
                ReplicationOp::Other => {}
            }
        }
    }

    async fn process_push_payloads(&mut self, events: &LogicalReplicationEvents) -> Result<()> {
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
                    let event_info = self.events_cache.get(&event_id).cloned();

                    let push_event = BranchPushEvent {
                        event_id,
                        project_id: event_info
                            .as_ref()
                            .and_then(|e| e.project_id)
                            .or_else(|| fields.get("project_id").and_then(|v| v.parse().ok())),
                        author_id: event_info.as_ref().map(|e| e.author_id).unwrap_or(0),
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

                    self.handle_branch_push(push_event).await?;
                } else {
                    self.forget_event(event_id);
                }
            }
        }
        Ok(())
    }

    async fn handle_branch_push(&mut self, event: BranchPushEvent) -> Result<()> {
        let event_id = event.event_id;

        if !matches!(event.action, PushAction::Pushed) {
            debug!(
                event_id = event.event_id,
                action = ?event.action,
                "Skipping non-push action"
            );
            self.forget_event(event_id);
            return Ok(());
        }

        let project_id = match event.project_id {
            Some(id) => id,
            None => {
                warn!(event_id = event.event_id, "Push event missing project_id");
                self.forget_event(event_id);
                return Ok(());
            }
        };

        let branch_name = match event.ref_name {
            Some(name) if !name.is_empty() => name,
            _ => {
                warn!(event_id = event.event_id, "Push event missing branch name");
                self.forget_event(event_id);
                return Ok(());
            }
        };

        let namespace_id = match self.project_namespaces.get(&project_id) {
            Some(id) => *id,
            None => {
                warn!(
                    project_id,
                    "push event received before project namespace was known"
                );
                self.forget_event(event_id);
                return Ok(());
            }
        };

        let root_namespace_id = *self
            .namespace_roots
            .get(&namespace_id)
            .unwrap_or(&namespace_id);

        if let Some(state) = self.kv.get_state(project_id, &branch_name).await? {
            if event.event_id <= state.last_event_id {
                debug!(
                    project_id,
                    branch = branch_name,
                    event_id = event.event_id,
                    last_event_id = state.last_event_id,
                    "Skipping push event older than recorded state"
                );
                self.forget_event(event_id);
                return Ok(());
            }
        }

        if self.kv.has_lock(project_id, &branch_name).await? {
            debug!(
                project_id,
                branch = branch_name,
                event_id = event.event_id,
                "Branch currently indexing; ignoring push event"
            );
            self.forget_event(event_id);
            return Ok(());
        }

        if let Some(existing) = self
            .kv
            .get_pending(root_namespace_id, project_id, &branch_name)
            .await?
        {
            if existing.event_id >= event.event_id {
                debug!(
                    project_id,
                    branch = branch_name,
                    event_id = event.event_id,
                    pending_event_id = existing.event_id,
                    "Existing pending entry is newer or equal; skipping"
                );
                self.forget_event(event_id);
                return Ok(());
            }
        }

        let entry = PendingEntry {
            namespace_id: root_namespace_id,
            project_id,
            branch: branch_name.clone(),
            event_id: event.event_id,
            commit_to: event.commit_to.clone(),
            enqueued_at: Utc::now(),
        };

        self.kv.upsert_pending(&entry).await?;
        self.forget_event(event_id);

        info!(
            project_id,
            branch = branch_name,
            event_id = event.event_id,
            worker_id = %self.worker_id,
            "Queued branch for code indexing"
        );

        Ok(())
    }

    fn forget_event(&mut self, event_id: i64) {
        self.events_cache.remove(&event_id);
    }

    fn prune_event_cache(&mut self) {
        if self.events_cache.is_empty() {
            return;
        }
        let cutoff = Instant::now()
            .checked_sub(EVENTS_CACHE_RETENTION)
            .unwrap_or_else(Instant::now);
        self.events_cache
            .retain(|_, info| info.inserted_at >= cutoff);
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
        Some(value::Value::StringValue(v)) => v
            .strip_prefix("\\x")
            .map(|stripped| stripped.to_string())
            .unwrap_or_else(|| v.clone()),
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

fn parse_traversal_ids(raw: &str) -> Option<Vec<i64>> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("NULL") {
        return None;
    }
    let trimmed = trimmed.trim_start_matches('[').trim_end_matches(']');
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let mut values = Vec::new();
    for part in trimmed.split(',') {
        match part.trim().parse::<i64>() {
            Ok(v) => values.push(v),
            Err(_) => return None,
        }
    }
    Some(values)
}

#[derive(Clone, Copy, Debug)]
enum ReplicationOp {
    Insert,
    Update,
    Delete,
    Snapshot,
    Other,
}

fn replication_op(raw: i32) -> ReplicationOp {
    match replication_event::Operation::try_from(raw)
        .unwrap_or(replication_event::Operation::Unspecified)
    {
        replication_event::Operation::Insert => ReplicationOp::Insert,
        replication_event::Operation::Update => ReplicationOp::Update,
        replication_event::Operation::Delete => ReplicationOp::Delete,
        replication_event::Operation::InitialSnapshot => ReplicationOp::Snapshot,
        replication_event::Operation::Unspecified => ReplicationOp::Other,
    }
}
