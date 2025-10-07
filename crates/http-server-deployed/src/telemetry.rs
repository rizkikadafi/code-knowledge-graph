use axum::{extract::Request, middleware::Next, response::Response};
use opentelemetry::global;
use opentelemetry::trace::Tracer;
use opentelemetry_otlp::{Protocol, WithExportConfig};
use opentelemetry_sdk::trace::SdkTracerProvider;
use opentelemetry_sdk::Resource;
use std::env;
use std::error::Error;
use tracing::info;

/// Middleware to create OpenTelemetry spans for HTTP requests
pub async fn tracing_middleware(req: Request, next: Next) -> Response {
    let tracer = global::tracer("http-server-deployed");

    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    let span_name = format!("{} {}", method, path);

    tracer
        .in_span(span_name, |_cx| async move { next.run(req).await })
        .await
}

/// Initialize OpenTelemetry tracing with OTLP exporter
pub fn init_otel(mode: &str) -> Result<(), Box<dyn Error>> {
    // Read OTEL configuration from environment variables
    let endpoint = env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
        .unwrap_or_else(|_| "http://localhost:4317".to_string());

    let protocol_str =
        env::var("OTEL_EXPORTER_OTLP_PROTOCOL").unwrap_or_else(|_| "grpc".to_string());

    let protocol = match protocol_str.as_str() {
        "http" => Protocol::HttpBinary,
        "grpc" => Protocol::Grpc,
        _ => {
            info!(
                "Invalid OTEL_EXPORTER_OTLP_PROTOCOL: {}. Using grpc as default.",
                protocol_str
            );
            Protocol::Grpc
        }
    };

    // Create OTLP exporter
    let tracer = opentelemetry_otlp::SpanExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint.clone())
        .with_protocol(protocol)
        .build()?;

    // Create service name with mode
    let service_name = format!("gkg-server-deployed-{}", mode);

    // Create tracer provider with batch exporter
    let tracer_provider = SdkTracerProvider::builder()
        .with_batch_exporter(tracer)
        .with_resource(Resource::builder().with_service_name(service_name).build())
        .build();

    // Set as global tracer provider
    global::set_tracer_provider(tracer_provider);

    info!(
        "OpenTelemetry tracing initialized with OTLP endpoint: {} (protocol: {})",
        endpoint, protocol_str
    );
    Ok(())
}
