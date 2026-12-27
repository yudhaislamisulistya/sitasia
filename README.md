<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="apps/web/public/brand/horizontal-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="apps/web/public/brand/horizontal-light.svg" />
    <img alt="Sitasia" src="apps/web/public/brand/horizontal-light.svg" width="320" />
  </picture>

  <p><strong>Open-source, ultra-fast, offline-first scientific reference &amp; citation manager</strong></p>

  <p>
    <a href="https://github.com/yudhaislamisulistya/sitasia/releases/latest"><img alt="Latest Release" src="https://img.shields.io/github/v/release/yudhaislamisulistya/sitasia?label=release&color=0E5A5F" /></a>
    <a href="https://github.com/yudhaislamisulistya/sitasia/releases/latest"><img alt="Platforms" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux%20%7C%20Docker-D94E28" /></a>
    <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-F2B705" /></a>
  </p>

  <p>
    <a href="#panduan-instalasi--penggunaan-per-platform">Instalasi per Platform</a> ·
    <a href="#macos-apple-silicon--intel">macOS (Gatekeeper / Terminal)</a> ·
    <a href="#windows-10--11-x64">Windows</a> ·
    <a href="#linux-x86_64">Linux</a> ·
    <a href="#self-hosted-deployment-docker-compose">Docker Self-Host</a> ·
    <a href="#plugin-menulis--browser-connector">Word / LibreOffice / GDocs</a>
  </p>
</div>

---

**Sitasia** is an open-source, fast, offline-first alternative to Mendeley and Zotero built with a **Rust core (`sitasia-core`)**, **Axum + PostgreSQL self-hosted server**, **Tauri v2 + SQLite FTS5 desktop app**, **Svelte 5** frontend, **Office / Google Docs writing plugins**, and a **Manifest V3 browser connector**.

## Table of Contents

