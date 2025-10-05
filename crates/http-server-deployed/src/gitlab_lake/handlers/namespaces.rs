use anyhow::Result;
use tracing::{debug, info};

use crate::gitlab_lake::{
    EventHandler,
    events::{collect_fields, parse_int64_array, NamespaceEvent},
    delta_writer::DeltaLakeWriter,
};
use crate::siphon_proto::siphon::v1::LogicalReplicationEvents;

pub struct NamespacesHandler;

impl NamespacesHandler {
    pub fn new() -> Self {
        Self
    }
    
    fn parse_namespace_event(&self, fields: &std::collections::HashMap<String, String>) -> Option<NamespaceEvent> {
        let id = fields.get("id")?.parse::<i64>().ok()?;
        let name = fields.get("name")?.clone();
        let path = fields.get("path")?.clone();
        
        let traversal_ids = fields.get("traversal_ids")
            .map(|s| parse_int64_array(s))
            .unwrap_or_default();
        
        Some(NamespaceEvent {
            id,
            name,
            path,
            namespace_type: fields.get("type").cloned(),
            parent_id: fields.get("parent_id").and_then(|v| v.parse().ok()),
            organization_id: fields.get("organization_id").and_then(|v| v.parse().ok()),
            traversal_ids,
            created_at: fields.get("created_at").cloned(),
            updated_at: fields.get("updated_at").cloned(),
        })
    }
}

impl EventHandler for NamespacesHandler {
    fn table_name(&self) -> &'static str {
        "namespaces"
    }
    
    fn handle_events<'a>(&'a mut self, events: &'a LogicalReplicationEvents, writer: &'a DeltaLakeWriter) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut namespaces = Vec::new();
            
            for event in &events.events {
                let fields = collect_fields(event, &events.columns);
                
                if let Some(ns) = self.parse_namespace_event(&fields) {
                    debug!(
                        namespace_id = ns.id,
                        name = ?ns.name,
                        traversal_ids = ?ns.traversal_ids,
                        "Parsed namespace event"
                    );
                    namespaces.push(ns);
                }
            }
            
            writer.write_namespaces(namespaces).await?;
            
            info!(
                table = "namespaces",
                event_count = events.events.len(),
                "Processed namespace events"
            );
            
            Ok(())
        })
    }
}

impl Default for NamespacesHandler {
    fn default() -> Self {
        Self::new()
    }
}
