use anyhow::Result;
use tracing::{debug, info};

use crate::gitlab_lake::{
    EventHandler,
    events::{collect_fields, MergeRequestClosesIssueEvent},
    delta_writer::DeltaLakeWriter,
};
use crate::siphon_proto::siphon::v1::LogicalReplicationEvents;

pub struct MergeRequestsClosingIssuesHandler;

impl MergeRequestsClosingIssuesHandler {
    pub fn new() -> Self {
        Self
    }
    
    fn parse_event(&self, fields: &std::collections::HashMap<String, String>) -> Option<MergeRequestClosesIssueEvent> {
        let id = fields.get("id")?.parse::<i64>().ok()?;
        let merge_request_id = fields.get("merge_request_id")?.parse::<i64>().ok()?;
        let issue_id = fields.get("issue_id")?.parse::<i64>().ok()?;
        let project_id = fields.get("project_id")?.parse::<i64>().ok()?;
        let created_at = fields.get("created_at")?.clone();
        
        Some(MergeRequestClosesIssueEvent {
            id,
            merge_request_id,
            issue_id,
            project_id,
            from_mr_description: fields.get("from_mr_description")
                .and_then(|v| v.parse::<bool>().ok())
                .unwrap_or(true),
            created_at,
        })
    }
}

impl EventHandler for MergeRequestsClosingIssuesHandler {
    fn table_name(&self) -> &'static str {
        "merge_requests_closing_issues"
    }
    
    fn handle_events<'a>(&'a mut self, events: &'a LogicalReplicationEvents, writer: &'a DeltaLakeWriter) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut links = Vec::new();
            
            for event in &events.events {
                let fields = collect_fields(event, &events.columns);
                
                if let Some(link) = self.parse_event(&fields) {
                    debug!(
                        merge_request_id = link.merge_request_id,
                        issue_id = link.issue_id,
                        project_id = link.project_id,
                        "Parsed MR closes issue relationship"
                    );
                    links.push(link);
                }
            }
            
            writer.write_mr_closes_issue(links).await?;
            
            info!(
                table = "merge_requests_closing_issues",
                event_count = events.events.len(),
                "Processed MR-closes-issue events"
            );
            
            Ok(())
        })
    }
}

impl Default for MergeRequestsClosingIssuesHandler {
    fn default() -> Self {
        Self::new()
    }
}