- [Key Features (v0.5.0)](#key-features-v050)
- [Panduan Instalasi & Penggunaan per Platform](#panduan-instalasi--penggunaan-per-platform)
  - [Quick Download Table](#quick-download-table)
  - [macOS (Apple Silicon & Intel)](#macos-apple-silicon--intel)
  - [Windows (10 / 11 x64)](#windows-10--11-x64)
  - [Linux (x86_64)](#linux-x86_64)
  - [Self-Hosted Deployment (Docker Compose)](#self-hosted-deployment-docker-compose)
- [Plugin Menulis & Browser Connector](#plugin-menulis--browser-connector)
  - [Microsoft Word (`Sitasia Cite`)](#microsoft-word-sitasia-cite)
  - [LibreOffice Writer](#libreoffice-writer)
  - [Google Docs](#google-docs)
  - [Browser Connector (Chrome, Edge, Firefox)](#browser-connector-chrome-edge-firefox)
- [AI Assistant & Desktop ↔ Server Sync](#ai-assistant--desktop--server-sync)
- [Monorepo Structure](#monorepo-structure)
- [Build from Source (Tauri v2)](#build-from-source-tauri-v2)
- [Verification & 10,000-Item Benchmarks](#verification--10000-item-benchmarks)
- [Additional Guides](#additional-guides)

---

## Key Features (v0.5.0)

### Reference Management & Fault-Tolerant Import/Export
- **Magic Wand Lookup**: Add references instantly by **DOI**, **arXiv ID**, **ISBN**, or **PMID** (Crossref, arXiv, OpenLibrary, PubMed).
- **Fault-Tolerant BibTeX, RIS, CSL-JSON & EndNote XML**: Imports large **2,000+ entry Mendeley / Zotero exports** seamlessly—auto-disambiguates duplicate keys, generates keys for `@article{,`, and recovers entries with unmatched `{}` braces or truncated EOF lines.
- **Drag-and-Drop PDF Auto-Metadata**: Extracts full text, SHA-256 hash, XMP metadata, link-annotation DOIs, and first-page heuristics directly on drop.
- **Resilient Open Access PDF Downloader**: Resolves legal OA PDFs via arXiv, OpenAlex, and Unpaywall—handles incomplete campus **OJS (`*.ac.id`)** TLS chains and `citation_pdf_url` HTML landing pages cleanly, verifies `%PDF-` magic bytes, and provides **Save PDF** to Downloads with desktop notifications.
- **Library Organization & Quality Checks**: Unlimited nested collections, smart collections (saved rule filters), colored tags, favorites, read/unread status, Trash (restore / delete forever / empty trash), **Personal & Group Workspaces**, duplicate detector & merger, citation completeness advisor, and Crossref/OpenAlex **retraction alerts**.

### Built-in Multi-Tab PDF Reader, Notebook & Ask AI
- **Multi-Tab PDF Reader (`pdfjs-dist`)**: 5-color highlights, pinned sticky notes, area snapshots, Markdown annotation export, and toolbar **Save PDF** button.
- **3-Tab Side Panel**:
  - **Marks**: Jump-to-page highlight list, color filters, and inline comments.
  - **Notebook**: Paper-linked and standalone Markdown + **KaTeX** notes with Edit/Preview toggle and clickable `[[Page N]]` page jumps.
  - **Ask AI**: Grounded document Q&A with clickable cited page chips (`p. N`), *Save to Notebook*, and one-click *Structured Summary* (activated when an AI provider is configured in Settings; cloud providers are guarded offline while local Ollama stays usable).

### Research Discovery & Analytics
- **Paper Discovery**: Paginated multi-source search (OpenAlex, Semantic Scholar, arXiv, Crossref) with per-page local caching and Semantic Scholar HTTP 429 cooldown handling.
- **My Publications**: Claim and import author profiles via **OpenAlex**, **ORCID**, or **SINTA**.
- **VOSviewer-Inspired Citation Graph**: Interactive OpenAlex citation network with inter-node `cites`, `co_cited`, `shared_author`, and `shared_topic` links, deterministic force-directed layout, pan/zoom/node drag, **Clusters / Year Overlay / Relation** color modes, hover spotlight, node search, journal metrics, and *Expand from this paper*.
- **SLR Matrix & PRISMA 2020**: Screening table (`include` / `exclude` / `maybe`), QA criteria scoring, custom columns, AI field extraction, charts, and **PRISMA 2020 SVG** export.

### Citations, Themes & Performance
- **83+ Built-in CSL 1.0.2 Styles (`hayagriva`)**: Includes APA 7th, IEEE, Vancouver, Chicago, Harvard, MLA, Indonesian presets (`dkk.` Author-Date & SINTA IEEE), plus custom `.csl` uploads.
- **Quick Copy & Exports**: `Cmd/Ctrl + Shift + C` Quick Copy, atomic **Auto-Export `.bib`** for LaTeX/Overleaf, and **Obsidian Vault** Markdown export.
- **Fast & Accessible UI**: Svelte 5 (Runes) + Tailwind CSS v4 + `@tanstack/svelte-virtual` tuned for 10,000+ references, Light/Dark mode + **6 Sitasia V4 color themes**, **Bahasa Indonesia & English** UI, live **Online/Offline** indicator, and real-time GitHub Releases **Check for Updates** (external links open directly in your OS browser).

---

## Panduan Instalasi & Penggunaan per Platform

### Quick Download Table

Unduh installer terbaru di **[GitHub Releases (Latest)](https://github.com/yudhaislamisulistya/sitasia/releases/latest)**:

| Platform | Arsitektur | File Installer | Catatan |
| :--- | :--- | :--- | :--- |
| **macOS** | Apple Silicon (M1–M4) | `Sitasia_0.5.0_aarch64.dmg` | Jalankan `xattr -cr` / *Open Anyway* saat buka pertama |
| **macOS** | Intel (x86_64) | `Sitasia_0.5.0_x64.dmg` | Jalankan `xattr -cr` / *Open Anyway* saat buka pertama |
| **Windows** | Windows 10 / 11 (x64) | `Sitasia_0.5.0_x64-setup.exe` | **Direkomendasikan** (NSIS installer) |
| **Windows** | Windows 10 / 11 (x64) | `Sitasia_0.5.0_x64_en-US.msi` | Alternatif MSI untuk deployment kampus/kantor |
| **Linux** | Debian / Ubuntu (x86_64) | `Sitasia_0.5.0_amd64.deb` | Integrasi menu aplikasi otomatis |
| **Linux** | Distro lain (x86_64) | `Sitasia_0.5.0_amd64.AppImage` | Portable, cukup `chmod +x` |
| **Word Add-in** | Windows / macOS / Web | `sitasia-word-manifest.xml` | Opsional (juga tersedia 1-Click di dalam aplikasi) |
| **LibreOffice** | Cross-platform | `sitasia-writer.oxt` | Opsional (juga tersedia 1-Click di dalam aplikasi) |

> **Catatan keamanan open-source:** Installer desktop Sitasia saat ini dirilis secara *open-source* tanpa sertifikat berbayar Apple Developer ID / Microsoft Authenticode. Karena itu, **macOS Gatekeeper** dan **Windows SmartScreen** akan menampilkan peringatan saat aplikasi pertama kali dijalankan. Ikuti langkah aman di bawah ini untuk membukanya.

---

### macOS (Apple Silicon & Intel)

1. **Pilih file `.dmg` yang sesuai dengan Mac Anda** (cek di menu Apple → **About This Mac / Mengenai Mac Ini**):
   - Chip **Apple M1 / M2 / M3 / M4** → unduh **`Sitasia_0.5.0_aarch64.dmg`**.
   - Prosesor **Intel** → unduh **`Sitasia_0.5.0_x64.dmg`**.
2. Buka file `.dmg`, lalu **seret (drag) `Sitasia.app` ke folder `Applications`**.
3. **Eject** disk image `.dmg` setelah selesai menyalin.

#### Mengapa macOS Menolak Membuka Sitasia Pertama Kali?
Karena Sitasia belum di-*notarize* dengan akun Apple Developer berbayar, macOS akan memberi tanda karantina (`com.apple.quarantine`) pada file unduhan. Gejalanya bisa berupa:
- Pesan *"Sitasia is damaged and can't be opened. You should move it to the Trash."* / *"Sitasia rusak dan tidak dapat dibuka."*
- Pesan *"Apple could not verify Sitasia is free of malware."*
- Aplikasi sempat terbuka sekejap lalu langsung tertutup sendiri.

Gunakan **salah satu** dari dua cara resmi di bawah ini (cukup dilakukan **sekali** setelah instalasi):

#### Cara 1 — Terminal (Paling Cepat & Direkomendasikan)
Buka **Terminal** (`Cmd + Space` → ketik `Terminal` → Enter), lalu jalankan:

```bash
xattr -cr /Applications/Sitasia.app
```

Setelah perintah selesai tanpa error, buka **Sitasia** dari Launchpad atau `/Applications/Sitasia.app`.

Jika pada **macOS Sonoma / Sequoia** aplikasi masih diblokir atau langsung tertutup setelah `xattr -cr`, lakukan *ad-hoc re-sign* lokal:

```bash
codesign --force --deep --sign - /Applications/Sitasia.app
```

Lalu jalankan kembali **Sitasia**.

#### Cara 2 — Melalui Pengaturan Sistem (Privacy & Security / Privasi & Keamanan)
Jika Anda lebih nyaman tanpa Terminal:
1. Coba buka **Sitasia** sekali dari folder **Applications** (muncul peringatan keamanan → klik **Done** atau **OK**, **jangan** klik *Move to Trash*).
2. Buka **System Settings** (**Pengaturan Sistem**).
3. Masuk ke menu **Privacy & Security** (**Privasi & Keamanan**).
4. Gulir ke bagian **Security** (**Keamanan**) — Anda akan melihat keterangan bahwa *"Sitasia was blocked to protect your Mac"*.
5. Klik tombol **Open Anyway** (**Tetap Buka**).
6. Masukkan password Mac atau gunakan Touch ID untuk mengonfirmasi, lalu klik **Open** (**Buka**).

#### Tips & Lokasi Data macOS
- **Cek log jika aplikasi gagal terbuka**:
  ```bash
  /Applications/Sitasia.app/Contents/MacOS/sitasia-desktop
  ```
- **Lokasi database SQLite & file PDF lokal**:
  `~/Library/Application Support/org.sitasia.desktop`
- **Menggunakan link eksternal** (misalnya tombol *Download* update, DOI, atau OpenAlex): otomatis terbuka di browser default macOS.

---

### Windows (10 / 11 x64)

1. Unduh **`Sitasia_0.5.0_x64-setup.exe`** (direkomendasikan) atau **`Sitasia_0.5.0_x64_en-US.msi`**.
2. Jalankan file installer.
3. **Jika muncul peringatan Windows Defender SmartScreen** (*"Windows protected your PC"* / *"Microsoft Defender SmartScreen prevented an unrecognized app from starting"*):
   - Klik tautan **More info** (**Info selengkapnya**).
   - Klik tombol **Run anyway** (**Tetap jalankan**).
4. Ikuti wizard instalasi sampai selesai, lalu buka **Sitasia** dari Start Menu atau shortcut Desktop.

#### Catatan Penting Windows
- **Microsoft Edge WebView2 Runtime**: Sudah terpasang bawaan di Windows 11 dan Windows 10 terbaru. Jika muncul pesan WebView2 tidak ditemukan pada Windows 10 lama, unduh *Evergreen Bootstrapper* dari situs resmi Microsoft WebView2.
- **Tautan eksternal**: Klik link DOI, OpenAlex, atau tombol *Download* di *Check for Updates* akan langsung membuka browser default Windows.
- **Lokasi database SQLite & file PDF lokal**:
  `%APPDATA%\org.sitasia.desktop`

---

### Linux (x86_64)

#### Opsi A — Debian / Ubuntu (`.deb`, Direkomendasikan)
```bash
sudo apt install ./Sitasia_0.5.0_amd64.deb
```
Jalankan dari menu aplikasi atau perintah `sitasia-desktop`.

#### Opsi B — AppImage (Portable untuk Distro Lain)
```bash
chmod +x Sitasia_0.5.0_amd64.AppImage
./Sitasia_0.5.0_amd64.AppImage
```

#### Troubleshooting Linux
- **Error FUSE pada Ubuntu 22.04 / 24.04 saat menjalankan AppImage**:
  ```bash
  sudo apt install -y libfuse2t64   # Ubuntu 24.04 (gunakan libfuse2 untuk 22.04)
  ```
  Atau jalankan tanpa FUSE:
  ```bash
  ./Sitasia_0.5.0_amd64.AppImage --appimage-extract-and-run
  ```
- **Layar blank/berkedip pada Wayland atau GPU NVIDIA (WebKitGTK)**:
  ```bash
  WEBKIT_DISABLE_DMABUF_RENDERER=1 ./Sitasia_0.5.0_amd64.AppImage
  ```
- **Lokasi database SQLite & file PDF lokal**:
  `~/.local/share/org.sitasia.desktop`

---

### Self-Hosted Deployment (Docker Compose)

1. Salin `.env.example` ke `.env` dan isi secret produksi yang kuat:

   ```bash
   cp .env.example .env
   ```

   Konfigurasi penting di `.env`:
   - `POSTGRES_PASSWORD`: password database unik dan kuat (samakan dengan `DATABASE_URL`).
   - `JWT_SECRET`: random secret minimal 32 byte (contoh: `openssl rand -base64 48`).
   - `ALLOW_REGISTRATION`: ubah ke `false` setelah seluruh akun selesai dibuat.
   - `CORS_ALLOWED_ORIGINS`: kosongkan untuk strict same-origin, atau isi daftar origin dipisahkan koma (misalnya `https://sitasia.kampus.ac.id`).
   - `TRUST_PROXY_HEADERS`: biarkan `false` jika diakses langsung; set `true` hanya di belakang reverse proxy tepercaya (Caddy, Nginx, Traefik) yang menimpa `X-Forwarded-For`.

2. Jalankan stack:

   ```bash
   docker compose up -d
   ```

   Web app dan REST API aktif di `http://localhost:8080` (health check: `GET /api/v1/health`).

3. Profile opsional Compose:

   - **Object storage S3-compatible (MinIO)**: set `STORAGE_BACKEND=s3` di `.env`, lalu:
     ```bash
     docker compose --profile s3 up -d
     ```
   - **GROBID PDF header extraction** (butuh RAM tambahan): set `GROBID_URL=http://grobid:8070` di `.env`, lalu:
     ```bash
     docker compose --profile grobid up -d
     ```

#### Backup & Restore

```bash
# Backup PostgreSQL
docker compose exec -T postgres pg_dump -U sitasia sitasia > sitasia-backup.sql

# Backup volume blob PDF lokal
docker run --rm -v sitasia_sitasia_blobs:/data:ro -v "$PWD":/backup alpine \
  tar czf /backup/sitasia-blobs.tar.gz -C /data .

# Restore PostgreSQL
docker compose exec -T postgres psql -U sitasia -d sitasia < sitasia-backup.sql
```

---

## Plugin Menulis & Browser Connector

Sitasia menghost sendiri task pane Word Add-in dan file `.oxt` LibreOffice langsung dari **Sitasia Desktop** (`http://127.0.0.1:23119`) maupun **Sitasia Self-Hosted Server**—tidak perlu menjalankan web server manual.

### Microsoft Word (`Sitasia Cite`)
1. Buka **Sitasia** → **Settings → Plugins**.
2. Pada bagian **Microsoft Word Add-in**:
   - **macOS (1-Click)**: klik **Install Word Add-in** — file `sitasia-word-manifest.xml` langsung disalin ke `~/Library/Containers/com.microsoft.Word/Data/Documents/wef/`. Restart Word lalu buka tab **Home / Insert → Add-ins → Sitasia Cite**.
   - **Windows**: klik **Install Word Add-in** atau **Download `manifest.xml`**, lalu bagikan/tambahkan folder tersebut melalui **Word → Options → Trust Center → Trust Center Settings → Trusted Add-in Catalogs** (centang *Show in Menu*), atau gunakan **Word on the Web** → **Insert → Add-ins → Upload My Add-in**.
3. Di dalam panel **Sitasia Cite**:
   - Pilih mode **Sitasia Desktop (Local Bridge)** atau **Sitasia Self-Hosted Server** (masukkan URL HTTPS server + API key `sit_...`).
   - Sitasi dimasukkan sebagai **kotak bidang (bounding box) berwarna teal `#0E5A5F`** yang mudah diklik: klik area sitasi di dokumen Word untuk otomatis menandai referensi terkait di panel.
   - Mendukung **multi-paper citation** dalam satu kurung, badge **`Cited #N` / `Uncited`** otomatis, **Update References** *in-place*, **Citation Settings** (83+ gaya CSL), serta penyimpanan state tanpa batas ukuran di `Office.context.document.settings` (ikut tersimpan di dalam file `.docx`).
   - Saat Sitasia Desktop diperbarui ke versi baru, manifest Word yang sudah terpasang akan diperbarui otomatis.

Lihat detail tambahan di [`extensions/word-addin/README.md`](extensions/word-addin/README.md).

### LibreOffice Writer
1. Buka **Settings → Plugins → Install LibreOffice Extension** (1-click otomatis bila `unopkg` terdeteksi), **atau**
2. Unduh `sitasia-writer.oxt` dari halaman rilis / tombol download, lalu pasang lewat **LibreOffice Writer → Tools → Extension Manager → Add…**.
3. Restart LibreOffice Writer; toolbar **Sitasia** akan terhubung ke Local Bridge (`127.0.0.1:23119`).

### Google Docs
1. Buka **Settings → Plugins → Google Docs**.
2. Salin kode Apps Script (`appsscript.json`, `Code.gs`, dan `Sidebar.html`) ke **Google Docs → Extensions → Apps Script**, simpan, lalu refresh dokumen Anda.
3. Hubungkan ke URL HTTPS **Sitasia Self-Hosted Server** beserta API key `sit_...`.

### Browser Connector (Chrome, Edge, Firefox)
Ekstensi Manifest V3 ini mendukung ekstraksi metadata dari Highwire `citation_*`, Dublin Core `DC.*`, JSON-LD (`ScholarlyArticle`), Google Scholar, IEEE Xplore, ScienceDirect, Springer, Nature, ACM DL, arXiv, PubMed, Garuda/SINTA, dan jurnal OJS.

Build ekstensi terlebih dahulu:

```bash
pnpm install
pnpm build:extension
pnpm test:extension
```

- **Chrome / Edge**: buka `chrome://extensions` (atau `edge://extensions`), aktifkan **Developer mode**, klik **Load unpacked**, lalu pilih `extensions/browser-connector/dist/chrome`.
- **Firefox**: buka `about:debugging#/runtime/this-firefox`, klik **Load Temporary Add-on…**, lalu pilih `extensions/browser-connector/dist/firefox/manifest.json`.
- Klik ikon ekstensi → **Settings** untuk memilih **Desktop Bridge** (`http://127.0.0.1:23119`) atau **Self-Hosted Server** (URL + API key `sit_...`).

---

## AI Assistant & Desktop ↔ Server Sync

### AI Assistant (Ask AI, Structured Summary & Semantic Search)
Buka **Settings → AI Assistant** untuk mengaktifkan fitur **Ask AI** (baik di panel Inspector maupun tab **Ask AI** di dalam PDF Reader):
- **Ollama Lokal (Offline-Friendly)**: contoh URL `http://127.0.0.1:11434`, model `llama3.2` / `qwen2.5`, embedding `nomic-embed-text`. Tetap berfungsi 100% saat offline.
- **OpenAI-Compatible**: masukkan base URL HTTPS (OpenAI, Groq, OpenRouter, vLLM, dsb.), API key, dan nama model.
- **Google Gemini**: masukkan API key Gemini dan nama model.
- **Custom Provider**: atur nama provider, base URL, chat/embeddings path, dan custom API key header.

### Sinkronisasi Offline-First (Desktop ↔ Self-Hosted Server)
1. Di **Sitasia Web / Server**, buka **Settings → API Keys** dan buat API key (`sit_...`).
2. Di **Sitasia Desktop**, buka **Settings → Desktop & Sync**, masukkan URL server dan API key tersebut.
3. Klik **Sync Now** (selanjutnya Sitasia Desktop melakukan delta sync otomatis di latar belakang setiap 5 menit).
4. PDF menggunakan deduplikasi berbasis hash **SHA-256** sehingga file yang sudah ada di server tidak diunggah ulang.

---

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
│   ├── sitasia-core/               # Shared models, parsers, lookup, CSL, AI, plugins, PDF, dedup
│   └── sitasia-sync/               # Delta sync protocol & conflict resolution (LWW + merge)
├── apps/
│   ├── server/                     # Axum server + PostgreSQL migrations + BlobStore + hosted plugins
│   ├── desktop/                    # Tauri v2 app + SQLite FTS5 + watcher + bridge + updater
│   └── web/                        # Shared Svelte 5 frontend (Web & Desktop)
└── extensions/
    ├── browser-connector/          # Manifest V3 Chrome/Edge/Firefox connector
    ├── word-addin/                 # Microsoft Word Add-in (Office.js)
    ├── libreoffice-writer/         # LibreOffice Writer extension (.oxt)
    └── google-docs-addon/          # Google Docs Apps Script add-on
```

---

## Build from Source (Tauri v2)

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
- **Local Bridge (`127.0.0.1:23119`)**: Hosts `/word-addin/*`, `/plugins/sitasia-writer.oxt`, `/ping`, `/workspaces`, `/collections`, `/connector/save`, `/cite/search`, and `/cite/format` for the browser extension and writing plugins.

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

# Frontend check, build, unit tests & 10k virtual list / XSS benchmark
pnpm check:web && pnpm build:web && pnpm --filter @sitasia/web bench
node --test apps/web/tests/*.test.mjs

# Office plugin & Browser connector tests
node --test extensions/word-addin/tests/plugin.test.mjs
pnpm check:extension && pnpm build:extension && pnpm test:extension

# Docker Compose validation
docker compose config --quiet
```

## Additional Guides

- [Migration Guide (Mendeley & Zotero → Sitasia)](docs/MIGRATION.md)
- [Security Architecture & Phase 6 Audit Checklist](docs/SECURITY.md)
- [Microsoft Word Add-in Guide](extensions/word-addin/README.md)
- [License (MIT)](LICENSE)
