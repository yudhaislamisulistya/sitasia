# Sitasia Cite — Google Docs Add-on (Apps Script)

Google Docs citation sidebar that connects directly to your self-hosted **Sitasia Server** (`/api/v1`) using a personal API key (`sit_*`).

## Installation (Google Docs)
1. Open your Google Doc → **Extensions → Apps Script**.
2. Replace `Code.gs` with [Code.gs](./Code.gs).
3. Add an HTML file named `Sidebar` with the contents of [Sidebar.html](./Sidebar.html).
4. In **Project Settings**, enable **Show "appsscript.json" manifest file in editor**, and paste [appsscript.json](./appsscript.json).
5. Save, reload Google Docs, open **Sitasia → Open Sitasia Cite**, and enter your **Server URL** and **API Key** (`Settings → API Keys` in Sitasia Web).
