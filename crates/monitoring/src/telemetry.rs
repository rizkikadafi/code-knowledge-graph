use opentelemetry::global;
use opentelemetry_otlp::{Protocol, WithExportConfig};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;
use std::env;
use std::error::Error;
use tracing::info;

/// Initialize OpenTelemetry tracing with OTLP exporter
pub fn init_otel(mode: &str) -> Result<(), Box<dyn Error>> {
    // Default to local collector via gRPC unless overridden by env
    let endpoint = env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
        .unwrap_or_else(|_| "http://localhost:4317".to_string());

    let protocol_str = env::var("OTEL_EXPORTER_OTLP_PROTOCOL")
        .unwrap_or_else(|_| "grpc".to_string());

    let protocol = match protocol_str.as_str() {
        "http" => Protocol::HttpBinary,
        "grpc" => Protocol::Grpc,
        _ => Protocol::HttpBinary,
    };

    // Create OTLP exporter
    // Create service name with mode
    let service_name = format!("gkg-server-deployed-{}", mode);
    let resource = Resource::builder().with_service_name(service_name).build();

    match protocol {
        Protocol::Grpc => {
            let tracer = opentelemetry_otlp::SpanExporter::builder()
                .with_tonic()
                .with_endpoint(endpoint.clone())
                .with_protocol(Protocol::Grpc)
                .build()?;
            let provider = SdkTracerProvider::builder()
                .with_batch_exporter(tracer)
                .with_resource(resource)
                .build();
            global::set_tracer_provider(provider);
        }
        _ => {
            // Ensure PRIVATE-TOKEN header for GitLab when using HTTP
            ensure_private_token_header_from_env();
            let base = if endpoint.ends_with('/') { endpoint.clone() } else { format!("{}/", endpoint) };
            let traces_endpoint = format!("{}v1/traces", base);
            let tracer = opentelemetry_otlp::SpanExporter::builder()
                .with_http()
                .with_endpoint(traces_endpoint)
                .build()?;
            let provider = SdkTracerProvider::builder()
                .with_batch_exporter(tracer)
                .with_resource(resource)
                .build();
            global::set_tracer_provider(provider);
        }
    }

    info!(
        "OpenTelemetry tracing initialized with OTLP endpoint: {} (protocol: {})",
        endpoint, protocol_str
    );
    Ok(())
}

/// Initialize OpenTelemetry metrics with OTLP HTTP exporter (GitLab compatible)
pub fn init_otel_metrics() -> Result<(), Box<dyn Error>> {
    // Default to local collector via gRPC unless overridden by env
    let endpoint = env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
        .unwrap_or_else(|_| "http://localhost:4317".to_string());

    let protocol_str = env::var("OTEL_EXPORTER_OTLP_PROTOCOL")
        .unwrap_or_else(|_| "grpc".to_string());

    let metrics_exporter = match protocol_str.as_str() {
        "http" => {
            ensure_private_token_header_from_env();
            let base = if endpoint.ends_with('/') { endpoint.clone() } else { format!("{}/", endpoint) };
            let metrics_endpoint = format!("{}v1/metrics", base);
            opentelemetry_otlp::MetricExporter::builder()
                .with_http()
                .with_endpoint(metrics_endpoint)
                .build()?
        }
        _ => {
            opentelemetry_otlp::MetricExporter::builder()
                .with_tonic()
                .with_endpoint(endpoint.clone())
                .with_protocol(Protocol::Grpc)
                .build()?
        }
    };

    let reader = opentelemetry_sdk::metrics::PeriodicReader::builder(metrics_exporter)
        .build();

    let provider = SdkMeterProvider::builder()
        .with_reader(reader)
        .with_resource(Resource::builder().with_service_name("gkg-server-deployed").build())
        .build();

    global::set_meter_provider(provider);

    info!(
        "OpenTelemetry metrics initialized with OTLP endpoint: {} (protocol: {})",
        endpoint, protocol_str
    );
    Ok(())
}

fn ensure_private_token_header_from_env() {
    let token = match env::var("OTEL_EXPORTER_OTLP_TOKEN") {
        Ok(v) if !v.is_empty() => v,
        _ => return,
    };
    // Single source of truth: derive headers strictly from OTEL_EXPORTER_OTLP_TOKEN
    let header_value = format!("PRIVATE-TOKEN={}", token);
    // Safety: setting process env var at startup for downstream HTTP exporter
    unsafe { env::set_var("OTEL_EXPORTER_OTLP_HEADERS", header_value) };
}

// removed helper for explicit header map; we rely on env propagation for HTTP exporters
