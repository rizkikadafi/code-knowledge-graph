use std::collections::BTreeMap;
use std::convert::TryFrom;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use async_nats::jetstream::{
    self,
    consumer::{self, pull::Config as PullConfig, AckPolicy, DeliverPolicy, ReplayPolicy},
};
use futures::StreamExt;
use prost::Message;
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio::time::sleep;
use tracing::{info, warn};

use crate::gitlab_lake::GitLabLakeProcessor;
use crate::nats_kv::CodeIndexKv;
use crate::siphon_proto::siphon::v1::replication_event::Operation;
use crate::siphon_proto::siphon::v1::{value, LogicalReplicationEvents, ReplicationEvent, Value};

use crate::gitlab_siphon::handlers::branch_push_handler::BranchPushProcessor;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct SiphonListenerConfig {
    pub nats_url: String,
    pub stream_name: String,
    pub ci_stream_name: String,
    pub subjects: Vec<String>,
    pub reconnect_delay: Duration,
    pub delta_lake_root: PathBuf,
    pub verbose_logging: bool,
}

impl Default for SiphonListenerConfig {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
        let delta_root = home.join(".gkg").join("delta");

        // Check environment variable for verbose logging
        let verbose_logging = std::env::var("SIPHON_VERBOSE_LOGGING")
            .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
            .unwrap_or(false);

        Self {
            nats_url: "nats://127.0.0.1:4222".to_string(),
            stream_name: "gkg_siphon_stream".to_string(),
            ci_stream_name: "gkg_siphon_stream_ci".to_string(),
            subjects: vec![
                "projects".to_string(),
                "namespaces".to_string(),
                "project_repositories".to_string(),
                "routes".to_string(),
                "shards".to_string(),
            ],
            reconnect_delay: Duration::from_secs(5),
            delta_lake_root: delta_root,
            verbose_logging,
        }
    }
}

pub fn spawn(config: SiphonListenerConfig) {
    let cfg = Arc::new(config);
    tokio::spawn(async move {
        loop {
            match run_once(cfg.clone()).await {
                Ok(()) => {
                    info!("Siphon listener exited cleanly");
                    break;
                }
                Err(err) => {
                    warn!(?err, "Siphon listener error, retrying");
                    sleep(cfg.reconnect_delay).await;
                }
            }
        }
    });
}

async fn run_once(config: Arc<SiphonListenerConfig>) -> Result<()> {
    if config.subjects.is_empty() {
        return Err(anyhow!("no Siphon subjects configured"));
    }

    tokio::fs::create_dir_all(&config.delta_lake_root).await?;
    info!(path = %config.delta_lake_root.display(), "Delta Lake root directory");

    let namespace_processor = Arc::new(Mutex::new(GitLabLakeProcessor::new(
        config.delta_lake_root.clone(),
    )));

    let client = async_nats::connect(&config.nats_url)
        .await
        .with_context(|| format!("connecting to NATS at {}", config.nats_url))?;

    let js = jetstream::new(client.clone());
    let kv = Arc::new(CodeIndexKv::new(js.clone()).await?);
    let worker_id = format!("http-branch-worker-{}", Uuid::new_v4());

    let branch_processor = Arc::new(Mutex::new(BranchPushProcessor::new(
        Arc::clone(&kv),
        worker_id,
    )));

    let mut join_set = JoinSet::new();
    for subject in &config.subjects {
        let js_clone = js.clone();
        let subject_clone = subject.clone();
        // Determine which stream this subject belongs to
        let stream_name = if is_ci_table(&subject) {
            config.ci_stream_name.clone()
        } else {
            config.stream_name.clone()
        };
        let branch_processor_clone = Arc::clone(&branch_processor);
        let namespace_processor_clone = Arc::clone(&namespace_processor);
        let verbose_logging = config.verbose_logging;
        join_set.spawn(async move {
            run_subject(
                js_clone,
                stream_name,
                subject_clone,
                branch_processor_clone,
                namespace_processor_clone,
                verbose_logging,
            )
            .await
        });
    }

    while let Some(result) = join_set.join_next().await {
        result??;
    }

    Ok(())
}

