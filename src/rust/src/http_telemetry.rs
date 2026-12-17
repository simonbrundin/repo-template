//! HTTP-middleware som skapar OpenTelemetry-kompatibla server-spans och
//! semconv-histogram för varje request.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request};
use axum::middleware::Next;
use axum::response::Response;
use opentelemetry::metrics::Histogram;
use opentelemetry::{KeyValue, global};
use opentelemetry_http::HeaderExtractor;
use tracing::Instrument;
use tracing_opentelemetry::OpenTelemetrySpanExt;

struct HttpMetrics {
    request_duration: Histogram<f64>,
}

fn http_metrics() -> &'static HttpMetrics {
    static METRICS: OnceLock<HttpMetrics> = OnceLock::new();
    METRICS.get_or_init(|| {
        let meter = global::meter("repo-template-api");
        let request_duration = meter
            .f64_histogram("http.server.request.duration")
            .with_unit("s")
            .with_description("Duration of HTTP server requests")
            .build();
        HttpMetrics { request_duration }
    })
}

/// Spårar varje HTTP-request som en server-span (med W3C `traceparent` som
/// förälder om klienten skickat en) och mäter duration enligt semconv.
pub async fn track_http_request(request: Request, next: Next) -> Response {
    let method = request.method().as_str().to_owned();
    let path = request.uri().path().to_owned();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|matched| matched.as_str().to_owned());
    let span_name = match route.as_deref() {
        Some(route) => format!("{method} {route}"),
        None => format!("{method} {path}"),
    };

    let parent_context = global::get_text_map_propagator(|propagator| {
        propagator.extract(&HeaderExtractor(request.headers()))
    });

    let span = tracing::info_span!(
        "http.server.request",
        otel.name = span_name.as_str(),
        otel.kind = "server",
        http.request.method = method.as_str(),
        url.path = path.as_str(),
        http.route = tracing::field::Empty,
        http.response.status_code = tracing::field::Empty,
    );
    if let Some(route) = route.as_deref() {
        span.record("http.route", route);
    }
    let _ = span.set_parent(parent_context);

    let start = Instant::now();
    let response = next.run(request).instrument(span.clone()).await;
    let status = response.status();
    let elapsed = start.elapsed();

    span.record("http.response.status_code", i64::from(status.as_u16()));
    record_metrics(&method, status.as_u16(), route.as_deref(), elapsed);

    response
}

fn record_metrics(method: &str, status: u16, route: Option<&str>, duration: Duration) {
    let mut attributes = vec![
        KeyValue::new("http.request.method", method.to_owned()),
        KeyValue::new("http.response.status_code", i64::from(status)),
    ];
    if let Some(route) = route {
        attributes.push(KeyValue::new("http.route", route.to_owned()));
    }

    http_metrics()
        .request_duration
        .record(duration.as_secs_f64(), &attributes);
}
