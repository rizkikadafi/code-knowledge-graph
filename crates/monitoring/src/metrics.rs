use lazy_static::lazy_static;
use prometheus::{CounterVec, HistogramVec, register_counter_vec, register_histogram_vec};

lazy_static! {
    pub static ref HTTP_REQUEST_DURATION_SECONDS: HistogramVec = register_histogram_vec!(
        "gkg_http_request_duration_seconds",
        "HTTP request latencies in seconds",
        &["method", "path"],
        vec![0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0]
    )
    .unwrap();
    pub static ref HTTP_RESPONSES_TOTAL: CounterVec = register_counter_vec!(
        "gkg_http_responses_total",
        "Total number of HTTP responses by status code",
        &["method", "path", "status"]
    )
    .unwrap();
}
