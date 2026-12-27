# Sitasia Cite — Microsoft Word Add-in (Office.js)

Task pane add-in for Microsoft Word (Windows, macOS, and Word on the Web). Sitasia now **hosts this task pane directly** from both **Sitasia Desktop** (`http://127.0.0.1:23119/word-addin/index.html`) and **Sitasia Self-Hosted Server** (`https://<your-domain>/word-addin/index.html`) — no manual `http-server` is required.

## 1-Click Install (Recommended)
1. Open **Sitasia Desktop** or **Sitasia Web** → **Settings → Plugins**.
2. Under **Microsoft Word Add-in**:
   - **Desktop (macOS)**: Click **1-Click Install Word Add-in** (installs `sitasia-word-manifest.xml` directly to Word's `wef` folder).
   - **Desktop (Windows/Linux)** or **Web**: Click **1-Click Install** (to save locally) or **Download `manifest.xml`**, then upload it in Word (**Insert → Add-ins → Upload My Add-in**) or add its folder under **Trusted Add-in Catalogs**.
   - **Word on the Web**: Use your HTTPS Sitasia Server URL so Word can load `/word-addin/index.html` over HTTPS, and choose **Sitasia Self-Hosted Server** inside the task pane **Settings** with an API key (`sit_...`).

## Features
- Dual-mode connection: **Sitasia Desktop (Local Bridge)** or **Sitasia Self-Hosted Server** (`X-API-Key` + workspace selector).
- Live search across your Sitasia library (including full-text PDF matches).
- Dynamic CSL citation styles including built-in Indonesian presets (`indonesia-author-date`, `indonesia-ieee`) and custom `.csl` styles.
- Inserts formatted in-text citations at the cursor and tracks cited item IDs in the Word document custom property `SitasiaCitedIds`.
- Inserts a formatted **References** bibliography.
- Standalone browser preview fallback (copies formatted citations/bibliography to clipboard when opened outside Word).

## Hosted Endpoints
- **Desktop Local Bridge**:
  - Task pane: `http://127.0.0.1:23119/word-addin/index.html`
  - Dynamic manifest: `http://127.0.0.1:23119/word-addin/manifest.xml` (optional `?origin=https://...`)
- **Self-Hosted Server**:
  - Task pane: `https://<your-domain>/word-addin/index.html`
  - Dynamic manifest: `https://<your-domain>/word-addin/manifest.xml` or `/api/v1/plugins/word/manifest.xml`

## Manual Fallback Sideloading
- **macOS**: Copy `sitasia-word-manifest.xml` to `~/Library/Containers/com.microsoft.Word/Data/Documents/wef/`.
- **Windows**: Share the folder containing `sitasia-word-manifest.xml` and add it under **Word → Options → Trust Center → Trusted Add-in Catalogs**.
- **Word on the Web**: **Insert → Add-ins → Upload My Add-in** and select `sitasia-word-manifest.xml`.
