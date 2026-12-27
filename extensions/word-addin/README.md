# Sitasia Cite — Microsoft Word Add-in (Office.js)

Task pane add-in for Microsoft Word (Windows, macOS, and Word on the Web) that connects directly to the **Sitasia Desktop Local Bridge** (`http://127.0.0.1:23119`).

## Features
- Live search across your Sitasia Desktop library (`/cite/search`).
- Dynamic CSL citation styles loaded from Sitasia Desktop (`/cite/styles`).
- Inserts formatted in-text citations at the cursor and tracks cited item IDs in the Word document custom property `SitasiaCitedIds`.
- Inserts a formatted **References** bibliography via `/cite/format`.
- Standalone browser preview fallback (copies formatted citations/bibliography to clipboard when opened outside Word).

## Sideloading Locally
1. Launch **Sitasia Desktop** so the Local Bridge listens on `http://127.0.0.1:23119`.
2. Serve this folder over HTTPS on `https://localhost:3000` (using your local dev cert, e.g. `mkcert` or `npx office-addin-dev-certs install`).
3. Sideload `manifest.xml` into Word:
   - **macOS**: Copy `manifest.xml` to `~/Library/Containers/com.microsoft.Word/Data/Documents/wef/`.
   - **Windows**: Share this folder and add it under **Word → Options → Trust Center → Trusted Add-in Catalogs**.
   - **Word on the Web**: **Insert → Add-ins → Upload My Add-in** and select `manifest.xml`.
