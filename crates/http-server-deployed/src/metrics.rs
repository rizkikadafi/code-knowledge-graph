use axum::{extract::Request, middleware::Next, response::Response};
use lazy_static::lazy_static;
use prometheus::{register_counter, register_histogram_vec, Counter, HistogramVec};
use std::borrow::Cow;
use std::time::Instant;

lazy_static! {
    pub static ref HTTP_REQUESTS_TOTAL: Counter =
        register_counter!("gkg_http_requests_total", "Total number of HTTP requests").unwrap();
    pub static ref HTTP_REQUEST_DURATION_SECONDS: HistogramVec = register_histogram_vec!(
        "gkg_http_request_duration_seconds",
        "HTTP request latencies in seconds",
        &["method", "path"],
        vec![0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0]
    )
    .unwrap();
}

pub async fn request_metrics_middleware(req: Request, next: Next) -> Response {
    HTTP_REQUESTS_TOTAL.inc();

    let method = req.method().as_str().to_owned();
    let path = normalize_path(req.uri().path()).into_owned();

    let start = Instant::now();

    let response = next.run(req).await;

    let duration = start.elapsed().as_secs_f64();
    HTTP_REQUEST_DURATION_SECONDS
        .with_label_values(&[method.as_str(), path.as_str()])
        .observe(duration);

    response
}

fn normalize_path(path: &str) -> Cow<'_, str> {
    let trimmed = if path.len() > 1 {
        path.trim_end_matches('/')
    } else {
        path
    };

    match trimmed {
        "/graph/initial" | "/graph/search" | "/graph/stats" | "/graph/neighbors" => {
            Cow::Borrowed(trimmed)
        }
        p if p.starts_with("/graph/initial/") => {
            Cow::Borrowed("/graph/initial/:workspace/:project")
        }
        p if p.starts_with("/graph/search/") => Cow::Borrowed("/graph/search/:workspace/:project"),
        p if p.starts_with("/graph/stats/") => Cow::Borrowed("/graph/stats/:workspace/:project"),
        p if p.starts_with("/graph/neighbors/") => {
            Cow::Borrowed("/graph/neighbors/:workspace/:project/:node_type/:node_id")
        }
        "" => Cow::Borrowed("/"),
        "/" => Cow::Borrowed("/"),
        _ => Cow::Borrowed(trimmed),
    }
}
