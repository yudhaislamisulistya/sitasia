<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="apps/web/public/brand/horizontal-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="apps/web/public/brand/horizontal-light.svg" />
    <img alt="Sitasia" src="apps/web/public/brand/horizontal-light.svg" width="320" />
  </picture>

  <p><strong>Open-source, fast, offline-first reference and citation manager</strong></p>

  <p><strong>English</strong> · <a href="README.id.md">Bahasa Indonesia</a></p>

  <p>
    <a href="https://github.com/yudhaislamisulistya/sitasia/releases/latest"><img alt="Latest Release" src="https://img.shields.io/github/v/release/yudhaislamisulistya/sitasia?label=release&color=0E5A5F" /></a>
    <a href="https://github.com/yudhaislamisulistya/sitasia/releases/latest"><img alt="Platforms" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux%20%7C%20Docker-D94E28" /></a>
    <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-F2B705" /></a>
  </p>

  <p>
    <a href="#feature-tour">Feature Tour</a> ·
    <a href="#macos-apple-silicon--intel">macOS</a> ·
    <a href="#windows-10--11-x64">Windows</a> ·
    <a href="#linux-x86_64">Linux</a> ·
    <a href="#self-hosted-server-docker-compose">Docker</a> ·
    <a href="#writing-plugins--browser-connector">Word / LibreOffice / Google Docs</a>
  </p>
</div>

![Sitasia library with collections, tags, smart collections and the details panel](docs/images/features/library.webp)

**Sitasia** is an open-source alternative to Mendeley and Zotero. It stores your references, PDFs, highlights and notes on your own computer, works without an internet connection, and can also run as a self-hosted server for a lab or campus.

It is built with a Rust core (`sitasia-core`), a Tauri v2 + SQLite FTS5 desktop app, an Axum + PostgreSQL server, a shared Svelte 5 frontend, plugins for Word, LibreOffice and Google Docs, and a Manifest V3 browser connector.

## Table of Contents

