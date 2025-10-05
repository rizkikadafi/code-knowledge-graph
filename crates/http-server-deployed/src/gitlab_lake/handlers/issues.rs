use anyhow::Result;
use tracing::{debug, info};

use crate::gitlab_lake::{
    delta_writer::DeltaLakeWriter,
    events::{collect_fields, IssueEvent},
    EventHandler,
};
use crate::siphon_proto::siphon::v1::{replication_event::Operation, LogicalReplicationEvents};

pub struct IssuesHandler;

impl IssuesHandler {
    pub fn new() -> Self {
        Self
    }

    fn parse_issue_event(
        &self,
        fields: &std::collections::HashMap<String, String>,
    ) -> Option<IssueEvent> {
        let id = fields.get("id")?.parse::<i64>().ok()?;
        let title = fields.get("title")?.clone();
        let namespace_id = fields.get("namespace_id")?.parse::<i64>().ok()?;

        Some(IssueEvent {
            id,
            title,
            description: fields.get("description").cloned(),
            project_id: fields.get("project_id").and_then(|v| v.parse().ok()),
            namespace_id,
            author_id: fields.get("author_id").and_then(|v| v.parse().ok()),
            state_id: fields
                .get("state_id")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1),
            iid: fields.get("iid").and_then(|v| v.parse().ok()),
            confidential: fields
                .get("confidential")
                .and_then(|v| v.parse::<bool>().ok())
                .unwrap_or(false),
            created_at: fields.get("created_at").cloned(),
            updated_at: fields.get("updated_at").cloned(),
            closed_at: fields.get("closed_at").cloned(),
            closed_by_id: fields.get("closed_by_id").and_then(|v| v.parse().ok()),
        })
    }
}

impl EventHandler for IssuesHandler {
    fn table_name(&self) -> &'static str {
        "issues"
    }

    fn handle_events<'a>(
        &'a mut self,
        events: &'a LogicalReplicationEvents,
        writer: &'a DeltaLakeWriter,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut upsert_issues = Vec::new();
            let mut delete_ids = Vec::new();

            for event in &events.events {
                let operation = Operation::try_from(event.operation).ok();
                let fields = collect_fields(event, &events.columns);

                match operation {
                    Some(Operation::Delete) => {
                        if let Some(id) = fields.get("id").and_then(|v| v.parse::<i64>().ok()) {
                            debug!(issue_id = id, "Marking issue for deletion");
                            delete_ids.push(id);
                        }
                    }
                    _ => {
                        if let Some(issue) = self.parse_issue_event(&fields) {
                            debug!(
                                issue_id = issue.id,
                                title = ?issue.title,
                                namespace_id = issue.namespace_id,
                                project_id = ?issue.project_id,
                                state_id = issue.state_id,
                                operation = ?operation,
                                "Parsed issue event"
                            );
                            upsert_issues.push(issue);
                        }
                    }
                }
            }

            if !upsert_issues.is_empty() {
                writer.write_issues(upsert_issues).await?;
            }

            if !delete_ids.is_empty() {
                writer.delete_issues(delete_ids).await?;
            }

            info!(
                table = "issues",
                event_count = events.events.len(),
                "Processed issue events"
            );

            Ok(())
        })
    }
}

impl Default for IssuesHandler {
    fn default() -> Self {
        Self::new()
    }
}
