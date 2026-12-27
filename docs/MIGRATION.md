# Migrating to Sitasia from Mendeley & Zotero

This guide walks through moving your references, metadata, tags, collections, and PDF files into **Sitasia** cleanly without losing citations or creating duplicates.

---

## 1. Migrating from Mendeley

### Option A: Mendeley Reference Manager / Mendeley Desktop (BibTeX or RIS)

1. Open Mendeley and select the collection or **All References** you want to migrate.
2. Export references:
   - **Recommended**: **BibTeX (`.bib`)** — preserves LaTeX citation keys (`citation_key`), DOIs, arXiv IDs, and journal metadata accurately.
   - **Alternative**: **RIS (`.ris`)** — useful when exporting abstracts, keywords/tags, and notes from legacy Mendeley Desktop.
3. Open **Sitasia** (Web or Desktop), select your target workspace (and optional collection), and click **Import / Export**.
4. Choose **BibTeX** or **RIS**, paste or load the exported file, and click **Import**.
5. For **PDF attachments**:
   - **Desktop**: Copy or point your **Watch Folder** at your Mendeley PDF folder (or drag & drop PDFs into Sitasia). Files are hashed with **SHA-256**, so duplicate copies are stored only once.
   - **Web**: Drag and drop PDFs directly onto the reference list or onto the matching item inside the Inspector → **PDFs** tab.
6. Open **Duplicate references** in the sidebar to review and merge any entries matched by DOI or fuzzy title/author/year similarity while keeping all collections, tags, notes, and PDFs.

> [!TIP]
> If Mendeley exported slightly inconsistent `journal` or `year` fields, run **Duplicate references** after attaching PDFs or use **Add DOI / ISBN** (Magic Wand) to refresh metadata from Crossref.

---

## 2. Migrating from Zotero

### Recommended: Better BibTeX / CSL-JSON / BibTeX / RIS

1. Open **Zotero** and right-click your library or a specific collection → **Export Library…** (or **Export Collection…**).
2. Choose the best format for your workflow:
   - **CSL-JSON (`.json`)** — lossless mapping to Sitasia's internal CSL 1.0.2 schema.
   - **BibTeX (`.bib`)** — preserves existing citation keys (especially from Better BibTeX for LaTeX/Overleaf).
   - **RIS (`.ris`)** — clean fallback if you need wide compatibility across desktop tools.
3. In Sitasia, click **Import / Export** → pick **CSL-JSON**, **BibTeX**, or **RIS** → import your file into the desired collection.
4. Import your Zotero PDFs:
   - Locate your Zotero storage directory (typically `~/Zotero/storage/`).
   - On **Sitasia Desktop**, drag & drop the PDFs from `storage/` (or configure **Watch Folder**) — Sitasia automatically extracts full text for FTS5 search, detects DOIs on the first page, and deduplicates identical binaries via SHA-256.
5. Check **Duplicate references** in the sidebar and merge any overlapping entries.

---

## 3. Keeping LaTeX & Overleaf Projects in Sync

1. On **Sitasia Desktop**, configure **Auto-Export `.bib`** pointing to your LaTeX repository (e.g. `references.bib`).
2. Whenever you add, edit, merge, or delete references in that workspace, Sitasia writes the updated `.bib` file atomically (write to temp file + rename) so concurrent `pdflatex` / `latexmk` builds never see a truncated file.
3. Prefer custom `.csl` styles? Upload your journal's `.csl` XML file in the Citations view to format in-text citations and bibliographies identically to Zotero/Mendeley via `hayagriva`.

---

## 4. Verification Checklist After Migration

- [ ] Item counts match the exported `.bib` / `.ris` / `.json` source.
- [ ] All PDFs appear in full-text search (test a unique phrase from inside a PDF).
- [ ] **Duplicate references** queue is reviewed and merged.
- [ ] Citation formatting (APA 7th / IEEE / Vancouver / custom `.csl`) renders cleanly on a sample selection.
- [ ] If using both Desktop and Self-Hosted Server, trigger a manual sync and verify items and PDFs appear on both sides.