- [Feature Tour](#feature-tour)
  - [Organize your library](#organize-your-library)
  - [Add and import references](#add-and-import-references)
  - [Read, highlight and take notes](#read-highlight-and-take-notes)
  - [Cite in any style](#cite-in-any-style)
  - [Discover papers and map citations](#discover-papers-and-map-citations)
  - [Systematic literature reviews](#systematic-literature-reviews)
  - [Themes, language and AI](#themes-language-and-ai)
- [Installation](#installation)
  - [Downloads](#downloads)
  - [macOS (Apple Silicon & Intel)](#macos-apple-silicon--intel)
  - [Windows (10 / 11 x64)](#windows-10--11-x64)
  - [Linux (x86_64)](#linux-x86_64)
  - [Self-Hosted Server (Docker Compose)](#self-hosted-server-docker-compose)
- [Writing Plugins & Browser Connector](#writing-plugins--browser-connector)
  - [Microsoft Word](#microsoft-word)
  - [LibreOffice Writer](#libreoffice-writer)
  - [Google Docs](#google-docs)
  - [Browser Connector (Chrome, Edge, Firefox)](#browser-connector-chrome-edge-firefox)
- [AI Assistant & Desktop Sync](#ai-assistant--desktop-sync)
- [Monorepo Structure](#monorepo-structure)
- [Build from Source](#build-from-source)
- [Checks & Benchmarks](#checks--benchmarks)
- [More Guides](#more-guides)
- [License & Image Credits](#license--image-credits)

---

## Feature Tour

### Organize your library

- Unlimited nested **collections**, colored **tags** you can rename and recolor in place, favorites, and read/unread status.
- **Smart collections**: saved filters that update themselves, with suggestions based on what is already in your library.
- **Personal and group workspaces**, with a quick switcher.
- **Duplicate detection** with one-click **Merge All**, a citation completeness check, and **retraction alerts** from Crossref and OpenAlex.
- **Trash** with restore, delete forever and empty trash.
- A virtualized list tuned for 10,000+ references. The details panel can be hidden when you need the space.

Press `Cmd/Ctrl + K` to reach every action from the keyboard:

![Command palette listing actions and references](docs/images/features/palette.webp)

### Add and import references

Paste a **DOI**, **arXiv ID**, **ISBN** or **PMID** and Sitasia fills in the metadata from Crossref, arXiv, OpenLibrary or PubMed.

![Looking up a paper by DOI](docs/images/features/magic-wand.webp)

Moving from another tool? Import **BibTeX, RIS, CSL-JSON or EndNote XML**. Large exports (2,000+ entries) show progress with an ETA. The importer separates duplicate keys, generates missing ones, and recovers entries with unbalanced braces or a truncated ending.

![Import and export dialog](docs/images/features/import-export.webp)

- **Drop a PDF** onto the list to extract its text and detect its DOI, XMP metadata and first-page details.
- **Find open-access PDFs** through arXiv, OpenAlex and Unpaywall, including campus OJS sites (`*.ac.id`) with incomplete TLS chains.

### Read, highlight and take notes

Open several PDFs in tabs. Highlight in five colors, pin sticky notes, capture areas of a page, and export everything as Markdown.

![PDF reader with colored highlights, a sticky note and the marks list](docs/images/features/pdf-reader.webp)

The **Notebook** tab keeps Markdown and **KaTeX** notes next to the paper. Write `[[Page 4]]` to create a link that jumps to that page.

![Notebook tab with a rendered equation and page links](docs/images/features/notebook.webp)

### Cite in any style

Select papers and get in-text citations and a bibliography straight away.

![Citation formatter with APA in-text citations and bibliography](docs/images/features/cite.webp)

- **87 built-in styles**, including APA 7th, IEEE, Vancouver, Chicago, Harvard, MLA, two Indonesian presets (author-date with `dkk.`, and numeric for SINTA journals) and two LaTeX outputs. You can also upload your own `.csl` file.
- **Quick Copy** with `Cmd/Ctrl + Shift + C`.
- **LaTeX**: copy `\cite{}`, `\parencite{}` or `\textcite{}`, export `.bib` and `.tex`, or let the desktop app keep a `.bib` file up to date for you.
- **Obsidian / Logseq**: export the library as a Markdown vault.

### Discover papers and map citations

Search **OpenAlex, Semantic Scholar, Crossref and arXiv** together, then add results to your library. Results are cached locally.

![Paper discovery results with citation counts and open-access badges](docs/images/features/discover.webp)

Open the **citation graph** of any paper to see what it cites, what cites it, and which topics cluster around it. Color it by cluster, year or relation, search for a node, or expand from another paper.

![Interactive citation network around one paper](docs/images/features/graph.webp)

**My Publications** imports your own work from **OpenAlex**, **ORCID** or a Google Scholar `.bib` export. You can keep your SINTA author ID in the same profile, but papers are not imported from SINTA.

### Systematic literature reviews

The **SLR Matrix** tracks the screening stage, decision, quality score, method, dataset, metric and gap for every paper. Add your own columns, and export to CSV, LaTeX or Markdown.

![SLR matrix with screening decisions and quality scores](docs/images/features/slr.webp)

The **PRISMA 2020** flow diagram is drawn from your decisions and downloads as SVG.

![PRISMA flow diagram above the SLR matrix](docs/images/features/prisma.webp)

### Themes, language and AI

Choose light or dark mode, one of six color themes, and an **English or Bahasa Indonesia** interface.

| Settings | Dark mode |
| :---: | :---: |
| ![General settings with color themes](docs/images/features/settings.webp) | ![Library in dark mode](docs/images/features/library-dark.webp) |

**Ask AI** answers questions about a paper and cites the pages it used. It is optional, and can run entirely offline with Ollama. See [AI Assistant](#ai-assistant).

Sitasia also shows whether you are online, and **Check for Updates** tells you when a new release is out.

---

## Installation

### Downloads

Get the newest installers from **[GitHub Releases](https://github.com/yudhaislamisulistya/sitasia/releases/latest)**. This guide uses v0.5.2. For a newer release, replace the version number in the file names.

| Platform | Architecture | File | Notes |
| :--- | :--- | :--- | :--- |
| **macOS** | Apple Silicon (M-series) | `Sitasia_0.5.2_aarch64.dmg` | Needs one extra step on first launch |
| **macOS** | Intel (x86_64) | `Sitasia_0.5.2_x64.dmg` | Needs one extra step on first launch |
| **Windows** | Windows 10 / 11 (x64) | `Sitasia_0.5.2_x64-setup.exe` | **Recommended** |
| **Windows** | Windows 10 / 11 (x64) | `Sitasia_0.5.2_x64_en-US.msi` | MSI for managed deployments |
| **Linux** | Debian / Ubuntu (x86_64) | `Sitasia_0.5.2_amd64.deb` | Adds a menu entry |
| **Linux** | Other distributions (x86_64) | `Sitasia_0.5.2_amd64.AppImage` | Portable |
| **Word add-in** | Windows / macOS / Web | `sitasia-word-manifest.xml` | Optional, also available inside the app |
| **LibreOffice** | All platforms | `sitasia-writer.oxt` | Optional, also available inside the app |

> [!NOTE]
> The desktop installers are not signed with a paid Apple Developer ID or Microsoft Authenticode certificate. macOS Gatekeeper and Windows SmartScreen therefore show a warning the first time. Download only from the official releases page, then follow the steps below.

---

### macOS (Apple Silicon & Intel)

Requires macOS 11 or newer.

**1. Download the right `.dmg`.** Open the Apple menu → **About This Mac**:

- Apple M-series chip: `Sitasia_0.5.2_aarch64.dmg`
- Intel processor: `Sitasia_0.5.2_x64.dmg`

**2. Open the `.dmg` and drag Sitasia onto the Applications folder.** Eject the disk image when the copy finishes.

![Illustration: drag Sitasia onto the Applications folder](docs/images/install/macos-drag.webp)

**3. Allow the first launch.** Because the app is not notarized, macOS quarantines it. You may see *"Sitasia is damaged and can't be opened"* or *"Apple could not verify…"*, or the app may close immediately. Use **one** of these methods, once per installation.

#### Option A: Terminal (fastest)

Open **Terminal** (`Cmd + Space`, type `Terminal`, press Enter) and run:

```bash
xattr -cr /Applications/Sitasia.app
```

If the command prints nothing, it worked. Open Sitasia from Launchpad or the Applications folder.

![Illustration: open Terminal, run the xattr command, then open Sitasia](docs/images/install/macos-terminal.webp)

If macOS still blocks the app, or it closes right away, re-sign it locally and open it again:

```bash
codesign --force --deep --sign - /Applications/Sitasia.app
```

#### Option B: System Settings

1. Open **Sitasia** from **Applications**. When the warning appears, click **Done**. Do **not** click *Move to Trash*.
2. Open **System Settings → Privacy & Security** and scroll to **Security**.
3. Next to the message about Sitasia, click **Open Anyway**.
4. Confirm with your password or Touch ID, then click **Open**.

![Illustration: click Done, then Open Anyway in Privacy and Security](docs/images/install/macos-open-anyway.webp)

#### Troubleshooting on macOS

- **See why the app does not open:**
  ```bash
  /Applications/Sitasia.app/Contents/MacOS/sitasia-desktop
  ```
- **Your data** (SQLite database and PDFs): `~/Library/Application Support/org.sitasia.desktop`

---

### Windows (10 / 11 x64)

**1. Download and run `Sitasia_0.5.2_x64-setup.exe`.**

**2. If SmartScreen appears**, click **More info**, then **Run anyway**.

![Illustration: click More info, then Run anyway](docs/images/install/windows-smartscreen.webp)

**3. Follow the setup wizard.** Click **Next**, keep or change the folder, wait for the installation, then click **Finish**. Leave **Run Sitasia** checked to start the app right away.

![The four pages of the Sitasia setup wizard](docs/images/install/windows-wizard.webp)

<sub>Captured from the official v0.5.2 installer running under Wine. Window borders look different on Windows.</sub>

**4. Open Sitasia** from the Start Menu or the desktop shortcut.

#### Troubleshooting on Windows

- **"Failed to install WebView2"**: Sitasia needs the Microsoft Edge WebView2 Runtime. Windows 11 and up-to-date Windows 10 already include it. Otherwise the installer downloads it, so connect to the internet and run the installer again, or install the *Evergreen Bootstrapper* from Microsoft's WebView2 page first.
- **Your data** (SQLite database and PDFs): `%APPDATA%\org.sitasia.desktop`

---

### Linux (x86_64)

#### Option A: Debian / Ubuntu (`.deb`, recommended)

Open a terminal in your download folder and run:

```bash
sudo apt install ./Sitasia_0.5.2_amd64.deb
```

![Installing the .deb package in a terminal](docs/images/install/linux-deb.webp)

The final `N: Download is performed unsandboxed` line is a harmless notice from `apt`. Open **Sitasia** from your application menu, or run `sitasia-desktop`:

![Sitasia running on Linux](docs/images/install/linux-app.webp)

#### Option B: AppImage (other distributions)

```bash
chmod +x Sitasia_0.5.2_amd64.AppImage
./Sitasia_0.5.2_amd64.AppImage
```

If your system has no FUSE, add `--appimage-extract-and-run`:

![Running the AppImage without FUSE](docs/images/install/linux-appimage.webp)

#### Troubleshooting on Linux

- **FUSE error on Ubuntu**: install it, or use `--appimage-extract-and-run` as shown above.
  ```bash
  sudo apt install -y libfuse2t64   # Ubuntu 24.04; use libfuse2 on 22.04
  ```
- **Blank or flickering window** on Wayland or NVIDIA:
  ```bash
  WEBKIT_DISABLE_DMABUF_RENDERER=1 sitasia-desktop
  ```
- **Your data** (SQLite database and PDFs): `~/.local/share/org.sitasia.desktop`

---

### Self-Hosted Server (Docker Compose)

Run the web app and API for yourself, a lab or a campus. You need Docker with the Compose plugin.

**1. Get the code and create your configuration:**

```bash
git clone https://github.com/yudhaislamisulistya/sitasia.git
cd sitasia
cp .env.example .env
```

**2. Edit `.env` and set strong secrets:**

| Variable | What to set |
| :--- | :--- |
| `POSTGRES_PASSWORD` | A unique, strong password. Use the same one in `DATABASE_URL`. |
| `JWT_SECRET` | At least 32 random bytes, for example from `openssl rand -base64 48`. |
| `ALLOW_REGISTRATION` | Set to `false` once everyone has an account. |
| `CORS_ALLOWED_ORIGINS` | Leave empty for same-origin only, or list origins separated by commas. |
| `TRUST_PROXY_HEADERS` | Keep `false`. Set to `true` only behind a trusted reverse proxy that overwrites `X-Forwarded-For`. |
| `SITASIA_PORT` | Port on the host, `8080` by default. Use `127.0.0.1:8080` to accept only local connections, for example behind a reverse proxy. |

**3. Start the stack.** The first run builds the image, which takes several minutes.

```bash
docker compose up -d
```

![Docker Compose starting PostgreSQL and the Sitasia server](docs/images/install/docker-up.webp)

**4. Open `http://localhost:8080` and create your account.** The health check is at `GET /api/v1/health`.

<p align="center"><img alt="Create account form of the self-hosted web app" src="docs/images/install/docker-register.webp" width="520" /></p>

Prebuilt `linux/amd64` and `linux/arm64` images are published at `ghcr.io/yudhaislamisulistya/sitasia`.

#### Optional services

- **S3-compatible storage (MinIO)**: set `STORAGE_BACKEND=s3` in `.env`, then run:
  ```bash
  docker compose --profile s3 up -d
  ```
- **GROBID header extraction** (needs extra memory): set `GROBID_URL=http://grobid:8070` in `.env`, then run:
  ```bash
  docker compose --profile grobid up -d
  ```

#### Backup & restore

Volume names start with the Compose project name, which is `sitasia` when you clone into a folder of that name.

```bash
# Back up PostgreSQL
docker compose exec -T postgres pg_dump -U sitasia sitasia > sitasia-backup.sql

# Back up the local PDF volume
docker run --rm -v sitasia_sitasia_blobs:/data:ro -v "$PWD":/backup alpine \
  tar czf /backup/sitasia-blobs.tar.gz -C /data .

# Restore PostgreSQL
docker compose exec -T postgres psql -U sitasia -d sitasia < sitasia-backup.sql
```

---

## Writing Plugins & Browser Connector

Open **Settings → Plugins** in Sitasia to install or download the plugins. Both the desktop app (`http://127.0.0.1:23119`) and the self-hosted server host them for you.

<p align="center"><img alt="Plugins tab in the desktop app after installing the LibreOffice extension" src="docs/images/plugins/desktop-plugins.webp" width="620" /></p>

To connect a plugin to a **self-hosted server**, first create an API key in the web app under **Settings → API Keys**. The key starts with `sit_`.

<p align="center"><img alt="Creating an API key" src="docs/images/plugins/api-keys.webp" width="620" /></p>

### Microsoft Word

**1. Install the add-in:**

- **macOS**: click **1-Click Install Word Add-in**. It copies the manifest to `~/Library/Containers/com.microsoft.Word/Data/Documents/wef/`. Restart Word, then open **Insert → Add-ins → My Add-ins → Sitasia Cite**.
- **Windows**: download `manifest.xml` into a shared folder. Add that folder in **Word → Options → Trust Center → Trust Center Settings → Trusted Add-in Catalogs**, check **Show in Menu**, and restart Word.
- **Word on the web**: choose **Insert → Add-ins → Upload My Add-in** and select the manifest from your HTTPS server.

**2. Connect.** Click **Connection** in the *Sitasia Cite* panel. Choose **Sitasia Desktop (Local Bridge)**, or **Sitasia Self-Hosted Server** with your URL and API key.

**3. Cite.** Search, select one or more papers, then click **Insert Citation**. Finish with **Insert / Update Bibliography**.

![Sitasia Cite panel: connection settings on the left, library on the right](docs/images/plugins/word-task-pane.webp)

<sub>The task pane, opened in a browser with a demo library.</sub>

- Citations are inserted as clickable teal boxes. Click one to find its reference in the panel.
- **Cited / Uncited** badges show what the document already uses, and **Update References** refreshes everything in place.
- Citation data is stored inside the `.docx` file.
- An installed manifest is refreshed automatically when Sitasia Desktop is updated.

More details: [`extensions/word-addin/README.md`](extensions/word-addin/README.md)

### LibreOffice Writer

**1. Install the extension.** Click **1-Click Install to LibreOffice** in **Settings → Plugins**. If LibreOffice is not detected, download `sitasia-writer.oxt` and add it through **Tools → Extension Manager → Add…**.

**2. Restart Writer.** A **Sitasia** menu appears. Keep Sitasia Desktop running while you write.

![The Sitasia menu in LibreOffice Writer](docs/images/plugins/libreoffice-menu.webp)

**3. Choose Insert Citation…**, search by title, author or DOI, then select your references.

![Selecting a reference in LibreOffice Writer](docs/images/plugins/libreoffice-select.webp)

**4. Choose Insert Bibliography** to add the reference list. Change the style with **Set Citation Style…**.

![In-text citation and reference list in LibreOffice Writer](docs/images/plugins/libreoffice-result.webp)

More details: [`extensions/libreoffice-writer/README.md`](extensions/libreoffice-writer/README.md)

### Google Docs

The Google Docs add-on needs a **self-hosted server** that is reachable over HTTPS.

**1. Copy the three files** from **Settings → Plugins → Google Docs Add-on**.

<p align="center"><img alt="Plugins tab in the web app with the Google Docs copy buttons" src="docs/images/plugins/web-plugins.webp" width="620" /></p>

**2. Add them to your document.** In Google Docs, open **Extensions → Apps Script**:

- Replace the contents of `Code.gs`.
- Add an HTML file named `Sidebar` and paste `Sidebar.html`.
- Under **Project Settings**, enable *Show "appsscript.json" manifest file in editor*, then paste `appsscript.json`.

**3. Save, reload the document, and open Sitasia → Open Sitasia Cite.** Enter your server URL and API key under **Server Settings**, then search and insert citations.

![Google Docs sidebar: server settings on the left, search results on the right](docs/images/plugins/google-docs-sidebar.webp)

<sub>The sidebar, rendered outside Google Docs with a demo library.</sub>

More details: [`extensions/google-docs-addon/README.md`](extensions/google-docs-addon/README.md)

### Browser Connector (Chrome, Edge, Firefox)

Save the paper you are viewing with one click. The connector reads metadata from publisher pages (Highwire, Dublin Core, JSON-LD) and supports Google Scholar, IEEE Xplore, ScienceDirect, Springer, Nature, ACM DL, arXiv, PubMed, Garuda/SINTA and OJS journals.

**1. Build the extension** (needs Node.js 20+ and `pnpm`):

```bash
pnpm install
pnpm build:extension
```

**2. Load it into your browser:**

- **Chrome / Edge**: open `chrome://extensions` or `edge://extensions`, turn on **Developer mode**, click **Load unpacked**, and select `extensions/browser-connector/dist/chrome`.
- **Firefox**: open `about:debugging#/runtime/this-firefox`, click **Load Temporary Add-on…**, and select `extensions/browser-connector/dist/firefox/manifest.json`. Firefox removes it when you restart the browser.

![Sitasia Connector loaded on the Chrome extensions page](docs/images/plugins/connector-load.webp)

**3. Connect it.** Click the Sitasia icon, open **Settings**, and choose **Desktop Bridge**, or **Self-Hosted Server** with your URL and API key.

**4. Open a paper, click the icon, check the details, then click Save to Sitasia.**

![Saving an open-access article with the browser connector](docs/images/plugins/connector-popup.webp)

---

## AI Assistant & Desktop Sync

### AI Assistant

Open **Settings → AI Assistant** to turn on Ask AI, structured summaries, SLR field extraction and semantic search.

![AI assistant settings with a local Ollama server](docs/images/features/ai-settings.webp)

| Provider | What you need |
| :--- | :--- |
| **Ollama (local)** | `http://127.0.0.1:11434`, a model such as `llama3.2` or `qwen2.5`, and `nomic-embed-text` for embeddings. Works offline. |
| **OpenAI-compatible** | Base URL, API key and model name (OpenAI, Groq, OpenRouter, vLLM and others). |
| **Google Gemini** | Gemini API key and model name. |
| **Custom** | Provider name, base URL, chat and embeddings paths, and API key header. |

### Desktop automation & sync

Open **Settings → Desktop & Sync** in the desktop app:

<p align="center"><img alt="Desktop and Sync settings" src="docs/images/install/desktop-sync.webp" width="620" /></p>

- **Watch Folder** imports new PDFs from a folder, skips duplicates by SHA-256, and rejects files over 100 MiB.
- **Auto-Export BibTeX** keeps a `.bib` file up to date for LaTeX or Overleaf.
- **Obsidian / Logseq Vault Export** writes one Markdown file per paper.
- **Self-Hosted Delta Sync** connects to your server with its URL and a `sit_...` API key. After **Save sync config**, click **Sync now**. Sitasia then syncs every 5 minutes in the background. PDFs the server already has (matched by SHA-256) are not uploaded again.

> [!WARNING]
> **Known limitation in v0.5.2:** on a fresh installation, **Sync now** can fail with `403 Forbidden: You do not have access to this workspace`. The desktop library and the server library have different workspace IDs and are not linked yet. Until this is fixed, move references with **Import / Export**.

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
│   ├── images/                     # Screenshots and illustrations used in the README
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

## Build from Source

### Prerequisites

- Rust `1.85+`, Node.js `20+` and `pnpm` (`corepack enable`).
- **Linux (Debian/Ubuntu)**:
  ```bash
  sudo apt-get install -y pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev
  ```
- **macOS**: Xcode Command Line Tools (`xcode-select --install`).
- **Windows**: Visual Studio C++ Build Tools and the WebView2 runtime.

### Run & bundle

```bash
pnpm install

# Start the desktop app in development mode
pnpm dev:desktop

# Build native installers (.AppImage/.deb, .dmg, or .msi/.exe)
pnpm --filter @sitasia/desktop tauri build
```

Release builds for Windows, macOS, Linux and multi-arch Docker images are defined in [`.github/workflows/release.yml`](.github/workflows/release.yml).

### Local Bridge

The desktop app listens on `127.0.0.1:23119` for the browser connector and writing plugins. It serves `/word-addin/*`, `/plugins/sitasia-writer.oxt`, `/ping`, `/workspaces`, `/collections`, `/connector/save`, `/cite/search` and `/cite/format`.

---

## Checks & Benchmarks

Measured on Linux x86_64 with 10,000 items (Rust debug profile, PostgreSQL 16 Alpine container, Node.js v20.19.2):

| Workload | Metric | Result | Target |
| :--- | :--- | :--- | :--- |
| PostgreSQL 16 GIN search (`apps/server`) | avg / p95 latency | **7.60 ms / 22.51 ms** | `< 50 ms` |
| SQLite FTS5 search (`apps/desktop`) | avg / p95 latency | **8.17 ms / 30.06 ms** | `< 50 ms` |
| Sorting (`apps/web` store logic) | `year` / `author` / `updated` / `title` | **1.06 / 2.72 / 3.40 / 7.70 ms** | `< 50 ms` |
| Virtual list (`@tanstack/virtual-core`, 100 frames) | max rendered rows / avg frame | **27 rows / 0.025 ms** (max `0.277 ms`) | `<= 40 rows`, `< 16.6 ms` |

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

# Office plugin & browser connector tests
node --test extensions/word-addin/tests/plugin.test.mjs
pnpm check:extension && pnpm build:extension && pnpm test:extension

# Docker Compose validation
docker compose config --quiet
```

## More Guides

- [Migrating from Mendeley & Zotero](docs/MIGRATION.md)
- [Security architecture & audit checklist](docs/SECURITY.md)
- [Microsoft Word add-in](extensions/word-addin/README.md)
- [LibreOffice Writer extension](extensions/libreoffice-writer/README.md)
- [Google Docs add-on](extensions/google-docs-addon/README.md)

## License & Image Credits

Sitasia is released under the [MIT License](LICENSE).

Screenshots show Sitasia v0.5.2 with demo data. Images marked *Illustration* are drawings, not screenshots. Two screenshots include open-access articles: Wilkinson et al. (2016), [*The FAIR Guiding Principles*](https://doi.org/10.1038/sdata.2016.18), CC BY 4.0, and Sandve et al. (2013), [*Ten Simple Rules for Reproducible Computational Research*](https://doi.org/10.1371/journal.pcbi.1003285), CC BY. All trademarks belong to their owners.
