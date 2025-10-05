use anyhow::Result;
use tracing::{debug, info};

use crate::gitlab_lake::{
    EventHandler,
    events::{collect_fields, ProjectEvent},
    delta_writer::DeltaLakeWriter,
};
use crate::siphon_proto::siphon::v1::LogicalReplicationEvents;

pub struct ProjectsHandler;

impl ProjectsHandler {
    pub fn new() -> Self {
        Self
    }
    
    fn parse_project_event(&self, fields: &std::collections::HashMap<String, String>) -> Option<ProjectEvent> {
        let id = fields.get("id")?.parse::<i64>().ok()?;
        let name = fields.get("name")?.clone();
        let namespace_id = fields.get("namespace_id")?.parse::<i64>().ok()?;
        
        Some(ProjectEvent {
            id,
            name,
            path: fields.get("path").cloned(),
            namespace_id,
            visibility_level: fields.get("visibility_level").and_then(|v| v.parse().ok()),
            description: fields.get("description").cloned(),
            created_at: fields.get("created_at").cloned(),
            updated_at: fields.get("updated_at").cloned(),
        })
    }
}

impl EventHandler for ProjectsHandler {
    fn table_name(&self) -> &'static str {
        "projects"
    }
    
    fn handle_events<'a>(&'a mut self, events: &'a LogicalReplicationEvents, writer: &'a DeltaLakeWriter) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut projects = Vec::new();
            
            for event in &events.events {
                let fields = collect_fields(event, &events.columns);
                
                if let Some(project) = self.parse_project_event(&fields) {
                    debug!(
                        project_id = project.id,
                        name = ?project.name,
                        namespace_id = project.namespace_id,
                        "Parsed project event"
                    );
                    projects.push(project);
                }
            }
            
            writer.write_projects(projects).await?;
            
            info!(
                table = "projects",
                event_count = events.events.len(),
                "Processed project events"
            );
            
            Ok(())
        })
    }
}

impl Default for ProjectsHandler {
    fn default() -> Self {
        Self::new()
    }
}
