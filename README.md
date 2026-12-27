# Sitasia

An open-source, fast, offline-first scientific reference and citation manager built with a **Rust core**, **Axum self-hosted server**, **Tauri v2 desktop app**, **Svelte 5** frontend, and **Manifest V3 browser connector**.

## Key Features

- **Shared Rust Core (`sitasia-core`)** — CSL 1.0.2 domain models, BibTeX / RIS / CSL-JSON parsers & exporters, Crossref (DOI) / arXiv / OpenLibrary (ISBN) / PubMed lookup, native CSL citation rendering via `hayagriva` (APA 7th, IEEE, Vancouver, Chicago, Harvard, MLA + custom `.csl`), PDF text extraction & SHA-256 hashing (`lopdf`), and fuzzy duplicate detection/merging.
- **Self-Hosted Web Server (`apps/server`)** — High-speed Axum REST API (`/api/v1`) backed by PostgreSQL 16 (`tsvector` + GIN full-text search), Argon2id password hashing, HS256 JWT rotation, `sit_*` API keys, workspace RBAC (`owner` / `editor` / `viewer`), delta sync, and content-addressed `BlobStore` (local disk or S3/MinIO) with HTTP byte-range streaming.
- **Offline-First Desktop App (`apps/desktop`)** — Tauri v2 shell with local SQLite + FTS5 search, SHA-256 blob deduplication, **Watch Folder** PDF auto-import, atomic **Auto-Export `.bib`** for LaTeX/Overleaf, **Local Bridge (`127.0.0.1:23119`)** for Browser Connector / Word / LibreOffice, and two-way delta sync (`sitasia-sync`).
- **Fast Shared UI (`apps/web`)** — Svelte 5 (Runes) + TypeScript + Tailwind CSS v4 + `@tanstack/svelte-virtual`, command palette (`Cmd/Ctrl+K`), built-in multi-tab PDF reader (`pdfjs-dist`) with multi-color highlights & Markdown annotation export, and Markdown + KaTeX notes with XSS sanitization.
- **Browser Connector (`extensions/browser-connector`)** — Manifest V3 extension for Chrome, Edge, and Firefox supporting Highwire `citation_*`, Dublin Core `DC.*`, JSON-LD (`@graph` / `ScholarlyArticle`), Google Scholar, IEEE Xplore, ScienceDirect, Springer, Nature, ACM DL, arXiv, PubMed, Garuda/SINTA, and OJS journals.

## Monorepo Structure

```text
sitasia/
├── Cargo.toml                      # Rust workspace root (MSRV 1.85)
├── pnpm-workspace.yaml             # pnpm workspace root
├── Dockerfile                      # Multi-stage Vite + Axum container
├── docker-compose.yml              # Self-hosted stack (+ optional s3 & grobid profiles)
├── .env.example                    # Server environment variable template
├── .github/workflows/release.yml   # Cross-platform desktop + multi-arch Docker CI
├── docs/
│   ├── MIGRATION.md                # Migrating from Mendeley & Zotero
│   └── SECURITY.md                 # Security architecture & audit checklist
├── crates/
│   ├── sitasia-core/               # Shared models, parsers, lookup, CSL, PDF, dedup
│   └── sitasia-sync/               # Delta sync protocol & conflict resolution (LWW + merge)
├── apps/
│   ├── server/                     # Axum server + PostgreSQL migrations + BlobStore
│   ├── desktop/                    # Tauri v2 app + SQLite FTS5 + watcher + bridge
│   └── web/                        # Shared Svelte 5 frontend (Web & Desktop)
└── extensions/
    └── browser-connector/          # Manifest V3 Chrome/Edge/Firefox connector
```

---

## Self-Hosted Deployment (Docker Compose)

1. Copy `.env.example` to `.env` and set strong production secrets:

   ```bash
   cp .env.example .env
   ```

   Required production overrides in `.env`:
   - `POSTGRES_PASSWORD`: strong unique database password (update `DATABASE_URL` to match).
   - `JWT_SECRET`: random secret of at least 32 bytes (e.g. `openssl rand -base64 48`).
   - `ALLOW_REGISTRATION`: set to `false` after creating your accounts on a private instance.
   - `CORS_ALLOWED_ORIGINS`: leave empty for strict same-origin hosting, or specify exact comma-separated origins (e.g. `https://sitasia.example.com`).
   - `TRUST_PROXY_HEADERS`: keep `false` when exposed directly; set to `true` only behind a trusted reverse proxy (Caddy, Nginx, Traefik) that overwrites `X-Forwarded-For`.

2. Start the stack:

   ```bash
   docker compose up -d
   ```

   The web app and REST API are served at `http://localhost:8080` (health check: `GET /api/v1/health`).

3. Optional Compose profiles:

   - **S3-compatible object storage (MinIO)**: set `STORAGE_BACKEND=s3` in `.env`, then run:
     ```bash
     docker compose --profile s3 up -d
     ```
   - **GROBID PDF header extraction** (requires extra RAM): set `GROBID_URL=http://grobid:8070` in `.env`, then run:
     ```bash
     docker compose --profile grobid up -d
     ```

