use anyhow::Result;
use tracing::{debug, info};

use crate::gitlab_lake::{
    delta_writer::DeltaLakeWriter,
    events::{collect_fields, UserEvent},
    EventHandler,
};
use crate::siphon_proto::siphon::v1::LogicalReplicationEvents;

pub struct UsersHandler;

impl UsersHandler {
    pub fn new() -> Self {
        Self
    }

    fn parse_user_event(
        &self,
        fields: &std::collections::HashMap<String, String>,
    ) -> Option<UserEvent> {
        let id = fields.get("id")?.parse::<i64>().ok()?;

        Some(UserEvent {
            id,
            username: fields.get("username").cloned(),
            name: fields.get("name").cloned(),
            email: fields.get("email").cloned(),
            state: fields.get("state").cloned(),
            admin: fields
                .get("admin")
                .and_then(|v| v.parse::<bool>().ok())
                .unwrap_or(false),
            organization_id: fields.get("organization_id").and_then(|v| v.parse().ok()),
            created_at: fields.get("created_at").cloned(),
            updated_at: fields.get("updated_at").cloned(),
        })
    }
}

impl EventHandler for UsersHandler {
    fn table_name(&self) -> &'static str {
        "users"
    }

    fn handle_events<'a>(
        &'a mut self,
        events: &'a LogicalReplicationEvents,
        writer: &'a DeltaLakeWriter,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut users = Vec::new();

            for event in &events.events {
                let fields = collect_fields(event, &events.columns);

                if let Some(user) = self.parse_user_event(&fields) {
                    debug!(
                        user_id = user.id,
                        username = ?user.username,
                        "Parsed user event"
                    );
                    users.push(user);
                }
            }

            writer.write_users(users).await?;

            info!(
                table = "users",
                event_count = events.events.len(),
                "Processed user events"
            );

            Ok(())
        })
    }
}

impl Default for UsersHandler {
    fn default() -> Self {
        Self::new()
    }
}
