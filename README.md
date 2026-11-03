# Repository Template

Detta repo innehåller applikationskod och GitOps-manifest för repo-template.

## Applikationsarkitektur

```mermaid
flowchart LR
    Browser["🌐 Browser"]
    Nuxt["📱 Nuxt SPA (nginx)"]
    API["⚙️ Go API (Gin)"]
    DB["🗄️ PostgreSQL"]

    Browser -->|HTTP| Nuxt
    Nuxt -->|fetch| API
    API -->|SQL| DB
```

| Lager        | Teknologi    | Docker Image   | Port | Syfte                 |
| ------------ | ------------ | -------------- | ---- | --------------------- |
| **Frontend** | Nuxt 3 (SPA) | `nginx:alpine` | 80   | Interface + API proxy |
| **API**      | Go + Gin     | `distroless`   | 8080 | REST API, affärslogik |
| **CLI**      | Go           | Lokal binär    | -    | Utvecklingsverktyg    |
| **Databas**  | PostgreSQL   | (extern)       | 5432 | Data-lagring          |

### Frontend → API Kommunikation

Nuxt (nginx) proxar `/api/` förfrågningar till Go API:

```
Browser → Nuxt SPA → nginx → Go API
           /api/health    proxy   :8080
```

**Fördelar:**

- Samma-origin anrop (ingen CORS)
- Inga hårdkodade portar
- Samma kod i dev och prod

### API Dokumentation

Go API har OpenAPI-dokumentation med Scalar UI:

| Endpoint             | Beskrivning            |
| -------------------- | ---------------------- |
| `/docs/`             | Scalar UI (dark theme) |
| `/docs/openapi.json` | OpenAPI spec           |

Dokumentation genereras med **swaggo/swag** och serveras med **gin-openapi**.

### CLI-verktyg

CLI-verktyg kompileras lokalt (ej i Docker) för enkelhet:

```bash
# Kompilera och kör CLI
cd src/go
go build -o cli ./cmd/cli
./cli tui    # Interaktiv TUI
./cli get    # Visa räknare
./cli inc    # Öka
./cli dec    # Minska
```

### Varför SPA?

- **Enklare byta frontend** - Nuxt/Vue kan bytas ut mot React/Svelte utan att ändra API
- **Backend logik i Go** - All affärslogik, databashantering och API-endpoints är i Go
- **Löst kopplade komponenter** - Frontend och backend utvecklas och deployas separat
- **Mindre Docker-image** - nginx:alpine (63MB) istället för Node-runtime (280MB)

---

## Översikt

```mermaid
flowchart LR
    subgraph APP_REPO["📁 repo-template (detta repo)"]
        CODE["src/ (nuxt, go, rust)"]
        MANIFESTS["environments/"]
    end

    subgraph INFRA_REPO["📁 infrastructure"]
        FLUX_CONFIG["infrastructure-flux/apps/repo-template/"]
    end

    subgraph K8S["☸ Kubernetes"]
        FLUX["Flux"]
        CLUSTER["Kluster"]
    end

    CODE -->|bygger| IMAGE
    IMAGE["GHCR Image"]
    MANIFESTS -->|pekar på| FLUX_CONFIG
    FLUX_CONFIG -->|GitRepository + Kustomization| FLUX
    FLUX -->|deployar| CLUSTER
    IMAGE -->|används av| CLUSTER
```

---

## Repositories

### repo-template (detta repo)

Innehåller:

- **Applikationskod** i `src/nuxt` (SPA), `src/go` (API + CLI) och `src/rust` (API)
- **GitOps-manifest** i `environments/`
- **CI/CD** i `.github/workflows/`

### infrastructure

Innehåller:

- **Flux-konfiguration** i `infrastructure-flux/apps/repo-template/`
- **Kubernetes-komponenter** i `infrastructure-flux/components/`

---

## Mappstruktur

