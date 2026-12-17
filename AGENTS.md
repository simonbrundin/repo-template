# Arkitektur och agentinstruktioner

Standardapplikation: **Nuxt 3 (SPA)** + **Rust API (Axum)** + **PostgreSQL
(CloudNativePG)**, med **Atlas** för schema och **Crossplane** som plattform i
produktion. Go-delen är borttagen.

## Översikt

```
Browser → Nuxt SPA (nginx, :80) ─┬─ /api/ proxy → Rust API (Axum, :8080) → PostgreSQL
                                  └─ /otlp/ proxy → OTel Collector (:4318)
Rust API → OTLP/HTTP → OTel Collector
```

| Lager        | Teknologi          | Image            | Port |
| ------------ | ------------------ | ---------------- | ---- |
| Frontend     | Nuxt 3 (SPA)       | `nginx:alpine`   | 80   |
| API          | Rust + Axum        | `distroless`     | 8080 |
| Telemetri    | OTel Collector     | `otel/opentelemetry-collector-contrib` | 4318 / 9464 |
| Databas      | PostgreSQL (CNPG)  | -                | 5432 |
| Schema       | Atlas Operator     | -                | -    |
| Plattform    | Crossplane `App`   | -                | -    |

Rust-API:ts konfiguration, endpoints och konventioner (utoipa/OpenAPI,
Scalar UI, en `.routes()` per endpoint) står i `src/rust/README.md`.
Nuxt proxar `/api/` i `src/nuxt/Dockerfile` till `rust-api-service:8080`
(prefixet strippas, så `/api/health` når Rust-API:ts `/health`) och proxar
`/otlp/` till `otel-collector:4318`. OpenTelemetry (traces/metrics/logs) är
påslagen i både Rust-API:t och Nuxt SPA – se `README.md` (Observabilitet).

## Mappar

- `src/nuxt` – Nuxt SPA → image `nuxt-app`
- `src/rust` – Rust API → image `rust-api`
- `environments/base` – dev/Tilt-manifest (nuxt/rust deployments + services,
  `db/schema.sql`, `db/seeds.sql`)
- `environments/dev` – Tilt-overlay (CNPG-kluster, AtlasSchema, pgAdmin)
- `environments/prod` – Crossplane `App` + Namespace + schema-ConfigMap + `secrets/`
- `environments/otel-collector` – OTel Collector Deployment/Service/ConfigMap
  (delas av base och prod)
- `environments/pr` – PR-preview-overlays (genereras av CI)
- `.github/workflows/ci.yaml` – bygger images och uppdaterar
  `environments/prod/app.yaml`
- `.github/workflows/pr-preview.yaml` – PR-images + preview-overlay

## Kommandon

```bash
# Nuxt
cd src/nuxt && bun install && bun run dev
cd src/nuxt && bun run generate

# Rust
cd src/rust && cargo test
cd src/rust && cargo clippy --all-targets -- -D warnings
cd src/rust && cargo fmt

# Dev (Tilt, eget kluster)
cd environments/dev && tilt up

# Validera manifest
kustomize build environments/base
kustomize build environments/prod
kustomize build --enable-helm --load-restrictor LoadRestrictionsNone environments/dev
```

## Produktion

`environments/prod` innehåller:

- `namespace.yaml` – Namespace `repo-template`
- `app.yaml` – Crossplane `App` (`platform.simonbrundin.com/v1alpha1`)
- `db/` – ConfigMap `repo-template-db-schema` med `schema.sql` (utan seeds)
- `secrets/` – SOPS-krypterade hemligheter (`kustomization.yaml` listar dem)
- `otel-collector-servicemonitor.yaml` – ServiceMonitor för collectorns metrics
- `../otel-collector/` (delad) – OTel Collector Deployment/Service/ConfigMap

Crossplane-kompositionen `app` i `infrastructure-flux/components/crossplane/`
skapar Deployment/Service för nuxt-app och rust-api, CNPG `Cluster <app>-db`,
`AtlasSchema <app>-db-schema`, ObjectStore + ScheduledBackup,
HTTPRoute och (om `spec.oidc`) SecurityPolicy.

**Konventioner som måste hållas:**

- App-namn = namespace (räkna med `repo-template` → `<app>` vid kopiering).
- Schema-ConfigMap heter `<app>-db-schema` med nyckeln `schema.sql`.
- Backup-Secret heter `<app>-db-backup` (ACCESS_KEY_ID, ACCESS_SECRET_KEY).
- Valfri OIDC-Secret heter `<app>-oidc-client` med nyckeln `client-secret`.
- `rust-api` får `DATABASE_URL` från CNPG:s Secret `<app>-db-app` (nyckeln `uri`).
- OTel Collector heter `otel-collector` (Service port 4318) i appens namespace;
  `spec.env` i `app.yaml` sätter `OTEL_EXPORTER_OTLP_ENDPOINT` m.m. för `rust-api`.
- Tempo och Loki driftas på plattformsnivå (`infrastructure-flux/components/observability`,
  namespace `observability`); prod-collectorn exporterar traces→Tempo och logs→Loki
  via `environments/prod/otel-collector-config-patch.yaml`, medan base/dev kör debug.

`spec.images` i `app.yaml` får **inte** redigeras manuellt – CI sätter taggarna
till commit-SHA:n vid merge till main.

## Schema

`environments/base/db/schema.sql` är enda källan. Dev använder
`environments/base/db` (schema + seeds) + `environments/dev/db/atlas-schema.yaml`.
Prod genererar ConfigMap ur samma `schema.sql` (seeds borttagna) i
`environments/prod/db/`. Atlas `lint.destructive.error: true` – destruktiva
ändringar (DROP TABLE/COLUMN) blockeras.

## GitOps

- GitHub Actions committar aldrig direkt till klustret; allt går via Git.
- CI uppdaterar bara `environments/prod/app.yaml` (images) och
  `environments/pr/<nummer>/` (previews).
- Flux i infrastructure-repot läser `environments/prod` och applicerar `App`.

## Hemligheter

Aldrig i klartext. SOPS + age med infrastructur-repots publika nyckel;
krypterade filer har `*.enc.yaml` (gitignorerade – nya måste läggas med
`git add -f`). Se `README.md` för hur `db-backup.enc.yaml` skapas.

## Vid namnbyte till ny app

Byt ut `repo-template` mot `<app>` i: `environments/**/*.yaml` (inkl. prod
namespace/app/domain/image-repon och ConfigMap/Secret-namn), `.github/workflows/*`
(`IMAGE_PREFIX`), `README.md` och `AGENTS.md`.
