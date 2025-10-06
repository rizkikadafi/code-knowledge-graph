use std::collections::HashMap;

use anyhow::Result;

use crate::gitlab_lake::delta_writer::{RowOp, TableKind};
use crate::gitlab_lake::events::{collect_fields, parse_change};
use crate::gitlab_lake::DeltaLakeWriter;
use crate::siphon_proto::siphon::v1::{replication_event, LogicalReplicationEvents};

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
                writer.apply_changes(self.table, changes).await?;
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