```
repo-template/
├── .github/
│   └── workflows/
│       ├── ci.yaml                     # Bygger och pushar alla images, uppdaterar prod-overlayn
│       └── pr-preview.yaml             # Bygger PR-images och skapar PR-preview-overlays
│
├── src/
│   ├── nuxt/                          # Frontend (Nuxt SPA) → image "nuxt-app"
│   │   └── Dockerfile                 # Byggs till GHCR image
│   ├── go/                            # Backend (Go API + CLI) → image "go-api"
│   │   └── Dockerfile
│   └── rust/                          # Backend (Rust API) → image "rust-api"
│       └── Dockerfile
│
└── environments/
    ├── base/                         # Gemensamma manifests (för alla miljöer)
    │   ├── kustomization.yaml
    │   ├── namespace.yaml
    │   ├── go-api-deployment.yaml
    │   ├── go-api-service.yaml
    │   ├── rust-api-deployment.yaml
    │   ├── rust-api-service.yaml
    │   ├── nuxt-deployment.yaml
    │   └── nuxt-service.yaml
    │
    ├── dev/                          # Lokal dev (Tilt + lokal registry)
    │
    ├── prod/                         # Produktions-overlay
    │   ├── kustomization.yaml       # resources: [../base] + images (GHCR)
    │   ├── db/                      # Atlas-schema för prod
    │   └── httproute.yaml
    │
    └── pr/                          # PR Preview overlays (dynamiska)
        ├── kustomization.yaml       # [preview-info.yaml, ./157, ./158, ...] ← uppdateras av CI
        └── <PR_NUM>/
            ├── kustomization.yaml   # resources: [../../base] + images + namespace
            └── httproute.yaml
```

---

## Kustomize-arkitektur

```
┌─────────────────────────────────────────────────────────────┐
│                      environments/                          │
├─────────────────────────────────────────────────────────────┤
│                                                             │
│   ┌─────────────┐                                           │
│   │    base/    │  ← Gemensamma manifests                   │
│   │             │    (namespace, deployment, service, etc.) │
│   │  deployment │                                           │
│   │  service    │                                           │
│   │  httproute  │                                           │
│   └──────┬──────┘                                           │
│          │                                                   │
│          │  refereras av                                     │
│          ▼                                                   │
│   ┌─────────────────────────────────────────────────────┐  │
│   │                 Overlays                              │  │
│   ├─────────────────────────────────────────────────────┤  │
│   │                                                       │  │
│   │  prod/             pr/157/        pr/158/           │  │
│   │  ├─ kustomize      ├─ kustomize    ├─ kustomize    │  │
│   │  └─ namespace      └─ patches       └─ patches       │  │
│   │                                                       │  │
│   └─────────────────────────────────────────────────────┘  │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

### Base (`environments/base/`)

Innehåller standardmanifest för appen. Används av alla miljöer.

### Production (`environments/prod/`)

Produktions-specifika overrides. Namespace sätts till `repo-template` och
image-taggarna pekar på GHCR (uppdateras av CI vid varje merge till `main`):

```yaml
# environments/prod/kustomization.yaml
namespace: repo-template

resources:
  - ../base
  - ./db
  - httproute.yaml

images:
  - name: nuxt-app
    newName: ghcr.io/simonbrundin/repo-template-nuxt-app
    newTag: main # ← uppdateras av CI till commit-sha
  - name: go-api
    newName: ghcr.io/simonbrundin/repo-template-go-api
    newTag: main
  - name: rust-api
    newName: ghcr.io/simonbrundin/repo-template-rust-api
    newTag: main
```

### PR Previews (`environments/pr/<NUM>/`)

Dynamiskt skapade av GitHub Actions. Varje PR får sin egen overlay med
base-overlayn, egna image-taggar, egen namespace och egen HTTPRoute:

```yaml
# environments/pr/157/kustomization.yaml
namespace: pr-157 # ← Unik per PR

resources:
  - ../../base
  - httproute.yaml

images:
  - name: nuxt-app
    newName: ghcr.io/simonbrundin/repo-template-nuxt-app
    newTag: pr-157-<sha>
  # ... go-api, rust-api
```

---

## Hur Flux hittar manifesten

### I `infrastructure/infrastructure-flux/apps/repo-template/`

```
infrastructure-flux/apps/repo-template/
├── gitrepository.yaml        # ← Flux läser repo-template repo
├── flux-kustomization.yaml  # ← Två Kustomizations
└── kustomization.yaml
```

```yaml
# gitrepository.yaml
apiVersion: source.toolkit.fluxcd.io/v1
kind: GitRepository
metadata:
  name: repo-template
  namespace: flux-system
