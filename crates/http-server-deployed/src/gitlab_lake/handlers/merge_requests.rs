use anyhow::Result;
use tracing::{debug, info};

use crate::gitlab_lake::{
    delta_writer::DeltaLakeWriter,
    events::{collect_fields, MergeRequestEvent},
    EventHandler,
};
use crate::siphon_proto::siphon::v1::LogicalReplicationEvents;

pub struct MergeRequestsHandler;

impl MergeRequestsHandler {
    pub fn new() -> Self {
        Self
    }

    fn parse_merge_request_event(
        &self,
        fields: &std::collections::HashMap<String, String>,
    ) -> Option<MergeRequestEvent> {
        let id = fields.get("id")?.parse::<i64>().ok()?;
        let title = fields.get("title")?.clone();
        let target_project_id = fields.get("target_project_id")?.parse::<i64>().ok()?;
        let source_branch = fields.get("source_branch")?.clone();
        let target_branch = fields.get("target_branch")?.clone();

        Some(MergeRequestEvent {
            id,
            title,
            description: fields.get("description").cloned(),
            target_project_id,
            source_project_id: fields.get("source_project_id").and_then(|v| v.parse().ok()),
            author_id: fields.get("author_id").and_then(|v| v.parse().ok()),
            state_id: fields
                .get("state_id")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1),
            iid: fields.get("iid").and_then(|v| v.parse().ok()),
            draft: fields
                .get("draft")
                .and_then(|v| v.parse::<bool>().ok())
                .unwrap_or(false),
            source_branch,
            target_branch,
            created_at: fields.get("created_at").cloned(),
            updated_at: fields.get("updated_at").cloned(),
            merged_at: fields.get("merged_at").cloned(),
        })
    }
}

impl EventHandler for MergeRequestsHandler {
    fn table_name(&self) -> &'static str {
        "merge_requests"
    }

    fn handle_events<'a>(
        &'a mut self,
        events: &'a LogicalReplicationEvents,
        writer: &'a DeltaLakeWriter,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut merge_requests = Vec::new();

            for event in &events.events {
                let fields = collect_fields(event, &events.columns);

                if let Some(mr) = self.parse_merge_request_event(&fields) {
                    debug!(
                        mr_id = mr.id,
                        title = ?mr.title,
                        target_project_id = mr.target_project_id,
                        state_id = mr.state_id,
                        "Parsed merge request event"
                    );
                    merge_requests.push(mr);
                }
            }

            writer.write_merge_requests(merge_requests).await?;

            info!(
                table = "merge_requests",
                event_count = events.events.len(),
                "Processed merge request events"
            );

            Ok(())
        })
    }
}

impl Default for MergeRequestsHandler {
    fn default() -> Self {
        Self::new()
    }
}
