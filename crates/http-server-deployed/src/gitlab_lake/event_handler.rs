use std::collections::HashMap;

use anyhow::Result;
use tracing::debug;

use crate::gitlab_lake::delta_writer::{RawChange, RowOp, TableKind};
use crate::gitlab_lake::events::{collect_fields, parse_change};
use crate::gitlab_lake::DeltaLakeWriter;
use crate::siphon_proto::siphon::v1::{replication_event, LogicalReplicationEvents};

/// Deduplicate changes within a batch, merging all updates for the same primary key.
/// This is important because Siphon may send multiple events for the same entity in a single batch,
/// each updating different columns. We need to merge all column updates together into a single change.
///
/// For example:
/// - Event 1: ID 86, updates `title`
/// - Event 2: ID 86, updates `description`
/// - Event 3: ID 86, updates `state_id`
///
/// Result: Single change for ID 86 with all three column updates merged.
fn deduplicate_changes(changes: Vec<RawChange>) -> Vec<RawChange> {
    use std::collections::HashMap;

    // Build a unique key from the primary key(s)
    fn build_key(change: &RawChange) -> String {
        if change.composite_key.is_empty() {
            // Single primary key
            change.key.to_string()
        } else {
            // Composite key - sort keys for consistency
            let mut keys: Vec<_> = change.composite_key.iter().collect();
            keys.sort_by_key(|(k, _)| *k);
            keys.iter()
                .map(|(k, v)| format!("{}={}", k, v))
                .collect::<Vec<_>>()
                .join("|")
        }
    }

    let mut map: HashMap<String, RawChange> = HashMap::new();
    let original_count = changes.len();

    for change in changes {
        let key = build_key(&change);

        if let Some(existing) = map.get_mut(&key) {
            // Merge this change into the existing one
            // If the new change is a DELETE, it takes precedence
            if matches!(change.op, RowOp::Delete) {
                *existing = change;
            } else if matches!(existing.op, RowOp::Delete) {
                // Existing is DELETE, keep it (DELETE wins)
                continue;
            } else {
                // Both are upserts - merge the column updates
                // Later updates override earlier ones for the same column
                merge_updates(existing, change);
            }
        } else {
            map.insert(key, change);
        }
    }

    let deduped: Vec<RawChange> = map.into_values().collect();
    let deduped_count = deduped.len();

    if original_count != deduped_count {
        debug!(
            "Deduplicated batch: {} events -> {} unique primary keys ({} events merged)",
            original_count,
            deduped_count,
            original_count - deduped_count
        );
    }

    deduped
}

/// Merge column updates from `source` into `target`.
/// For columns that appear in both, the value from `source` takes precedence (later wins).
fn merge_updates(target: &mut RawChange, source: RawChange) {
    // Create a HashMap of existing columns for fast lookup
    let mut column_map: HashMap<&'static str, usize> = target
        .updates
        .iter()
        .enumerate()
        .map(|(idx, u)| (u.name, idx))
        .collect();

    // Add all updates from source
    for update in source.updates {
        if let Some(&idx) = column_map.get(&update.name) {
            // Column already exists - replace it (later value wins)
            target.updates[idx] = update;
        } else {
            // New column - add it
            column_map.insert(update.name, target.updates.len());
            target.updates.push(update);
        }
    }
}

pub trait EventHandler: Send + Sync {
    fn table_name(&self) -> &'static str;

    fn handle_events<'a>(
        &'a self,
        events: &'a LogicalReplicationEvents,
        writer: &'a DeltaLakeWriter,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>>;
}

pub struct GenericTableHandler {
    table: TableKind,
}

impl GenericTableHandler {
    pub fn new(table: TableKind) -> Self {
        Self { table }
    }
}

impl EventHandler for GenericTableHandler {
    fn table_name(&self) -> &'static str {
        self.table.table_name()
    }

    fn handle_events<'a>(
        &'a self,
        events: &'a LogicalReplicationEvents,
        writer: &'a DeltaLakeWriter,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut changes = Vec::new();
            let spec = self.table.spec();

            for event in &events.events {
                let operation = match replication_event::Operation::try_from(event.operation).ok() {
                    Some(replication_event::Operation::Delete) => RowOp::Delete,
                    Some(replication_event::Operation::Insert)
                    | Some(replication_event::Operation::InitialSnapshot)
                    | Some(replication_event::Operation::Update) => RowOp::Upsert,
                    _ => continue,
                };

                let fields = collect_fields(event, &events.columns);
                if let Some(change) = parse_change(spec, &fields, operation)? {
                    changes.push(change);
                }
            }

            if !changes.is_empty() {
                // Deduplicate changes within the batch - keep only the last change for each primary key
                let deduped = deduplicate_changes(changes);
                writer.apply_changes(self.table, deduped).await?;
            }
            Ok(())
        })
    }
}

pub fn default_handlers() -> HashMap<&'static str, Box<dyn EventHandler>> {
    let mut handlers: HashMap<&'static str, Box<dyn EventHandler>> = HashMap::new();
    for table in TableKind::all() {
        let handler = GenericTableHandler::new(*table);
        handlers.insert(handler.table_name(), Box::new(handler));
    }
    handlers
}