spec:
  url: ssh://git@github.com/simonbrundin/repo-template
  ref:
    branch: main
```

```yaml
# flux-kustomization.yaml
---
# Produktion
apiVersion: kustomize.toolkit.fluxcd.io/v1
kind: Kustomization
metadata:
  name: repo-template
spec:
  path: environments/prod # ← Läser repo-template/environments/prod
  sourceRef:
    kind: GitRepository
    name: repo-template

---
# PR Previews
apiVersion: kustomize.toolkit.fluxcd.io/v1
kind: Kustomization
metadata:
  name: repo-template-previews
spec:
  path: ./environments/pr # ← Läser repo-template/environments/pr
  sourceRef:
    kind: GitRepository
    name: repo-template
  prune: true # Städar bort resurser vid borttagning
```

---

## CI/CD Flöde

### Pull Request

```mermaid
flowchart TB
    subgraph DEVELOPER["👤 Developer"]
        PUSH[git push]
        PR[Skapa PR]
    end

    subgraph CI["⚡ GitHub Actions"]
        TEST[Test & Lint]
        BUILD[docker build]
        PUSH_IMAGE[Push to GHCR]
        CREATE_OVERLAY[Skapar pr/<NUM>/]
        UPDATE_KUSTOMIZE[Uppdaterar pr/kustomization.yaml]
        COMMIT[git commit & push]
    end

    subgraph GIT["📁 Git Repository"]
        ENV_PR["environments/pr/<NUM>/"]
        ENV_BASE["environments/base/"]
        ENV_PR_KUSTOMIZE["environments/pr/kustomization.yaml"]
    end

    subgraph CLUSTER["☸ Kubernetes"]
        FLUX[Flux]
        NS["Namespace: pr-<NUM>"]
        DEPLOY["Deployment"]
        ROUTE["HTTPRoute"]
    end

    PUSH --> PR
    PR --> TEST
    TEST --> BUILD
    BUILD --> PUSH_IMAGE
    PUSH_IMAGE --> CREATE_OVERLAY
    CREATE_OVERLAY --> UPDATE_KUSTOMIZE
    UPDATE_KUSTOMIZE --> COMMIT
    COMMIT --> GIT

    ENV_PR_KUSTOMIZE --> FLUX
    ENV_PR --> FLUX
    ENV_BASE --> ENV_PR
    FLUX --> NS
    NS --> DEPLOY
    DEPLOY --> ROUTE
