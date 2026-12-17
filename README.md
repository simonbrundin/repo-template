# Repository Template

Standardapplikation: **Nuxt 3** (SPA via nginx) + **Rust API** (Axum) +
**PostgreSQL** (CloudNativePG). I produktion deployas appen som en
**Crossplane App-resurs** – kompositionen i infrastructure-repot skapar
Deployment, Service, databas, schema-migration, backup och HTTPRoute.

## Arkitektur

```mermaid
flowchart LR
    Browser["🌐 Browser"]
    Nuxt["📱 Nuxt SPA (nginx)"]
    API["⚙️ Rust API (Axum)"]
    DB["🗄️ PostgreSQL (CNPG)"]
    OTel["📊 OTel Collector"]

    Browser -->|HTTP| Nuxt
    Nuxt -->|/api/ proxy| API
    Nuxt -->|/otlp/ proxy| OTel
    API -->|OTLP/HTTP| OTel
    API -->|SQL| DB
```

| Lager         | Teknologi                | Image                                         | Port                |
| ------------- | ------------------------ | --------------------------------------------- | ------------------- |
| **Frontend**  | Nuxt 3 (SPA, nginx)      | `nginx:alpine`                                | 80                  |
| **API**       | Rust (Axum)              | `distroless`                                  | 8080                |
| **Telemetri** | OTel Collector (contrib) | `otel/opentelemetry-collector-contrib:0.167.0` | 4317 / 4318 / 9464 |
| **Databas**   | PostgreSQL (CNPG)        | -                                             | 5432                |
| **Schema**    | Atlas Operator           | -                                             | -                   |
| **Plattform** | Crossplane `App`         | -                                             | -                   |

### Frontend → API

Nuxt (nginx) proxar `/api/` till `rust-api-service:8080` (prefixet `/api/`
strippas): `GET /api/health` → nginx → `rust-api-service:8080/health`. Det
ger samma-origin-anrop utan CORS och samma kod i dev och prod.

### API-dokumentation

Rust-API:t är code-first med utoipa: `/docs` (Scalar UI) och
`/docs/openapi.json`. Se `src/rust/README.md` för endpoints, env-variabler
och hur du lägger till en endpoint.

### Observabilitet (OpenTelemetry)

Rust-API:t skickar traces, metrics och logs och Nuxt-browsern skickar traces –
allt via **OTLP/HTTP** till `otel-collector:4318` i appens namespace:

- **Rust-API:t** använder `tracing` som instrumentations-API med
  `tracing-opentelemetry` (spans), `opentelemetry-appender-tracing` (logs) och
  OpenTelemetry metrics. Varje request blir en `http.server.request`-span med
  semconv-attribut och `http.server.request.duration`-histogram. W3C
  `traceparent`/baggage extraheras från inkommande headers.
- **Nuxt SPA** använder `@opentelemetry/browser-sdk` +
  `@opentelemetry/browser-instrumentation` (`document-load` och `fetch`) med
  `ZoneContextManager`. `fetch`-instrumentationen skickar `traceparent` på
  `/api/*`-anrop, så frontend → API blir en gemensam trace. Exporten går via
  samma-origin `/otlp/` (nginx-proxy till collectorn) – ingen CORS behövs.
  I `import.meta.dev` startas SDK:t inte.
- **Collectorn** (`environments/otel-collector/`, ingår i både base och prod)
  tar emot OTLP, exponerar metrics på `:9464` och scrapas i prod av
  kube-prometheus-stack via `ServiceMonitor` (label `release: kube-prometheus-stack`).
  I base/dev (Tilt) skrivs traces/loggar till collectorns logg (`debug`-exporter)
  eftersom dev-klustret saknar Tempo/Loki. I prod exporteras traces till
  **Tempo** (`tempo.observability.svc.cluster.local:4318`) och logs till
  **Loki** (`loki.observability.svc.cluster.local:3100/otlp`) via
  `environments/prod/otel-collector-config-patch.yaml` – plattformsstacken
  ligger i `infrastructure-flux/components/observability` (namespace
  `observability`).

