# Sitasia Citation Plugin for LibreOffice Writer (`.oxt`)

Connects LibreOffice Writer (7.0+) to the **Sitasia Desktop Local Bridge** (`http://127.0.0.1:23119`) using pure Python 3 stdlib + UNO.

## Menu Commands (`Sitasia`)
- **Insert Citation...**: Search references via `/cite/search`, pick an entry, insert the formatted in-text citation at the cursor, and record its ID in document property `SitasiaCitedIds`.
- **Insert Bibliography**: Format all cited IDs via `/cite/format` and append a formatted **References** block.
- **Set Citation Style...**: Fetch built-in and custom `.csl` styles via `/cite/styles` and save the selection in `SitasiaStyle`.

## Packaging & Installation
1. Package the extension:
   ```bash
   node extensions/libreoffice-writer/scripts/package-oxt.mjs
   ```
   This outputs `extensions/libreoffice-writer/dist/sitasia-writer.oxt`.
2. Open LibreOffice Writer → **Tools → Extension Manager → Add...** and choose `sitasia-writer.oxt`.
3. Restart LibreOffice Writer with **Sitasia Desktop** running.
