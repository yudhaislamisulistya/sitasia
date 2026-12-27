<script lang="ts">
  import { Copy, Download, Upload, X } from 'lucide-svelte';
  import SearchableSelect from './SearchableSelect.svelte';
  import type { ReferenceFormat } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';
  import { copyToClipboard, downloadTextFile } from '$lib/utils/format';

  let mode = $state<'import' | 'export'>('import');
  let format = $state<ReferenceFormat>('bibtex');
  let content = $state('');
  let exportOutput = $state('');
  let busy = $state(false);
  let error = $state('');
  let elapsedSec = $state(0);
  let fileInputEl = $state<HTMLInputElement | null>(null);

  const importEstimate = $derived.by(() => {
    const raw = content.trim();
    if (!raw) return null;
    let count = 0;
    if (format === 'bibtex') {
      const m = raw.match(/^\s*@(?!string\b|preamble\b|comment\b)[a-zA-Z_-]+\s*[{(]/gim);
      count = m ? m.length : 0;
    } else if (format === 'ris') {
      const m = raw.match(/^ER\s{2}-/gm);
      count = m ? m.length : 0;
    } else if (format === 'endnotexml') {
      const m = raw.match(/<record\b/gi);
      count = m ? m.length : 0;
    } else if (format === 'csljson') {
      try {
        const parsed = JSON.parse(raw);
        count = Array.isArray(parsed) ? parsed.length : 1;
      } catch {
        count = 0;
      }
    }
    if (count === 0) return null;
    // Calibrated for single-transaction Rust/SQLite bulk import (~0.5ms/entry + overhead)
    const baseSec = app.isTauri ? 0.18 + count * 0.00055 : 0.3 + count * 0.0014;
    const estSec = Math.max(0.2, Number(baseSec.toFixed(1)));
    return { count, estSec };
  });

  const importProgressPct = $derived.by(() => {
    if (!busy || !importEstimate) return 0;
    return Math.min(95, Math.max(6, Math.round((elapsedSec / Math.max(0.25, importEstimate.estSec)) * 90)));
  });

  const remainingEtaSec = $derived.by(() => {
    if (!importEstimate) return 0;
    return Math.max(0.1, Number((importEstimate.estSec - elapsedSec).toFixed(1)));
  });

  function formatDurationLabel(sec: number): string {
    if (sec < 1) return `< 1s`;
    if (sec < 60) return `~${sec.toFixed(1)}s`;
    const mins = Math.floor(sec / 60);
    const rem = Math.round(sec % 60);
    return `~${mins}m ${rem}s`;
  }

  function close() {
    app.importExportOpen = false;
    error = '';
  }

  async function handleFileSelect(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    if (file.name.toLowerCase().endsWith('.ris')) format = 'ris';
    else if (file.name.toLowerCase().endsWith('.json')) format = 'csljson';
    else if (file.name.toLowerCase().endsWith('.xml')) format = 'endnotexml';
    else format = 'bibtex';
    content = await file.text();
    input.value = '';
  }

  async function runImport(event: SubmitEvent) {
    event.preventDefault();
    const wid = app.activeWorkspaceId;
    if (!wid || !content.trim()) return;
    busy = true;
    error = '';
    elapsedSec = 0;
    const startedAt = performance.now();
    const timer = setInterval(() => {
      elapsedSec = (performance.now() - startedAt) / 1000;
    }, 100);
    try {
      const res = await app.api.importItems(
        wid,
        format,
        content,
        app.activeCollectionId ?? undefined
      );
      const tookSec = ((performance.now() - startedAt) / 1000).toFixed(2);
      await app.refreshWorkspaceData();
      const dupCount = app.duplicateCandidates.length;
      if (dupCount > 0) {
        app.notify(
          `Imported ${res.imported} references in ${tookSec}s (${dupCount} potential duplicate${dupCount === 1 ? '' : 's'} detected — check Duplicates menu)`,
          'info'
        );
      } else {
        app.notify(`Imported ${res.imported} references in ${tookSec}s`, 'success');
      }
      content = '';
      close();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Import failed';
    } finally {
      clearInterval(timer);
      busy = false;
      elapsedSec = 0;
    }
  }

  async function runExport(download: boolean) {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    busy = true;
    error = '';
    try {
      const out = await app.api.exportItems(wid, format, app.activeCollectionId ?? undefined);
      exportOutput = out;
      if (download) {
        const ext =
          format === 'bibtex'
            ? 'bib'
            : format === 'ris'
              ? 'ris'
              : format === 'endnotexml'
                ? 'xml'
                : format === 'latex'
                  ? 'tex'
                  : 'json';
        const mime =
          format === 'bibtex'
            ? 'application/x-bibtex'
            : format === 'ris'
              ? 'application/x-research-info-systems'
              : format === 'endnotexml'
                ? 'application/xml'
                : format === 'latex'
                  ? 'application/x-tex'
                  : 'application/json';
        downloadTextFile(`sitasia-library.${ext}`, out, mime);
        app.notify(`Downloaded sitasia-library.${ext}`, 'success');
      }
    } catch (err) {
      error = err instanceof Error ? err.message : 'Export failed';
    } finally {
      busy = false;
    }
  }
</script>

{#if app.importExportOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/45 px-4 backdrop-blur-[1px]">
    <button type="button" aria-label="Close modal" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Import and export references"
      class="relative z-10 w-full max-w-xl rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-5 shadow-2xl"
    >
      <div class="mb-4 flex items-center justify-between">
        <h2 class="text-sm font-semibold text-[var(--text-primary)]">Import & export library</h2>
        <button type="button" aria-label="Close" class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]" onclick={close}>
          <X class="h-4 w-4" />
        </button>
      </div>

      <div class="mb-4 grid grid-cols-2 rounded-lg bg-[var(--bg-subtle)] p-1 text-xs font-medium">
        <button
          type="button"
          class="rounded-md py-1.5 {mode === 'import' ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs' : 'text-[var(--text-secondary)]'}"
          onclick={() => {
            mode = 'import';
            if (format === 'latex') format = 'bibtex';
            error = '';
          }}
        >
          Import
        </button>
        <button
          type="button"
          class="rounded-md py-1.5 {mode === 'export' ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs' : 'text-[var(--text-secondary)]'}"
          onclick={() => { mode = 'export'; error = ''; }}
        >
          Export
        </button>
      </div>

      <div class="mb-3 flex items-center justify-between gap-2 text-xs">
        <label for="ie-format" class="font-medium text-[var(--text-secondary)]">Format</label>
        <SearchableSelect
          id="ie-format"
          ariaLabel="Import or export format"
          value={format}
          options={[
            { value: 'bibtex', label: 'BibTeX (.bib)' },
            { value: 'ris', label: 'RIS (.ris)' },
            { value: 'csljson', label: 'CSL-JSON (.json)' },
            { value: 'endnotexml', label: 'EndNote XML (.xml)' },
            ...(mode === 'export'
              ? [{ value: 'latex', label: 'LaTeX (.tex / thebibliography)' }]
              : [])
          ]}
          searchPlaceholder="Search format…"
          class="w-48"
          onchange={(v) => (format = v as ReferenceFormat)}
        />
      </div>

      {#if mode === 'import'}
        <form onsubmit={runImport} class="space-y-3 text-xs">
          <div class="flex items-center justify-between">
            <span class="text-[var(--text-muted)]">Paste entries or choose a file</span>
            <input
              bind:this={fileInputEl}
              type="file"
              accept=".bib,.ris,.json,.xml,text/plain,application/xml"
              class="hidden"
              onchange={handleFileSelect}
            />
            <button
              type="button"
              class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2.5 py-1 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
              onclick={() => fileInputEl?.click()}
            >
              <Upload class="h-3.5 w-3.5" />
              Choose file
            </button>
          </div>
          <label for="ie-import-text" class="sr-only">Reference data to import</label>
          <textarea
            id="ie-import-text"
            rows="8"
            required
            bind:value={content}
            placeholder={format === 'bibtex'
              ? '@article{key2025, title={...}, author={...}, year={2025}}'
              : format === 'ris'
                ? 'TY  - JOUR\nTI  - ...\nER  - '
                : format === 'endnotexml'
                  ? '<xml><records><record><titles><title>...</title></titles></record></records></xml>'
                  : '[{"type": "article-journal", "title": "..."}]'}
            class="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          ></textarea>
          {#if importEstimate}
            <div class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--accent)]/30 bg-[var(--accent-soft)] px-2.5 py-1.5 text-[11px] text-[var(--accent-text)]">
              <span>
                Detected <strong>{importEstimate.count.toLocaleString()}</strong> entries
                {#if busy}
                  · {elapsedSec.toFixed(1)}s elapsed
                {/if}
              </span>
              <span class="font-medium tabular-nums">
                {busy
                  ? `ETA: ${formatDurationLabel(remainingEtaSec)} remaining`
                  : `Est. time: ${formatDurationLabel(importEstimate.estSec)}`}
              </span>
            </div>
            {#if busy}
              <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                <div
                  class="h-full rounded-full bg-[var(--accent)] transition-all duration-150"
                  style={`width: ${importProgressPct}%;`}
                ></div>
              </div>
            {/if}
          {/if}
          {#if error}
            <p role="alert" class="rounded bg-red-50 px-3 py-2 text-red-700 dark:bg-red-950/40 dark:text-red-300">{error}</p>
          {/if}
          <div class="flex justify-end gap-2">
            <button type="button" class="rounded-md border border-[var(--border)] px-3 py-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]" onclick={close}>
              Cancel
            </button>
            <button type="submit" disabled={busy} class="rounded-md bg-[var(--accent)] px-3.5 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60">
              {busy ? 'Importing...' : 'Import references'}
            </button>
          </div>
        </form>
      {:else}
        <div class="space-y-3 text-xs">
          <div class="flex flex-wrap gap-2">
            <button type="button" disabled={busy} class="rounded-md border border-[var(--border)] px-3 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]" onclick={() => runExport(false)}>
              Preview export
            </button>
            <button type="button" disabled={busy} class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]" onclick={() => runExport(true)}>
              <Download class="h-3.5 w-3.5" />
              Download file
            </button>
            {#if exportOutput}
              <button
                type="button"
                class="flex items-center gap-1.5 rounded-md border border-[var(--border)] px-3 py-1.5 text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                onclick={async () => {
                  if (await copyToClipboard(exportOutput)) app.notify('Copied export output', 'success');
                }}
              >
                <Copy class="h-3.5 w-3.5" />
                Copy
              </button>
            {/if}
          </div>
          {#if importEstimate}
            <div class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--accent)]/30 bg-[var(--accent-soft)] px-2.5 py-1.5 text-[11px] text-[var(--accent-text)]">
              <span>
                Detected <strong>{importEstimate.count.toLocaleString()}</strong> entries
                {#if busy}
                  · {elapsedSec.toFixed(1)}s elapsed
                {/if}
              </span>
              <span class="font-medium tabular-nums">
                {busy
                  ? `ETA: ${formatDurationLabel(remainingEtaSec)} remaining`
                  : `Est. time: ${formatDurationLabel(importEstimate.estSec)}`}
              </span>
            </div>
            {#if busy}
              <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                <div
                  class="h-full rounded-full bg-[var(--accent)] transition-all duration-150"
                  style={`width: ${importProgressPct}%;`}
                ></div>
              </div>
            {/if}
          {/if}
          {#if error}
            <p role="alert" class="rounded bg-red-50 px-3 py-2 text-red-700 dark:bg-red-950/40 dark:text-red-300">{error}</p>
          {/if}
          {#if exportOutput}
            <pre class="max-h-64 overflow-auto rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3 font-mono text-[11px] text-[var(--text-primary)]">{exportOutput}</pre>
          {/if}
        </div>
      {/if}
    </div>
  </div>
{/if}