```

### Steg-för-steg

| Steg | Action                                          | Var                                       |
| ---- | ----------------------------------------------- | ----------------------------------------- |
| 1    | Developer skapar PR                             | GitHub                                    |
| 2    | GitHub Actions triggas                          | `.github/workflows/pr-preview.yaml`       |
| 3    | Bygger images (nuxt-app, go-api, rust-api)      | `src/*/Dockerfile`                        |
| 4    | Pushar till GHCR                                | Tag: `pr-<NUM>-<sha>`                     |
| 5    | Skapar `environments/pr/<NUM>/`                 | overlay + httproute                       |
| 6    | Uppdaterar `environments/pr/kustomization.yaml` | Lägger till `./<NUM>`                     |
| 7    | Commit & push                                   | Till PR-branchen                          |
| 8    | Flux ser ändringarna                            | `infrastructure-flux/apps/repo-template/` |
| 9    | Flux deployar                                   | `pr-<NUM>` namespace                      |

### PR Stängning

| Steg | Action                                          |
| ---- | ----------------------------------------------- |
| 1    | Developer stänger PR                            |
| 2    | GitHub Actions triggas                          |
| 3    | Tar bort `environments/pr/<NUM>/`               |
| 4    | Uppdaterar `environments/pr/kustomization.yaml` |
| 5    | Flux tar bort resurser (prune: true)            |

### Merge till main (produktion)

| Steg | Action                                              | Var                          |
| ---- | --------------------------------------------------- | ---------------------------- |
| 1    | PR mergas till `main`                               | GitHub                       |
| 2    | `ci.yaml` bygger och pushar alla images             | GHCR (`:main` + `:<sha>`)    |
| 3    | `ci.yaml` sätter image-taggarna i prod-overlayn     | `environments/prod/kustomization.yaml` |
| 4    | Commit & push till `main`                           | GitHub                       |
| 5    | Flux ser ändringarna och deployar                   | Namespace `repo-template`    |

---

## GitOps-principen

```
┌─────────────────────────────────────────────────────────────┐
│                                                             │
│   GitHub Actions                   Flux                      │
│                                                             │
│   ┌───────────────┐              ┌───────────────┐         │
│   │  Bygger image │   push       │  Läser Git    │         │
│   │  Commit:ar    │ ──────────▶  │  Deployar     │         │
│   │  manifests    │              │  Kubernetes   │         │
│   └───────────────┘              └───────────────┘         │
│                                                             │
│   ÄNDRAR INTE KLASTRET DIREKT    LÄSER ENBART FRÅN GIT    │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

**Regler:**

1. GitHub Actions **aldrig** applicerar direkt till Kubernetes
2. Flux **aldrig** ändrar Git
3. Allt går via Git

---

## Miljöer

| Miljö          | Källa                      | Styrning              | URL                    |
| -------------- | -------------------------- | --------------------- | ---------------------- |
| **production** | `environments/prod/`       | Flux                  | `prflow.example.com`   |
| **preview**    | `environments/pr/<NUM>/`   | Flux + GitHub Actions | `pr-<NUM>.example.com` |
| **dev**        | lokalt                     | Tilt                  | `localhost:3000`       |

### Images

| Komponent | Image                                         | Källa                 |
| --------- | --------------------------------------------- | --------------------- |
| SPA       | `ghcr.io/simonbrundin/repo-template-nuxt-app` | `src/nuxt/Dockerfile` |
| Go API    | `ghcr.io/simonbrundin/repo-template-go-api`   | `src/go/Dockerfile`   |
| Rust API  | `ghcr.io/simonbrundin/repo-template-rust-api` | `src/rust/Dockerfile` |

I `environments/base` heter images `nuxt-app:latest`, `go-api:latest` och
`rust-api:latest` så att Tilt kan substituera dem mot den lokala registryn.
Överlayarna (`prod`, `pr`) pekar om dem till GHCR via kustomizes `images:`.

---

## Infrastructure-koppling

```
infrastructure/
└── infrastructure-flux/
    └── apps/
        └── repo-template/                    # ← Konfiguration för denna app
            ├── gitrepository.yaml       # Läser repo-template repo
            └── flux-kustomization.yaml  # Två Kustomizations:
                                         #   - repo-template (prod)
                                         #   - repo-template-previews (PRs)
```

### Lägga till en ny app

1. Skapa mapp i `infrastructure-flux/apps/<app>/`
2. Lägg till `gitrepository.yaml`
3. Lägg till `flux-kustomization.yaml`
4. Uppdatera `infrastructure-flux/apps/kustomization.yaml`

---

## Preview URL

```
https://pr-<NUM>.example.com
```

**Förutsättningar:**

- `external-dns` konfigurerad i klustret
- Gateway `traefik-gateway` finns i `flux-system`
- DNS pekar mot klustret

---

## Architecture Overview

```mermaid
flowchart TB
    subgraph REPO["Git Repository / Source Code"]
        APP_SOURCE["Application Source Code"]

        subgraph GITOPS["GitOps"]
            BASE["environments/base"]
            DEV_GITOPS["environments/dev"]
            PR_GITOPS["environments/pr"]
            PROD_GITOPS["environments/prod"]
        end
    end

    subgraph LAPTOP[" "]
        LAPTOP_TITLE["💻 LAPTOP"]

        subgraph DEVENV[" "]
            DEV_TITLE["Developer Environment"]

            IDE["Neovim / VS Code / IDE"]
            TOOLS["Development Tools"]

            subgraph WT1["Worktree: main"]
                WORKTREE1["Source Code"]
            end

            subgraph WT2["Worktree: feature-login"]
                WORKTREE2["Source Code"]
            end

            IDE --> WORKTREE1
            IDE --> WORKTREE2
            TOOLS --> WORKTREE1
            TOOLS --> WORKTREE2
        end
    end

    APP_SOURCE --> WORKTREE1
    APP_SOURCE --> WORKTREE2

    WORKTREE1 --> TILT1["Tilt"]
    WORKTREE2 --> TILT2["Tilt"]

    subgraph K8S[" "]
        K8S_TITLE["☸ TALOS KUBERNETES CLUSTER"]

        subgraph DEVROW[" "]
            subgraph DEV1["🔵 Namespace: dev-main"]
                APP1["Application"]
                DB1["Database"]
                ROUTE1["HTTPRoute"]
            end

            subgraph DEV2["🔵 Namespace: dev-feature-login"]
                APP2["Application"]
                DB2["Database"]
                ROUTE2["HTTPRoute"]
            end
        end

        subgraph DELIVERYROW[" "]
            subgraph PR["🟡 Namespace: pr-123"]
                PRAPP["Application"]
                PRDB["Database"]
                PRROUTE["HTTPRoute"]
            end

            subgraph PROD["🟢 Namespace: repo-template"]
                PRODAPP["Application"]
                PRODDB["Database"]
                PRODROUTE["HTTPRoute"]
            end
        end
    end

    TILT1 --> DEV1
    TILT2 --> DEV2

    WORKTREE2 --> PRREQ["Pull Request"]

    subgraph DELIVERY[" "]
        DELIVERY_TITLE["CI / GitOps"]

        CI["CI"]
        IMAGE["Container Image"]
        REGISTRY["Container Registry"]
        FLUX["Flux"]

        PRREQ --> CI
        CI --> IMAGE
        IMAGE --> REGISTRY
    end

    BASE -.-> DEV_GITOPS
    BASE -.-> PR_GITOPS
    BASE -.-> PROD_GITOPS
    DEV_GITOPS -.-> DEV1
    PR_GITOPS -.-> FLUX
    PROD_GITOPS -.-> FLUX

    REGISTRY --> FLUX
    FLUX --> PR
    PR --> REVIEW["Review / Merge"]
    REVIEW --> FLUX
    FLUX --> PROD

    classDef base fill:#8b5cf6,stroke:#7c3aed,color:#ffffff
    classDef dev fill:#3b82f6,stroke:#1d4ed8,color:#ffffff
    classDef pr fill:#facc15,stroke:#ca8a04,color:#111827
    classDef prod fill:#22c55e,stroke:#15803d,color:#ffffff

    class BASE base
    class APP1,DB1,ROUTE1,APP2,DB2,ROUTE2 dev
    class PRAPP,PRDB,PRROUTE pr
    class PRODAPP,PRODDB,PRODROUTE prod

    classDef title fill:none,stroke:none,color:#0f172a,font-size:18px,font-weight:bold
    class LAPTOP_TITLE,DEV_TITLE,K8S_TITLE,DELIVERY_TITLE title

    style REPO fill:#f1f5f9,stroke:#334155,stroke-width:3px,color:#0f172a
    style GITOPS fill:#ffffff,stroke:#64748b,stroke-width:2px,color:#0f172a
    style LAPTOP fill:#e2e8f0,stroke:#334155,stroke-width:3px
    style DEVENV fill:#ffffff,stroke:#64748b,stroke-width:2px
    style K8S fill:#f8fafc,stroke:#334155,stroke-width:3px
    style DELIVERY fill:#ffffff,stroke:#94a3b8
    style DEVROW fill:none,stroke:none
    style DELIVERYROW fill:none,stroke:none
```

## Databasschema

```mermaid
erDiagram
    %!generate db diagram from schema.sql
```

### Schema-hantering

Databasen hanteras via **Atlas Operator** i Kubernetes. Schemat definieras deklarativt och reconcilas automatiskt.

#### Arkitektur

```
┌─────────────────────────────────────────────────────────────┐
│                  environments/base/db/                       │
├─────────────────────────────────────────────────────────────┤
│                                                              │
│  schema.sql ──kustomize──▶ ConfigMap ──Atlas──▶ PostgreSQL  │
│                                                              │
│  atlas-schema.yaml ──Flux──▶ AtlasSchema CRD                 │
│                                                              │
└─────────────────────────────────────────────────────────────┘
```

| Fil                  | Syfte                                          |
| -------------------- | ---------------------------------------------- |
| `schema.sql`         | SQL-definition av tabeller, index, constraints |
| `atlas-schema.yaml`  | Atlas Operator CRD som pekar på ConfigMap      |
| `kustomization.yaml` | Bygger ConfigMap från schema.sql               |

#### Säkerhetspolicy

Atlas Operator har `lint.destructive.error: true` - destruktiva ändringar (DROP TABLE, DROP COLUMN, etc.) blockeras och måste hanteras manuellt.

---

## Ändringsflöde: Dev → PR → Prod

### Schema-ändringar

**Alla schema-ändringar börjar i `environments/base/db/schema.sql`**:

```
┌─────────────────────────────────────────────────────────────────────┐
│                        Ändringsflöde                                 │
├─────────────────────────────────────────────────────────────────────┤
│                                                                      │
│  1. REDIGERA schema.sql                                              │
│     └── environments/base/db/schema.sql                               │
│                                                                      │
│  2. TESTA lokalt (Tilt)                                              │
│     └── environments/dev/                                            │
│         └── Atlas Operator applicerar schema till dev-databas         │
│                                                                      │
│  3. SKAPA PR                                                         │
│     └── PR Preview skapas med base-schema                            │
│         └── Atlas applicerar schema till pr-<NUM>-databas            │
│                                                                      │
│  4. MERGE till main                                                  │
│     └── Flux deployar till prod                                      │
│         └── Atlas applicerar schema till produktions-databas          │
│                                                                      │
└─────────────────────────────────────────────────────────────────────┘
```

### Steg-för-steg: Lägga till en ny tabell

**1. Redigera base-schema**

```bash
# Editera schema.sql i base
vim environments/base/db/schema.sql
```

```sql
-- Lägg till ny tabell
CREATE TABLE IF NOT EXISTS projects (
    id          BIGSERIAL PRIMARY KEY,
    user_id     BIGINT REFERENCES users(id) ON DELETE CASCADE,
    name        VARCHAR(255) NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_projects_user_id ON projects(user_id);
```

**2. Testa lokalt med Tilt**

```bash
cd environments/dev && tilt up
# Atlas Operator applicerar automatiskt schemat till dev-databasen
```

**3. Verifiera i pgAdmin**

Öppna `localhost:<port>` (anges av Tilt) och verifiera att:

- Tabellen `projects` finns
- Indexet `idx_projects_user_id` finns
- Constraints är korrekta

**4. Skapa Pull Request**

```bash
git checkout -b feat/add-projects-table
git add environments/base/db/schema.sql
git commit -m "feat: add projects table"
git push -u origin HEAD
```

PR Preview deployas automatiskt med schema-ändringen.

**5. Granska och mergea**

- CI verifierar att schemat är giltigt
- Reviewers granskar schema-ändringen
- Vid merge → Flux applicerar till prod

---

### Application Code + Schema

För kompletta features behöver du ibland ändra både applikationskod **och** schema:

```
┌─────────────────────────────────────────────────────────────┐
│  Feature branch                                            │
├─────────────────────────────────────────────────────────────┤
│                                                              │
│  1. src/go/internal/projects/      ← Go-kod (handlers, etc) │
│                                                              │
│  2. environments/base/db/schema.sql ← Database-schema        │
│                                                              │
│  3. environments/base/go-api-deployment.yaml  ← (ev. env)   │
│                                                              │
└─────────────────────────────────────────────────────────────┘
```

**CI/CD för kod + schema:**

| Steg       | Vad händer                             |
| ---------- | -------------------------------------- |
| Push       | GitHub Actions bygger och pushar image |
| PR Preview | Nytt schema + ny kod i pr-\<NUM\>      |
| Merge      | Schema + kod till prod                 |

---

### Miljö-specifika schema-overrides

Om en miljö behöver avvikande schema (t.ex. extra index för prestanda):

```yaml
# environments/prod/db/kustomization.yaml
apiVersion: kustomize.config.k8s.io/v1beta1
kind: Kustomization

resources:
  - ../../base/db

patches:
  - target:
      kind: AtlasSchema
    patch: |
      # Lägg till prod-specifika index
      # OBS: Detta kan göra dev/pr avvikande från prod
```

**Bästa praxis:**

- Behåll schemat så likt som möjligt mellan miljöer
- Använd `IF NOT EXISTS` / `IF NOT EXISTS ... DROP` för säkra migreringar
- Testa migrationscripts lokalt innan merge
- Vid tveksamhet → börja enkelt, lägg till complexity vid behov
