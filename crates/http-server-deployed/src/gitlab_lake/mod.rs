pub mod delta_writer;
pub mod events;
pub mod handlers;

use crate::siphon_proto::siphon::v1::LogicalReplicationEvents;
use anyhow::Result;
use delta_writer::DeltaLakeWriter;

pub trait EventHandler: Send + Sync {
    fn table_name(&self) -> &'static str;

    fn handle_events<'a>(
        &'a mut self,
        events: &'a LogicalReplicationEvents,
        writer: &'a DeltaLakeWriter,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>>;
}

pub struct GitLabLakeProcessor {
    handlers: Vec<Box<dyn EventHandler>>,
    delta_writer: DeltaLakeWriter,
}

impl GitLabLakeProcessor {
    pub fn new(delta_root: std::path::PathBuf) -> Self {
        let delta_writer = DeltaLakeWriter::new(delta_root);

        let handlers: Vec<Box<dyn EventHandler>> = vec![
            Box::new(handlers::UsersHandler::new()),
            Box::new(handlers::NamespacesHandler::new()),
            Box::new(handlers::ProjectsHandler::new()),
            Box::new(handlers::IssuesHandler::new()),
            Box::new(handlers::MergeRequestsHandler::new()),
            Box::new(handlers::MergeRequestsClosingIssuesHandler::new()),
            Box::new(handlers::IssueLinksHandler::new()),
            Box::new(handlers::NotesHandler::new()),
        ];

        Self {
            handlers,
            delta_writer,
        }
    }

    pub async fn process_events(&mut self, events: &LogicalReplicationEvents) -> Result<()> {
        for handler in &mut self.handlers {
            if handler.table_name() == events.table {
                return handler.handle_events(events, &self.delta_writer).await;
            }
        }
        Ok(())
    }
}
