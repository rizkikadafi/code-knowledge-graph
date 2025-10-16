use axum::{extract::Request, middleware::Next, response::Response};
use monitoring::metrics::{HTTP_REQUEST_DURATION_SECONDS, HTTP_RESPONSES_TOTAL};
use once_cell::sync::Lazy;
use opentelemetry::{global, KeyValue};
use opentelemetry::metrics::{Counter, Histogram, Meter};
use std::time::Instant;

static OTEL_METER: Lazy<Meter> = Lazy::new(|| global::meter("http-server-deployed"));
static OTEL_HTTP_REQUEST_DURATION: Lazy<Histogram<f64>> = Lazy::new(|| {
    OTEL_METER
        .f64_histogram("http.server.request.duration")
        .with_description("HTTP server request duration in seconds")
        .with_unit("s")
        .build()
});
static OTEL_HTTP_RESPONSES_TOTAL: Lazy<Counter<u64>> = Lazy::new(|| {
    OTEL_METER
        .u64_counter("http.server.response.count")
        .with_description("HTTP server response count")
        .build()
});

pub async fn request_metrics_middleware(req: Request, next: Next) -> Response {
    let method = req.method().to_string();
    let path = req.uri().path().to_string();

    let start = Instant::now();

    let response = next.run(req).await;

    let duration = start.elapsed().as_secs_f64();
    let status_u16 = response.status().as_u16();
    let status = status_u16.to_string();

    HTTP_REQUEST_DURATION_SECONDS
        .with_label_values(&[&method, &path])
        .observe(duration);

    HTTP_RESPONSES_TOTAL
        .with_label_values(&[&method, &path, &status])
        .inc();

    // OpenTelemetry metrics
    let attrs = [
        KeyValue::new("http.method", method),
        KeyValue::new("http.route", path),
        KeyValue::new("http.status_code", i64::from(status_u16)),
    ];
    OTEL_HTTP_REQUEST_DURATION.record(duration, &attrs);
    OTEL_HTTP_RESPONSES_TOTAL.add(1, &attrs);

    response
}
