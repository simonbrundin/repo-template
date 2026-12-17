//! OpenTelemetry-konfiguration för API:et.
//!
//! All telemetri skickas via OTLP/HTTP med standardmiljövariabler
//! (`OTEL_EXPORTER_OTLP_ENDPOINT`, `OTEL_SERVICE_NAME`,
//! `OTEL_RESOURCE_ATTRIBUTES`, …). Om ingen `OTEL_EXPORTER_OTLP_*_ENDPOINT`
//! är satt (eller `OTEL_SDK_DISABLED=true`) körs bara vanlig
//! `tracing`-loggning till stdout.

use std::env;

use opentelemetry::KeyValue;
use opentelemetry::global;
use opentelemetry::propagation::TextMapCompositePropagator;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{LogExporter, MetricExporter, SpanExporter};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::SdkLoggerProvider;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::propagation::{BaggagePropagator, TraceContextPropagator};
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Håller liv i de globala OTel-providers och stänger dem snyggt vid avslut.
#[derive(Default)]
pub struct TelemetryGuard {
    tracer_provider: Option<SdkTracerProvider>,
    meter_provider: Option<SdkMeterProvider>,
    logger_provider: Option<SdkLoggerProvider>,
}

impl TelemetryGuard {
    /// Flush:ar och stänger alla telemetriproviders (anropas efter graceful shutdown).
    pub fn shutdown(&self) {
        if let Some(provider) = &self.logger_provider
            && let Err(error) = provider.shutdown()
        {
            eprintln!("kunde inte stänga OTel-loggerprovider: {error}");
        }
        if let Some(provider) = &self.tracer_provider
            && let Err(error) = provider.shutdown()
        {
            eprintln!("kunde inte stänga OTel-tracerprovider: {error}");
        }
        if let Some(provider) = &self.meter_provider
            && let Err(error) = provider.shutdown()
        {
            eprintln!("kunde inte stänga OTel-meterprovider: {error}");
        }
    }
}

/// Initierar `tracing` + (när OTLP är konfigurerat) OpenTelemetry för
/// traces, metrics och logs.
pub fn init_telemetry(version: &str) -> TelemetryGuard {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    if !otel_enabled() {
        init_fmt_only(filter);
        return TelemetryGuard::default();
    }

    let exporters = match build_exporters() {
        Ok(exporters) => exporters,
        Err(error) => {
            eprintln!("OpenTelemetry avstängt: kunde inte skapa OTLP-exportör: {error}");
            init_fmt_only(filter);
            return TelemetryGuard::default();
        }
    };
    let (span_exporter, metric_exporter, log_exporter) = exporters;

    // W3C tracecontext (traceparent) + baggage enligt OpenTelemetry-specen.
    global::set_text_map_propagator(TextMapCompositePropagator::new(vec![
        Box::new(TraceContextPropagator::new()),
        Box::new(BaggagePropagator::new()),
    ]));

    let resource = build_resource(version);

    let tracer_provider = SdkTracerProvider::builder()
        .with_resource(resource.clone())
        .with_batch_exporter(span_exporter)
        .build();
    let tracer = tracer_provider.tracer("repo-template-api");
    global::set_tracer_provider(tracer_provider.clone());

    let meter_provider = SdkMeterProvider::builder()
        .with_resource(resource.clone())
        .with_periodic_exporter(metric_exporter)
        .build();
    global::set_meter_provider(meter_provider.clone());

    let logger_provider = SdkLoggerProvider::builder()
        .with_resource(resource)
        .with_batch_exporter(log_exporter)
        .build();

    let trace_layer = tracing_opentelemetry::layer().with_tracer(tracer);
    let log_layer = OpenTelemetryTracingBridge::new(&logger_provider);

    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_target(false))
        .with(trace_layer)
        .with(log_layer)
        .init();

    TelemetryGuard {
        tracer_provider: Some(tracer_provider),
        meter_provider: Some(meter_provider),
        logger_provider: Some(logger_provider),
    }
}

fn init_fmt_only(filter: EnvFilter) {
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_target(false))
        .init();
}

fn build_exporters() -> Result<(SpanExporter, MetricExporter, LogExporter), String> {
    let span_exporter = SpanExporter::builder()
        .with_http()
        .build()
        .map_err(|error| error.to_string())?;
    let metric_exporter = MetricExporter::builder()
        .with_http()
        .build()
        .map_err(|error| error.to_string())?;
    let log_exporter = LogExporter::builder()
        .with_http()
        .build()
        .map_err(|error| error.to_string())?;
    Ok((span_exporter, metric_exporter, log_exporter))
}

fn build_resource(version: &str) -> Resource {
    let mut builder = Resource::builder();
    if env::var("OTEL_SERVICE_NAME")
        .map(|value| value.trim().is_empty())
        .unwrap_or(true)
    {
        builder = builder.with_service_name("rust-api");
    }
    builder
        .with_attribute(KeyValue::new("service.version", version.to_string()))
        .build()
}

fn otel_enabled() -> bool {
    if env::var("OTEL_SDK_DISABLED")
        .map(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "1"))
        .unwrap_or(false)
    {
        return false;
    }

    [
        "OTEL_EXPORTER_OTLP_ENDPOINT",
        "OTEL_EXPORTER_OTLP_TRACES_ENDPOINT",
        "OTEL_EXPORTER_OTLP_METRICS_ENDPOINT",
        "OTEL_EXPORTER_OTLP_LOGS_ENDPOINT",
    ]
    .iter()
    .any(|name| {
        env::var(name)
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false)
    })
}
