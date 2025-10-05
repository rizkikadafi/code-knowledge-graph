use anyhow::Result;
use tracing::{debug, info};

use crate::gitlab_lake::{
    delta_writer::DeltaLakeWriter,
    events::{collect_fields, NoteEvent},
    EventHandler,
};
use crate::siphon_proto::siphon::v1::{replication_event::Operation, LogicalReplicationEvents};

pub struct NotesHandler;

impl NotesHandler {
    pub fn new() -> Self {
        Self
    }

    fn parse_note_event(
        &self,
        fields: &std::collections::HashMap<String, String>,
    ) -> Option<NoteEvent> {
        let id = fields.get("id")?.parse::<i64>().ok()?;

        Some(NoteEvent {
            id,
            note: fields.get("note").cloned(),
            noteable_type: fields.get("noteable_type").cloned(),
            noteable_id: fields.get("noteable_id").and_then(|v| v.parse().ok()),
            author_id: fields.get("author_id").and_then(|v| v.parse().ok()),
            project_id: fields.get("project_id").and_then(|v| v.parse().ok()),
            namespace_id: fields.get("namespace_id").and_then(|v| v.parse().ok()),
            system: fields
                .get("system")
                .and_then(|v| v.parse::<bool>().ok())
                .unwrap_or(false),
            confidential: fields
                .get("confidential")
                .and_then(|v| v.parse::<bool>().ok())
                .unwrap_or(false),
            internal: fields
                .get("internal")
                .and_then(|v| v.parse::<bool>().ok())
                .unwrap_or(false),
            created_at: fields.get("created_at").cloned(),
            updated_at: fields.get("updated_at").cloned(),
        })
    }

    fn is_relevant_noteable_type(noteable_type: &str) -> bool {
        matches!(noteable_type, "Issue" | "MergeRequest")
    }
}

impl EventHandler for NotesHandler {
    fn table_name(&self) -> &'static str {
        "notes"
    }

    fn handle_events<'a>(
        &'a mut self,
        events: &'a LogicalReplicationEvents,
        writer: &'a DeltaLakeWriter,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut upsert_notes = Vec::new();
            let mut delete_ids = Vec::new();

            for event in &events.events {
                let operation = Operation::try_from(event.operation).ok();
                let fields = collect_fields(event, &events.columns);

                match operation {
                    Some(Operation::Delete) => {
                        if let Some(id) = fields.get("id").and_then(|v| v.parse::<i64>().ok()) {
                            debug!(note_id = id, "Marking note for deletion");
                            delete_ids.push(id);
                        }
                    }
                    _ => {
                        if let Some(note) = self.parse_note_event(&fields) {
                            if let Some(ref noteable_type) = note.noteable_type {
                                if Self::is_relevant_noteable_type(noteable_type) {
                                    debug!(
                                        note_id = note.id,
                                        noteable_type = ?note.noteable_type,
                                        noteable_id = ?note.noteable_id,
                                        author_id = ?note.author_id,
                                        system = note.system,
                                        operation = ?operation,
                                        "Parsed note event"
                                    );
                                    upsert_notes.push(note);
                                }
                            }
                        }
                    }
                }
            }

            if !upsert_notes.is_empty() {
                writer.write_notes(upsert_notes).await?;
            }

            if !delete_ids.is_empty() {
                writer.delete_notes(delete_ids).await?;
            }

            info!(
                table = "notes",
                event_count = events.events.len(),
                "Processed note events"
            );

            Ok(())
        })
    }
}

impl Default for NotesHandler {
    fn default() -> Self {
        Self::new()
    }
}