### Backup & Restore

```bash
# Backup PostgreSQL
docker compose exec -T postgres pg_dump -U sitasia sitasia > sitasia-backup.sql

# Backup local PDF blobs volume
docker run --rm -v sitasia_sitasia_blobs:/data:ro -v "$PWD":/backup alpine \
  tar czf /backup/sitasia-blobs.tar.gz -C /data .

# Restore PostgreSQL
docker compose exec -T postgres psql -U sitasia -d sitasia < sitasia-backup.sql
```

---

## Desktop App Build & Development (Tauri v2)

### Prerequisites

- Rust `1.85+`, Node.js `20+`, `pnpm` (`corepack enable`).
- **Linux (Debian/Ubuntu)**:
  ```bash
  sudo apt-get install -y pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev
  ```
- **macOS**: Xcode Command Line Tools (`xcode-select --install`).
- **Windows**: Visual Studio C++ Build Tools and WebView2 runtime.

### Running & Bundling

```bash
pnpm install

# Launch desktop app in dev mode
pnpm dev:desktop

# Build native installer (.AppImage/.deb, .dmg, or .msi/.exe)
pnpm --filter @sitasia/desktop tauri build
```

Automated release builds for Windows, macOS (Apple Silicon + Intel), Linux, and multi-arch Docker images (`linux/amd64`, `linux/arm64`) are defined in [`.github/workflows/release.yml`](.github/workflows/release.yml).

### Desktop Automation Features

- **Watch Folder**: Automatically imports PDFs dropped into a configured folder, skipping duplicates via SHA-256 hash checks and rejecting files exceeding 100 MiB.
- **Auto-Export `.bib`**: Atomically updates a local `.bib` file whenever references change for seamless LaTeX / Overleaf compilation.
- **Local Bridge (`127.0.0.1:23119`)**: Exposes `/ping`, `/workspaces`, `/collections`, `/connector/save`, `/cite/search`, and `/cite/format` to the browser extension and writing plugins.

---

## Browser Connector Setup (Manifest V3)

Build the extension bundles:

```bash
pnpm install
pnpm build:extension
pnpm test:extension
```

- **Chrome / Edge**: Open `chrome://extensions` (or `edge://extensions`), enable **Developer mode**, click **Load unpacked**, and select `extensions/browser-connector/dist/chrome`.
- **Firefox**: Open `about:debugging#/runtime/this-firefox`, click **Load Temporary Add-on…**, and select `extensions/browser-connector/dist/firefox/manifest.json`.
- Click the extension icon → **Settings** to choose between **Desktop Bridge** (`http://127.0.0.1:23119`) and **Self-Hosted Server** (URL + `sit_*` API key created in Sitasia Server).

---

## Verification & 10,000-Item Benchmarks

Measured locally on Linux x86_64 (Rust debug profile, PostgreSQL 16 Alpine container, Node.js v20.19.2):

| Workload (10,000 items) | Metric | Result | Target |
| :--- | :--- | :--- | :--- |
| PostgreSQL 16 GIN search (`apps/server`) | avg / p95 latency | **7.60 ms / 22.51 ms** | `< 50 ms` |
| SQLite FTS5 search (`apps/desktop`) | avg / p95 latency | **8.17 ms / 30.06 ms** | `< 50 ms` |
| Sort 10,000 items (`apps/web` store logic) | `year` / `author` / `updated` / `title` | **1.06 / 2.72 / 3.40 / 7.70 ms** | `< 50 ms` |
| Virtual list (`@tanstack/virtual-core`, 100 frames) | max rendered rows / avg frame | **27 rows / 0.025 ms** (max `0.277 ms`) | `<= 40 rows`, `< 16.6 ms` |

### Running Checks & Benchmarks

```bash
# Rust workspace checks & tests
RUSTFLAGS="-D warnings" cargo check --workspace --all-targets
cargo test -p sitasia-core -p sitasia-sync
cargo test -p sitasia-desktop -- --nocapture
cargo test -p sitasia-server --test unit_tests

# PostgreSQL integration & 10k GIN benchmark (set TEST_DATABASE_URL)
TEST_DATABASE_URL=postgres://sitasia:sitasia@127.0.0.1:5432/sitasia \
  cargo test -p sitasia-server --test api_tests
TEST_DATABASE_URL=postgres://sitasia:sitasia@127.0.0.1:5432/sitasia \
  cargo test -p sitasia-server --test perf_tests -- --nocapture

# Frontend check, build & 10k virtual list / XSS benchmark
pnpm check:web && pnpm build:web && pnpm --filter @sitasia/web bench

# Browser connector check, build & tests
pnpm check:extension && pnpm build:extension && pnpm test:extension

# Docker Compose validation
docker compose config --quiet
```

## Additional Guides

- [Migration Guide (Mendeley & Zotero → Sitasia)](docs/MIGRATION.md)
- [Security Architecture & Phase 6 Audit Checklist](docs/SECURITY.md)
- [License](LICENSE)