async fn run_subject(
    js: jetstream::Context,
    stream_name: String,
    subject: String,
    branch_processor: Arc<Mutex<BranchPushProcessor>>,
    namespace_processor: Arc<Mutex<GitLabLakeProcessor>>,
    verbose_logging: bool,
) -> Result<()> {
    let full_subject = format!("{}.{}", stream_name, subject);
    let durable = format!("kg-{}", subject.replace('.', "_"));

    let stream = js
        .get_stream(&stream_name)
        .await
        .with_context(|| format!("fetching JetStream stream {stream_name}"))?;

    let consumer: consumer::PullConsumer = stream
        .get_or_create_consumer(
            &durable,
            PullConfig {
                durable_name: Some(durable.clone()),
                deliver_policy: DeliverPolicy::All,
                ack_policy: AckPolicy::Explicit,
                ack_wait: Duration::from_secs(60),
                filter_subject: full_subject.clone(),
                max_ack_pending: 512,
                max_waiting: 512,
                replay_policy: ReplayPolicy::Instant,
                ..Default::default()
            },
        )
        .await
        .with_context(|| format!("creating JetStream consumer for {full_subject}"))?;

    let mut messages = consumer
        .messages()
        .await
        .with_context(|| format!("consuming JetStream messages for {full_subject}"))?;

    info!(subject = %full_subject, durable = %durable, "listening for Siphon events via JetStream");

    while let Some(message) = messages.next().await {
        match message {
            Ok(message) => {
                let payload = message.payload.clone();
                let result = handle_message(
                    &full_subject,
                    payload.as_ref(),
                    Arc::clone(&branch_processor),
                    Arc::clone(&namespace_processor),
                    verbose_logging,
                )
                .await;

                if let Err(err) = result {
                    warn!(?err, subject = %full_subject, "failed to handle Siphon message");
                }

                if let Err(err) = message.ack().await {
                    warn!(?err, subject = %full_subject, "failed to acknowledge JetStream message");
                }
            }
            Err(err) => {
                warn!(?err, subject = %full_subject, "JetStream message error");
            }
        }
    }

    Err(anyhow!("JetStream consumer for {full_subject} closed"))
}

async fn handle_message(
    subject: &str,
    payload: &[u8],
    branch_processor: Arc<Mutex<BranchPushProcessor>>,
    namespace_processor: Arc<Mutex<GitLabLakeProcessor>>,
    verbose_logging: bool,
) -> Result<()> {
    let decompressed = zstd::decode_all(Cursor::new(payload))
        .with_context(|| format!("decompressing payload from subject {subject}"))?;

    let events = LogicalReplicationEvents::decode(&decompressed[..])
        .with_context(|| format!("decoding LogicalReplicationEvents for subject {subject}"))?;

    log_event(subject, &events, verbose_logging);

    // Process events through Delta Lake processor
    // events and push_event_payloads are now ingested to support branch relationships
    if !events.table.is_empty() {
        let proc = namespace_processor.lock().await;
        if let Err(e) = proc.process_events(&events).await {
            warn!(
                ?e,
                table = %events.table,
                "Failed to process events to Delta Lake"
            );
        }
    }

    {
        let mut proc = branch_processor.lock().await;
        if let Err(e) = proc.process_events(&events).await {
            warn!(
                ?e,
                table = %events.table,
                "Failed to process branch push events"
            );
        }
    }

    Ok(())
}

