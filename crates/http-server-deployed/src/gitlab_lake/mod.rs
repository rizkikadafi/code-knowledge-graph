pub mod delta_writer;
pub mod event_handler;
pub mod events;
pub mod tables;

use crate::siphon_proto::siphon::v1::LogicalReplicationEvents;
use anyhow::Result;
use delta_writer::DeltaLakeWriter;
use event_handler::EventHandler;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub struct GitLabLakeProcessor {
    handlers: HashMap<&'static str, Box<dyn EventHandler>>,
    delta_writer: Arc<DeltaLakeWriter>,
}

impl GitLabLakeProcessor {
    pub fn new(delta_root: PathBuf) -> Self {
        let delta_writer = Arc::new(DeltaLakeWriter::new(delta_root));
        let handlers = event_handler::default_handlers();

        Self {
            handlers,
            delta_writer,
        }
    }

    pub async fn process_events(&self, events: &LogicalReplicationEvents) -> Result<()> {
        if let Some(handler) = self.handlers.get(events.table.as_str()) {
            handler.handle_events(events, &self.delta_writer).await?;
        }
        Ok(())
    }
}

// Integration tests are covered by delta_writer tests.
