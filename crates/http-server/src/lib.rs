use anyhow::Result;
use axum::{
    response::{
        sse::{Event, Sse},
        Json,
    },
    routing::{get, post},
    Router,
};
use futures_util::stream::Stream;
use http::HeaderValue;
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::net::{SocketAddr, TcpListener};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::StreamExt;
use tower_http::cors::CorsLayer;
use uuid::Uuid;

#[derive(Serialize)]
struct ServerInfo {
    port: u16,
}

#[derive(Deserialize)]
pub struct IndexRequest {
    project: String,
}

#[derive(Debug, Serialize, Clone)]
pub enum TaskStatus {
    Started,
    Running,
    Finished,
    Canceled,
    Failed,
}

#[derive(Debug, Serialize, Clone)]
pub struct TaskEvent {
    job_id: String,
    project_id: String,
    status: TaskStatus,
    progress: u8,
}

async fn root_handler(port: u16) -> Json<ServerInfo> {
    Json(ServerInfo { port })
}

async fn index_handler(
    Json(payload): Json<IndexRequest>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let job_id = Uuid::new_v4().to_string();
    let (tx, rx) = mpsc::channel(10);

    tokio::spawn(async move {
        let mut progress = 0;
        let _ = tx
            .send(TaskEvent {
                job_id: job_id.clone(),
                project_id: payload.project.clone(),
                status: TaskStatus::Started,
                progress,
            })
            .await;

        while progress < 100 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            progress += 10;
            let _ = tx
                .send(TaskEvent {
                    job_id: job_id.clone(),
                    project_id: payload.project.clone(),
                    status: TaskStatus::Running,
                    progress,
                })
                .await;
        }

        tokio::time::sleep(Duration::from_millis(500)).await;
        let _ = tx
            .send(TaskEvent {
                job_id: job_id.clone(),
                project_id: payload.project.clone(),
                status: TaskStatus::Finished,
                progress: 100,
            })
            .await;
    });

    let stream = ReceiverStream::new(rx).map(|task_event| {
        Ok(Event::default().json_data(task_event).unwrap())
    });

    Sse::new(stream)
}

pub async fn run(port: u16) -> Result<()> {
    let cors_layer = CorsLayer::new().allow_origin(tower_http::cors::AllowOrigin::predicate(
        |origin: &HeaderValue, _| {
            if let Ok(origin_str) = origin.to_str() {
                if let Ok(uri) = origin_str.parse::<http::Uri>() {
                    return uri.host() == Some("localhost");
                }
            }
            false
        },
    ));

    let app = Router::new()
        .route(
            "/",
            get({
                let shared_port = port;
                move || root_handler(shared_port)
            }),
        )
        .route("/index", post(index_handler))
        .layer(cors_layer);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    tracing::info!("HTTP server listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

pub fn find_unused_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    Ok(port)
}
