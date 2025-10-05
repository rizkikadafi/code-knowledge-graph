use anyhow::Result;
use tracing::{debug, info};

use crate::gitlab_lake::{
    EventHandler,
    events::{collect_fields, IssueLinkEvent, IssueLinkType},
    delta_writer::DeltaLakeWriter,
};
use crate::siphon_proto::siphon::v1::LogicalReplicationEvents;

pub struct IssueLinksHandler;

impl IssueLinksHandler {
    pub fn new() -> Self {
        Self
    }
    
    fn parse_issue_link_event(&self, fields: &std::collections::HashMap<String, String>) -> Option<IssueLinkEvent> {
        let id = fields.get("id")?.parse::<i64>().ok()?;
        let source_id = fields.get("source_id")?.parse::<i64>().ok()?;
        let target_id = fields.get("target_id")?.parse::<i64>().ok()?;
        let namespace_id = fields.get("namespace_id")?.parse::<i64>().ok()?;
        
        let link_type_val = fields.get("link_type")
            .and_then(|v| v.parse::<i16>().ok())
            .unwrap_or(0);
        
        let link_type = match link_type_val {
            1 => IssueLinkType::Blocks,
            2 => IssueLinkType::IsBlockedBy,
            _ => IssueLinkType::RelatesTo,
        };
        
        Some(IssueLinkEvent {
            id,
            source_id,
            target_id,
            link_type,
            namespace_id,
            created_at: fields.get("created_at").cloned(),
        })
    }
}

impl EventHandler for IssueLinksHandler {
    fn table_name(&self) -> &'static str {
        "issue_links"
    }
    
    fn handle_events<'a>(&'a mut self, events: &'a LogicalReplicationEvents, writer: &'a DeltaLakeWriter) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut links = Vec::new();
            
            for event in &events.events {
                let fields = collect_fields(event, &events.columns);
                
                if let Some(link) = self.parse_issue_link_event(&fields) {
                    debug!(
                        source_id = link.source_id,
                        target_id = link.target_id,
                        link_type = ?link.link_type,
                        namespace_id = link.namespace_id,
                        "Parsed issue link event"
                    );
                    links.push(link);
                }
            }
            
            writer.write_issue_links(links).await?;
            
            info!(
                table = "issue_links",
                event_count = events.events.len(),
                "Processed issue link events"
            );
            
            Ok(())
        })
    }
}

impl Default for IssueLinksHandler {
    fn default() -> Self {
        Self::new()
    }
}
