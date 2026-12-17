# Rust API (`src/rust`)

REST-API för repo-template byggt med **Axum + Tokio + Tower + utoipa
(OpenAPI) + Scalar UI**. Det är appens enda backend (Go-API:t är borttaget).

## Stack och varför

| Del             | Crate / verktyg         | Skäl                                                                 |
| --------------- | ----------------------- | -------------------------------------------------------------------- |
| HTTP-server     | **Axum** 0.8            | De facto-standard för Rust-webben; bygger på Tokio/hyper/Tower.        |
| Runtime         | **Tokio**               | Asynkron I/O, signaler och graceful shutdown.                         |
| Mellanlager     | **tower-http**          | CORS, tracing och andra standardlager.                                |
| Serialisering   | **serde** + **serde_json** | Standard i Rust-ekosystemet.                                          |
| OpenAPI         | **utoipa** 6 (+ **utoipa-axum**) | Code-first: specen genereras ur `#[utoipa::path]` och kan inte avvika från koden. |
| Dokumentation   | **Scalar UI**           | Läser OpenAPI-specen.                                                 |
| Loggning        | **tracing**             | Strukturerad loggning, filtreras med `RUST_LOG`.                      |
| Telemetri       | **OpenTelemetry** (OTLP/HTTP) | Traces, metrics och logs via standardenv; exporterar till OTel Collector när `OTEL_EXPORTER_OTLP_ENDPOINT` är satt. |

## Struktur

```
src/rust/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml      # pinnar toolchain (1.99.1) + clippy/rustfmt
├── Dockerfile               # multi-stage: musl-static → distroless
├── src/
│   ├── main.rs              # entrypoint: bind, graceful shutdown, healthcheck
│   ├── lib.rs               # build_app() – samma router används av testerna
│   ├── config.rs            # env-var-konfiguration
│   ├── openapi.rs           # OpenAPI-metadata (title, version, tags, servers)
│   ├── docs.rs              # Scalar UI (HTML)
│   ├── telemetry.rs         # tracing + OpenTelemetry (OTLP/HTTP, graceful shutdown)
│   ├── http_telemetry.rs    # server-spans, traceparent och request-histogram
│   └── routes/
│       ├── health.rs        # GET /health
│       └── greeting.rs      # GET /hello
└── tests/
    └── api.rs               # integrationstester mot den riktiga routern
```

## Kommandon

```bash
cd src/rust

cargo run                # starta API:t (PORT=8080)
cargo test               # integrationstester
cargo clippy --all-targets -- -D warnings
cargo fmt                # formatering
cargo build --release    # release-build

# Docker
docker build -t repo-template-rust-api .
docker run --rm -p 8080:8080 repo-template-rust-api
```

## Endpoints

| Endpoint            | Metod | Beskrivning                                        |
| ------------------- | ----- | --------------------------------------------------- |
| `/health`           | GET   | Status, version och tidsstämpel                     |
| `/hello`            | GET   | Enkel hälsning                                       |
| `/docs`             | GET   | Scalar UI (Swagger/OpenAPI-referens)                |
| `/docs/openapi.json`| GET   | OpenAPI 3.1-specen (genereras ur koden)              |

## Miljövariabler

| Variabel       | Default | Beskrivning                                                        |
| -------------- | ------- | ------------------------------------------------------------------- |
| `PORT`         | `8080`  | Port att lyssna på (`:8080` accepteras också)                       |
| `APP_VERSION`  | `dev`   | Version som visas i `/health`                                        |
| `API_HOST`     | -       | Sätts i OpenAPI-specens `servers` (t.ex. `https://api.example.com`) |
| `CORS_ORIGINS` | -       | Kommaseparerad lista eller `*`. Utan variabel är CORS avstängd.      |
| `RUST_LOG`     | `info`  | Loggnivå för `tracing` (`debug`, `info`, `warn`, `error`)           |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | - | Aktiverar OTLP-export (t.ex. `http://otel-collector:4318`). Utan den körs bara stdout-loggning. |
| `OTEL_EXPORTER_OTLP_PROTOCOL` | `http/protobuf` | OTLP/HTTP med protobuf (gRPC är inte inbyggt).              |
| `OTEL_SERVICE_NAME` | `rust-api` | `service.name`-resursattribut (standardenv).                     |
| `OTEL_RESOURCE_ATTRIBUTES` | - | Extra resursattribut, t.ex. `deployment.environment.name=dev`.   |
| `OTEL_SDK_DISABLED` | `false` | `true` stänger av OpenTelemetry även om endpoint är satt.           |

I produktion injicerar Crossplane-kompositionen dessutom `DATABASE_URL` från
CNPG:s Secret `<app>-db-app` (nyckeln `uri`). API:t använder den inte än.

## Lägga till en endpoint

1. Skapa/modifiera en modul i `src/routes/` och annotera handlern:

   ```rust
   #[utoipa::path(get, path = "/users", tag = "users",
       responses((status = 200, body = Vec<User>)))]
   pub async fn list_users() -> Json<Vec<User>> { /* ... */ }
   ```

2. Registrera routen i `src/lib.rs` – **en `.routes(routes!(...))` per path**:

   ```rust
   .routes(routes!(routes::users::list_users))
   ```

3. Kör `cargo test` – OpenAPI-specen uppdateras automatiskt, ingen
   genererad fil behöver committeras.

> **Obs:** `routes!(a, b)` lägger båda handlers i samma method-router och
> orsakar "Overlapping method route" om de har olika paths – använd en
> `.routes()`-rad per endpoint.

## Kubernetes / Tilt

| Fil                                       | Syfte                                                     |
| ----------------------------------------- | --------------------------------------------------------- |
| `environments/base/rust-api-deployment.yaml` | Deployment (image `rust-api:latest`, httpGet-probe mot `/health`) |
| `environments/base/rust-api-service.yaml`   | ClusterIP-service `rust-api-service` på port 8080         |
| `environments/base/kustomization.yaml`      | Registrerar deployment + service i base-overlayn         |
| `environments/dev/Tiltfile`                 | `docker_build("rust-api", "../../src/rust")` + port-forward + länkar till `/health` och `/docs` |

```bash
cd environments/dev && tilt up          # bygger och deployar rust-api:t
```

Tilt bygger imagen från `src/rust/Dockerfile` och sätter image-referensen i
Deploymenten automatiskt (`rust-api:latest` → `localhost:5000/rust-api:tilt-*`).
Base-overlayn används av `environments/dev` och PR-preview-overlays. I
produktion skapas deploymenten av Crossplane-kompositionen utifrån
`environments/prod/app.yaml` (image-tagg sätts av CI). Base-deploymenten sätter
`OTEL_*`-variablerna mot `http://otel-collector:4318`; i prod kommer de från
`spec.env` i `app.yaml`.

**Utanför scope just nu:**

- Ingen databaskoppling (t.ex. `sqlx`) ännu.