fn log_event(subject: &str, events: &LogicalReplicationEvents, verbose: bool) {
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for event in &events.events {
        let op = Operation::try_from(event.operation).unwrap_or(Operation::Unspecified);
        let label = match op {
            Operation::Insert => "INSERT",
            Operation::Update => "UPDATE",
            Operation::Delete => "DELETE",
            Operation::InitialSnapshot => "INITIAL_SNAPSHOT",
            Operation::Unspecified => "UNSPECIFIED",
        };
        *counts.entry(label).or_default() += 1;
    }

    let operations = format_operations(&counts);

    if verbose {
        // Verbose mode: log all event details including all columns
        let details: Vec<String> = events
            .events
            .iter()
            .map(|event| format_event(&events.table, event, &events.columns))
            .collect();
        info!(
            subject,
            application = %events.application_identifier,
            schema = %events.schema,
            table = %events.table,
            event_count = events.events.len(),
            %operations,
            events = %details.join(" | "),
            "received Siphon event package"
        );
    } else {
        // Concise mode: log only summary with key fields
        let sample_keys = if !events.events.is_empty() {
            let first_event = &events.events[0];
            let fields = collect_fields(first_event, &events.columns);
            let keys = focus_fields(&events.table, &fields);
            if !keys.is_empty() {
                format!(" sample_keys=[{}]", keys.join(", "))
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        info!(
            subject,
            table = %events.table,
            event_count = events.events.len(),
            %operations,
            "received Siphon batch{}", sample_keys
        );
    }
}

fn format_operations(counts: &BTreeMap<&'static str, usize>) -> String {
    if counts.is_empty() {
        return "operations:none".to_string();
    }
    let parts: Vec<String> = counts
        .iter()
        .map(|(op, count)| format!("{}={}", op, count))
        .collect();
    format!("operations:{}", parts.join(","))
}

fn format_event(table: &str, event: &ReplicationEvent, column_names: &[String]) -> String {
    let op = Operation::try_from(event.operation).unwrap_or(Operation::Unspecified);
    let fields = collect_fields(event, column_names);
    let focus = focus_fields(table, &fields);
    let focus_part = if focus.is_empty() {
        String::new()
    } else {
        format!(" key[{}]", focus.join(", "))
    };
    let cols_part = if fields.is_empty() {
        String::new()
    } else {
        let cols: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!(" cols[{}]", cols.join(", "))
    };
    format!("op={op:?}{focus_part}{cols_part}")
}

fn collect_fields(event: &ReplicationEvent, column_names: &[String]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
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

fn focus_fields(table: &str, fields: &BTreeMap<String, String>) -> Vec<String> {
    let keys: &[&str] = match table {
        "projects" => &["id", "name", "namespace_id"],
        "namespaces" => &["id", "name", "path"],
        "project_repositories" => &["project_id", "disk_path"],
        "routes" => &["source_id", "path"],
        "shards" => &["id", "name"],
        "users" => &["id", "username", "email"],
        "issues" => &["id", "iid", "title", "project_id"],
        "merge_requests" => &["id", "iid", "title", "target_project_id"],
        "issue_links" => &["id", "source_id", "target_id", "link_type"],
        "merge_requests_closing_issues" => &["id", "merge_request_id", "issue_id"],
        "notes" => &["id", "noteable_type", "noteable_id"],
        "members" => &["id", "user_id", "source_id", "source_type"],
        "issue_assignees" => &["issue_id", "user_id"],
        "merge_request_assignees" => &["merge_request_id", "user_id"],
        "merge_request_reviewers" => &["merge_request_id", "user_id"],
        _ => &[],
    };

    keys.iter()
        .filter_map(|key| fields.get(*key).map(|value| format!("{key}={value}")))
        .collect()
}

fn render_value(proto_value: &Value) -> String {
    match proto_value.value.as_ref() {
        Some(value::Value::StringValue(v)) => format!("\"{v}\""),
        Some(value::Value::Int64Value(v)) => v.to_string(),
        Some(value::Value::Int16Value(v)) => v.to_string(),
        Some(value::Value::DoubleValue(v)) => v.to_string(),
        Some(value::Value::TimestampValue(ts)) => format!("timestamp({},{})", ts.seconds, ts.nanos),
        Some(value::Value::BooleanValue(v)) => v.to_string(),
        Some(value::Value::Int64ArrayValue(arr)) => format!("{:?}", arr.values),
        Some(value::Value::Int16ArrayValue(arr)) => format!("{:?}", arr.values),
        Some(value::Value::TextArrayValue(arr)) => format!("{:?}", arr.values),
        Some(value::Value::ToastMarker(_)) => "TOASTED".to_string(),
        None => "NULL".to_string(),
    }
}

/// Determines if a subject (table name) belongs to the CI database
fn is_ci_table(subject: &str) -> bool {
    matches!(
        subject,
        "p_ci_pipelines"
            | "p_ci_stages"
            | "p_ci_builds"
            | "p_ci_runner_machine_builds"
            | "p_ci_pipeline_variables"
            | "ci_runners"
            | "ci_runner_machines"
            | "ci_runner_projects"
            | "ci_runner_namespaces"
            | "ci_pipeline_metadata"
            | "ci_running_builds"
    )
}