Apparna styrs med standardmiljövariabler (`OTEL_EXPORTER_OTLP_ENDPOINT`,
`OTEL_SERVICE_NAME`, `OTEL_RESOURCE_ATTRIBUTES`, …). Rust-API:t exporterar bara
när en endpoint är satt; annars blir det vanlig `tracing`-loggning till stdout.
Plattformsstacken kör Loki 3 och Tempo 3 i single-replica på Longhorn och
Grafana får Loki/Tempo-datasourcer via ConfigMap (label `grafana_datasource=1`).
På sikt kan den per-app-collectorn ersättas av en central plattformscollector som
pekar på samma Tempo/Loki.

## Mappstruktur

```
repo-template/
├── .github/workflows/
│   ├── ci.yaml                 # Bygger images, uppdaterar environments/prod/app.yaml
│   └── pr-preview.yaml         # PR-images + preview-overlays
├── src/
│   ├── nuxt/                   # Nuxt SPA → image "nuxt-app"
│   └── rust/                   # Rust API → image "rust-api"
└── environments/
    ├── base/                   # Dev/Tilt-manifest: deployments, services, db/schema.sql
    ├── dev/                    # Tilt + dev-CNPG + AtlasSchema + pgAdmin
    ├── prod/                   # Crossplane App + Namespace + schema-ConfigMap + secrets/
    ├── otel-collector/         # OTel Collector (delas av base och prod)
    └── pr/                     # PR-preview-overlays (dynamiska)
```

## Miljöer

### Dev (Tilt)

`environments/base` + `environments/dev` körs med Tilt mot dev-klustret.
Dev-databasen är en lokal CNPG `Cluster` (`repo-template-db`), schema
appliceras av en `AtlasSchema` i `environments/dev/db/`.

```bash
cd environments/dev && tilt up
```

### Produktion (Crossplane `App`)

Produktionen består av följande saker i `environments/prod/`:

| Fil | Innehåll |
| --- | --- |
| `namespace.yaml` | Namespace `repo-template` |
| `app.yaml` | Crossplane `App` (`platform.simonbrundin.com/v1alpha1`) |
| `db/` | ConfigMap `repo-template-db-schema` (nyckeln `schema.sql`, inga seeds) |
| `secrets/` | SOPS-krypterade hemligheter |
| `otel-collector-servicemonitor.yaml` | ServiceMonitor för collectorns metrics |
| (delad) `../otel-collector/` | OTel Collector Deployment/Service/ConfigMap |

Crossplane-kompositionen `app` (i `infrastructure-flux/components/crossplane/`)
skapar resten i samma namespace:

- Deployment + Service: `nuxt-app` (80), `rust-api` (8080, `/health`)
- CNPG `Cluster`: `<app>-db` (storageClass `cnpg`, loggning, backup)
- `AtlasSchema`: `<app>-db-schema`
- `ObjectStore` + `ScheduledBackup`: `<app>-db-backups`, `<app>-db-daily`
- `HTTPRoute`: `app` mot `envoy/simons-gateway`
- Valfri `SecurityPolicy`: `<app>-oidc`

Konventioner som appen måste följa:

| Krav | Detalj |
| --- | --- |
| Namespace | Samma namn som `App`-resursen |
| Schema | ConfigMap `<app>-db-schema` med nyckel `schema.sql` |
| Backup | Secret `<app>-db-backup`, nycklarna `ACCESS_KEY_ID` + `ACCESS_SECRET_KEY` |
| OIDC (valfritt) | `spec.oidc.clientID` + `spec.oidc.clientSecretName`, Secret med nyckeln `client-secret` |
| Databas-URL | `rust-api` får `DATABASE_URL` automatiskt från `<app>-db-app/uri` (skapas av CNPG) |

