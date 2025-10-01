use axum::{http::header, routing::get, Router};
use lazy_static::lazy_static;
use prometheus::{
    register_counter, register_gauge, register_histogram_vec, Counter, Encoder, Gauge,
    HistogramVec, TextEncoder,
};

lazy_static! {
    // Total requests counter
    pub static ref HTTP_REQUESTS_TOTAL: Counter = register_counter!(
        "gkg_http_requests_total",
        "Total number of HTTP requests"
    )
    .unwrap();

    // HTTP request duration metric
    pub static ref HTTP_REQUEST_DURATION_SECONDS: HistogramVec = register_histogram_vec!(
        "gkg_http_request_duration_seconds",
        "HTTP request latencies in seconds",
        &["method", "path"],
        vec![0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0]
    )
    .unwrap();

    // Service health metric
    pub static ref SERVICE_UP: Gauge = register_gauge!(
        "gkg_service_up",
        "Whether the service is up (1) or down (0)"
    )
    .unwrap();
}

/// Initialize service health metric
pub fn init_metrics() {
    SERVICE_UP.set(1.0);
}

pub fn get_routes() -> Router {
    Router::new().route("/metrics", get(handle_metrics))
}

async fn handle_metrics() -> ([(header::HeaderName, &'static str); 1], String) {
    let encoder = TextEncoder::new();
    let metric_families = prometheus::gather();
    let mut buffer = vec![];
    encoder.encode(&metric_families, &mut buffer).unwrap();

    (
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4")],
        String::from_utf8(buffer).unwrap(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum_test::TestServer;

    #[tokio::test]
    async fn metrics_route_returns_prometheus_format() {
        // Initialize metrics
        init_metrics();

        let app = get_routes();
        let server = TestServer::new(app).unwrap();

        let response = server.get("/metrics").await;

        response.assert_status_ok();

        // Check content type is Prometheus format
        let content_type = response.headers().get("content-type").unwrap();
        assert_eq!(content_type, "text/plain; version=0.0.4");

        // Check body contains Prometheus metrics
        let body = response.text();
        assert!(body.contains("gkg_http_requests_total"));
        assert!(body.contains("gkg_http_request_duration_seconds"));
        assert!(body.contains("gkg_service_up"));
        assert!(body.contains("# HELP"));
        assert!(body.contains("# TYPE"));
    }
}
