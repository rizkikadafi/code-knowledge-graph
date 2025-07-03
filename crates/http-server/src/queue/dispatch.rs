use anyhow::Result;
use chrono::Utc;
use dashmap::DashMap;
use event_bus::EventBus;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;
use workspace_manager::WorkspaceManager;

use crate::queue::{
    job::{Job, JobInfo, JobPriority, JobStatus},
    worker::WorkspaceWorker,
};

// TODO: Make this configurable or dynamic
const JOB_QUEUE_CAPACITY: usize = 1000;

pub struct JobDispatcher {
    workspace_queues: Arc<DashMap<String, mpsc::Sender<JobInfo>>>,
    workspace_manager: Arc<WorkspaceManager>,
    event_bus: Arc<EventBus>,
    worker_cancellation_tokens: Arc<DashMap<String, CancellationToken>>,
}

impl JobDispatcher {
    pub fn new(workspace_manager: Arc<WorkspaceManager>, event_bus: Arc<EventBus>) -> Self {
        Self {
            workspace_queues: Arc::new(DashMap::new()),
            workspace_manager,
            event_bus,
            worker_cancellation_tokens: Arc::new(DashMap::new()),
        }
    }

    pub async fn dispatch(&self, job: Job) -> Result<String> {
        let job_id = Uuid::new_v4().to_string();
        let workspace_path = job.workspace_path().to_string();

        info!(
            "Dispatching job {} ({}) for workspace {}",
            job_id,
            job.job_type(),
            workspace_path
        );

        let job_info = JobInfo {
            id: job_id.clone(),
            job: job.clone(),
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            status: JobStatus::Pending,
            error: None,
        };

        if job.priority() == JobPriority::High {
            self.cancel_existing_jobs_of_type(&workspace_path, job.job_type())
                .await?;
        }

        let sender = self.get_or_create_workspace_queue(&workspace_path).await?;

        sender
            .send(job_info)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to send job to workspace queue: {}", e))?;

        info!(
            "Successfully dispatched job {} for workspace {}",
            job_id, workspace_path
        );
        Ok(job_id)
    }

    async fn get_or_create_workspace_queue(
        &self,
        workspace_path: &str,
    ) -> Result<mpsc::Sender<JobInfo>> {
        if let Some(sender) = self.workspace_queues.get(workspace_path) {
            return Ok(sender.clone());
        }

        let (sender, receiver) = mpsc::channel::<JobInfo>(JOB_QUEUE_CAPACITY);
        let cancellation_token = CancellationToken::new();

        self.workspace_queues
            .insert(workspace_path.to_string(), sender.clone());
        self.worker_cancellation_tokens
            .insert(workspace_path.to_string(), cancellation_token.clone());

        let worker = WorkspaceWorker::new(
            workspace_path.to_string(),
            receiver,
            Arc::clone(&self.workspace_manager),
            Arc::clone(&self.event_bus),
            cancellation_token.clone(),
        );

        let workspace_path_for_cleanup = workspace_path.to_string();
        let queues_for_cleanup = Arc::clone(&self.workspace_queues);
        let tokens_for_cleanup = Arc::clone(&self.worker_cancellation_tokens);

        tokio::spawn(async move {
            worker.run().await;

            queues_for_cleanup.remove(&workspace_path_for_cleanup);
            tokens_for_cleanup.remove(&workspace_path_for_cleanup);
            info!(
                "Cleaned up worker resources for workspace {}",
                workspace_path_for_cleanup
            );
        });

        info!("Created new worker for workspace {}", workspace_path);
        Ok(sender)
    }

    async fn cancel_existing_jobs_of_type(
        &self,
        workspace_path: &str,
        job_type: &str,
    ) -> Result<()> {
        if let Some(token_entry) = self.worker_cancellation_tokens.get(workspace_path) {
            let token = token_entry.clone();
            token.cancel();
            warn!(
                "Cancelled existing {} jobs for workspace {}",
                job_type, workspace_path
            );
        }
        Ok(())
    }

    pub async fn shutdown(&self) {
        info!("Shutting down job dispatcher");

        for entry in self.worker_cancellation_tokens.iter() {
            entry.value().cancel();
        }

        self.workspace_queues.clear();
        self.worker_cancellation_tokens.clear();

        info!("Job dispatcher shutdown complete");
    }

    pub fn get_workspace_count(&self) -> usize {
        self.workspace_queues.len()
    }
}