Exempel på `environments/prod/app.yaml`:

```yaml
apiVersion: platform.simonbrundin.com/v1alpha1
kind: App
metadata:
  name: repo-template
  namespace: repo-template
spec:
  domain: repo-template.simonbrundin.com
  images:
    nuxt: ghcr.io/simonbrundin/repo-template-nuxt-app:<sha>
    api: ghcr.io/simonbrundin/repo-template-rust-api:<sha>
  # Valfritt:
  # oidc:
  #   clientID: "123456"
  #   clientSecretName: repo-template-oidc-client
  # database:
  #   storage: 2Gi
```

### Skapa backup-hemligheten

R2-nycklarna lagras SOPS-krypterade i `environments/prod/secrets/`:

```bash
cat > environments/prod/secrets/db-backup.yaml <<'EOF'
apiVersion: v1
kind: Secret
metadata:
  name: repo-template-db-backup
  namespace: repo-template
type: Opaque
stringData:
  ACCESS_KEY_ID: "<access key id>"
  ACCESS_SECRET_KEY: "<secret access key>"
EOF
sops --encrypt --age age1e6cmv0vp3ymmhnqv7rrgy2a7wpnnutawqy509wqm3cn7467cps6qupp354 \
  environments/prod/secrets/db-backup.yaml > environments/prod/secrets/db-backup.enc.yaml
rm environments/prod/secrets/db-backup.yaml
```

Lägg sedan `db-backup.enc.yaml` i `environments/prod/secrets/kustomization.yaml`
(och `git add -f`, eftersom `*.enc.yaml` är gitignorerad).

## CI/CD och GitOps

- **Push till main** → `ci.yaml` bygger `nuxt-app` och `rust-api` till GHCR och
  uppdaterar `spec.images` i `environments/prod/app.yaml` med commit-SHA:n,
  som committas tillbaka.
- **(infrastructure)** Flux-kustomizationen `apps/<app>` pekar på
  `environments/prod` och applicerar `App`-resursen. Crossplane reconciler den
  och skapar de komponerade resurserna.
- **PR preview** → `pr-preview.yaml` bygger PR-images och skapar en overlay i
  `environments/pr/<nummer>/` utifrån `environments/base`.

Flux ändrar aldrig Git och GitHub Actions applicerar aldrig direkt i klustret:
allt går via Git.

## Databasschema

`environments/base/db/schema.sql` är enda källan. Dev använder
`environments/base/db` direkt (inklusive `seeds.sql`) och `environments/dev/db`
lägger till CNPG-kluster + AtlasSchema. Prod genererar ConfigMap
`repo-template-db-schema` ur samma `schema.sql` (utan seeds) i
`environments/prod/db/`; AtlasSchema skapas av Crossplane-kompositionen.

Atlas har `lint.destructive.error: true` – destruktiva ändringar blockeras.

## Ny app från mallen

1. Skapa repot från mallen och byt namn `repo-template` → `<app>` i
   `environments/**`, `environments/prod/app.yaml` (name, namespace, domain,
   image-repon), workflow-filernas `IMAGE_PREFIX` samt dev-namespace.
2. Lägg till `infrastructure-flux/apps/<app>/` (GitRepository +
   Flux Kustomization mot `environments/prod`) i infrastructure-repot.
3. Skapa `environments/prod/secrets/db-backup.enc.yaml` enligt ovan.
4. Om appen ska ha OIDC: skapa en Zitadel-klient, lägg in secret
   `<app>-oidc-client` (nyckeln `client-secret`) och `spec.oidc` i `app.yaml`.

## Kommandon

```bash
# Nuxt
cd src/nuxt && bun install && bun run dev

# Rust
cd src/rust && cargo test && cargo clippy --all-targets -- -D warnings

# Dev-kluster
cd environments/dev && tilt up

# Validera prod-manifesten
kustomize build environments/prod
```
