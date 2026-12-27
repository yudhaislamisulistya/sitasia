<script lang="ts">
  import { untrack } from 'svelte';
  import { Copy, Download, Loader2, Quote, Upload, X } from 'lucide-svelte';
  import SearchableSelect from './SearchableSelect.svelte';
  import { app } from '$lib/stores/app.svelte';
  import { copyToClipboard, downloadTextFile } from '$lib/utils/format';

  let style = $state('apa');
  let outputFormat = $state<'plain' | 'html'>('plain');
  let inText = $state<string[]>([]);
  let bibliography = $state<string[]>([]);
  let loading = $state(false);
  let error = $state('');

  let showCustomUpload = $state(false);
  let customName = $state('');
  let customXml = $state('');
  let wasOpen = false;
  let renderToken = 0;

  const targetIds = $derived(
    app.checkedIds.length > 0
      ? app.checkedIds
      : app.selectedIds.length > 0
        ? app.selectedIds
        : app.selectedItemId
          ? [app.selectedItemId]
          : []
  );

  const selectedCiteKeys = $derived(
    targetIds
      .map((id) => app.itemsById.get(id)?.citation_key?.trim())
      .filter((k): k is string => Boolean(k))
  );

  const isLatexStyle = $derived(style === 'latex-bibtex' || style === 'latex-bibitem');

  // Initialize style ONLY on closed -> open transition to avoid resetting user selection
  $effect(() => {
    const isOpen = app.citationModalOpen;
    if (isOpen && !wasOpen) {
      wasOpen = true;
      const initialStyle = untrack(() => app.defaultCitationStyle);
      const ids = untrack(() => [...targetIds]);
      style = initialStyle;
      if (ids.length > 0) {
        void renderCitations(initialStyle, untrack(() => outputFormat));
      }
    } else if (!isOpen && wasOpen) {
      wasOpen = false;
    }
  });

  function close() {
    app.citationModalOpen = false;
    error = '';
  }

  async function renderCitations(
    nextStyle = style,
    nextFormat: 'plain' | 'html' = outputFormat
  ) {
    if (targetIds.length === 0) return;
    const token = ++renderToken;
    loading = true;
    error = '';
    try {
      const res = await app.api.formatCitations({
        workspace_id: app.activeWorkspaceId ?? undefined,
        item_ids: targetIds,
        style: nextStyle,
        format: nextFormat
      });
      if (token !== renderToken) return;
      inText = res.in_text;
      bibliography = res.bibliography;
      app.setDefaultCitationStyle(nextStyle);
    } catch (err) {
      if (token !== renderToken) return;
      error = err instanceof Error ? err.message : 'Failed to format citations';
    } finally {
      if (token === renderToken) {
        loading = false;
      }
    }
  }

  async function exportSelectedLatex() {
    if (targetIds.length === 0) return;
    try {
      const res = await app.api.formatCitations({
        workspace_id: app.activeWorkspaceId ?? undefined,
        item_ids: targetIds,
        style: 'latex-bibitem',
        format: 'plain'
      });
      const width = res.bibliography.length >= 100 ? '999' : '99';
      const tex = [
        '% Exported by Sitasia — paste into your LaTeX document',
        `\\begin{thebibliography}{${width}}`,
        res.bibliography.join('\n\n'),
        '\\end{thebibliography}',
        ''
      ].join('\n');
      downloadTextFile('sitasia-references.tex', tex, 'application/x-tex;charset=utf-8');
      app.notify(`Exported ${res.bibliography.length} LaTeX \\bibitem entries`, 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to export LaTeX', 'error');
    }
  }

  async function exportSelectedBibtex() {
    if (targetIds.length === 0) return;
    try {
      const res = await app.api.formatCitations({
        workspace_id: app.activeWorkspaceId ?? undefined,
        item_ids: targetIds,
        style: 'latex-bibtex',
        format: 'plain'
      });
      downloadTextFile(
        'sitasia-references.bib',
        `${res.bibliography.join('\n\n')}\n`,
        'application/x-bibtex;charset=utf-8'
      );
      app.notify(`Exported ${res.bibliography.length} BibTeX entries`, 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to export BibTeX', 'error');
    }
  }

  async function uploadCustomCsl(event: SubmitEvent) {
    event.preventDefault();
    const wid = app.activeWorkspaceId;
    if (!wid || !customName.trim() || !customXml.trim()) return;
    try {
      const created = await app.api.uploadCustomStyle(wid, {
        name: customName.trim(),
        csl_xml: customXml
      });
      app.citationStyles = [
        ...app.citationStyles,
        { id: created.id, name: created.name, custom: true }
      ];
      style = created.id;
      customName = '';
      customXml = '';
      showCustomUpload = false;
      app.notify(`Uploaded custom style "${created.name}"`, 'success');
      await renderCitations(created.id, outputFormat);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Invalid CSL 1.0.2 XML';
    }
  }
</script>

{#if app.citationModalOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/45 px-4 backdrop-blur-[1px]">
    <button type="button" aria-label="Close modal" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Citation formatter"
      class="relative z-10 w-full max-w-2xl rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-5 shadow-2xl"
    >
      <div class="mb-4 flex items-center justify-between">
        <div class="flex items-center gap-2">
          <Quote class="h-4 w-4 text-[var(--accent)]" />
          <h2 class="text-sm font-semibold text-[var(--text-primary)]">
            Format citations ({targetIds.length} selected)
          </h2>
        </div>
        <button type="button" aria-label="Close" class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]" onclick={close}>
          <X class="h-4 w-4" />
        </button>
      </div>

      <div class="mb-3 flex flex-wrap items-center gap-2 text-xs">
        <label for="cite-modal-style" class="sr-only">Citation style</label>
        <SearchableSelect
          id="cite-modal-style"
          ariaLabel="Citation style"
          value={style}
          options={app.citationStyles.map((s) => ({
            value: s.id,
            label: `${s.name}${s.custom ? ' (custom)' : ''}`
          }))}
          searchPlaceholder="Search citation style (APA, IEEE, LaTeX…)"
          class="min-w-0 flex-1"
          onchange={(next) => {
            style = next;
            void renderCitations(next, outputFormat);
          }}
        />

        <div class="flex rounded-md bg-[var(--bg-subtle)] p-0.5 text-[11px]">
          <button
            type="button"
            class="rounded px-2 py-1 {outputFormat === 'plain' ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs' : 'text-[var(--text-secondary)]'}"
            onclick={() => { outputFormat = 'plain'; void renderCitations(style, 'plain'); }}
          >
            Plain
          </button>
          <button
            type="button"
            class="rounded px-2 py-1 {outputFormat === 'html' ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs' : 'text-[var(--text-secondary)]'}"
            onclick={() => { outputFormat = 'html'; void renderCitations(style, 'html'); }}
          >
            HTML
          </button>
        </div>

        <button
          type="button"
          class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          onclick={() => (showCustomUpload = !showCustomUpload)}
        >
          <Upload class="h-3.5 w-3.5" />
          Upload .csl
        </button>
      </div>

      {#if showCustomUpload}
        <form onsubmit={uploadCustomCsl} class="mb-4 space-y-2 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3 text-xs">
          <label for="custom-csl-name" class="block font-medium text-[var(--text-secondary)]">Style name</label>
          <input id="custom-csl-name" type="text" required bind:value={customName} placeholder="My Journal Style" class="w-full rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1.5 text-[var(--text-primary)]" />
          <label for="custom-csl-xml" class="block font-medium text-[var(--text-secondary)]">CSL 1.0.2 XML</label>
          <textarea id="custom-csl-xml" rows="4" required bind:value={customXml} placeholder="<?xml version=&quot;1.0&quot;?>..." class="w-full rounded border border-[var(--border)] bg-[var(--bg-surface)] p-2 font-mono text-[11px] text-[var(--text-primary)]"></textarea>
          <div class="flex justify-end gap-2">
            <button type="button" class="px-2 py-1 text-[var(--text-muted)]" onclick={() => (showCustomUpload = false)}>Cancel</button>
            <button type="submit" class="rounded bg-[var(--accent)] px-3 py-1 font-medium text-white">Validate & save</button>
          </div>
        </form>
      {/if}

      {#if error}
        <p role="alert" class="mb-3 rounded bg-red-50 px-3 py-2 text-xs text-red-700 dark:bg-red-950/40 dark:text-red-300">{error}</p>
      {/if}

      {#if loading}
        <div class="flex items-center justify-center py-8 text-xs text-[var(--text-muted)]">
          <Loader2 class="mr-2 h-4 w-4 animate-spin text-[var(--accent)]" />
          Rendering citations…
        </div>
      {:else if targetIds.length === 0}
        <p class="py-6 text-center text-xs text-[var(--text-muted)]">Select one or more references first.</p>
      {:else}
        <div class="space-y-3 text-xs">
          <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
            <div class="mb-1.5 flex items-center justify-between">
              <span class="font-medium text-[var(--text-secondary)]">In-text citations</span>
              <button
                type="button"
                class="flex items-center gap-1 text-[var(--accent)] hover:underline"
                onclick={async () => {
                  const text = isLatexStyle && selectedCiteKeys.length > 0
                    ? `\\cite{${selectedCiteKeys.join(',')}}`
                    : inText.join('; ');
                  if (await copyToClipboard(text)) app.notify('Copied in-text citations', 'success');
                }}
              >
                <Copy class="h-3 w-3" />
                Copy
              </button>
            </div>
            <p class="font-mono text-[var(--text-primary)]">
              {#if isLatexStyle && selectedCiteKeys.length > 0}
                \cite&#123;{selectedCiteKeys.join(',')}&#125;
              {:else}
                {inText.join(' ; ') || '—'}
              {/if}
            </p>
          </div>

          <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
            <div class="mb-1.5 flex items-center justify-between">
              <span class="font-medium text-[var(--text-secondary)]">
                {style === 'latex-bibtex' ? 'BibTeX entries' : style === 'latex-bibitem' ? 'LaTeX \\bibitem entries' : 'Bibliography'}
              </span>
              <button
                type="button"
                class="flex items-center gap-1 text-[var(--accent)] hover:underline"
                onclick={async () => {
                  if (await copyToClipboard(bibliography.join('\n\n'))) app.notify('Copied bibliography', 'success');
                }}
              >
                <Copy class="h-3 w-3" />
                Copy all
              </button>
            </div>
            <div class="max-h-56 space-y-2 overflow-y-auto leading-relaxed text-[var(--text-primary)]">
              {#each bibliography as entry, idx (idx)}
                {#if isLatexStyle}
                  <pre class="whitespace-pre-wrap rounded border border-[var(--border)] bg-[var(--bg-surface)] p-2 font-mono text-[10.5px]">{entry}</pre>
                {:else if outputFormat === 'html'}
                  <p>{@html entry}</p>
                {:else}
                  <p>{entry}</p>
                {/if}
              {/each}
            </div>
          </div>

          <!-- Quick LaTeX & BibTeX Export Bar -->
          <div class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] px-3 py-2 text-[11px]">
            <div class="flex flex-wrap items-center gap-1.5">
              {#if selectedCiteKeys.length > 0}
                <button
                  type="button"
                  class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[10.5px] text-[var(--text-primary)] hover:border-[var(--accent)]"
                  onclick={async () => {
                    const cmd = `\\cite{${selectedCiteKeys.join(',')}}`;
                    if (await copyToClipboard(cmd)) app.notify(`Copied ${cmd}`, 'success');
                  }}
                >
                  Copy \cite&#123;…&#125;
                </button>
                <button
                  type="button"
                  class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[10.5px] text-[var(--text-primary)] hover:border-[var(--accent)]"
                  onclick={async () => {
                    const cmd = `\\parencite{${selectedCiteKeys.join(',')}}`;
                    if (await copyToClipboard(cmd)) app.notify(`Copied ${cmd}`, 'success');
                  }}
                >
                  \parencite
                </button>
                <button
                  type="button"
                  class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[10.5px] text-[var(--text-primary)] hover:border-[var(--accent)]"
                  onclick={async () => {
                    const cmd = `\\textcite{${selectedCiteKeys.join(',')}}`;
                    if (await copyToClipboard(cmd)) app.notify(`Copied ${cmd}`, 'success');
                  }}
                >
                  \textcite
                </button>
              {/if}
            </div>
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                onclick={() => void exportSelectedBibtex()}
              >
                <Download class="h-3 w-3" />
                Export .bib
              </button>
              <button
                type="button"
                class="inline-flex items-center gap-1 rounded-md bg-[var(--accent)] px-2.5 py-1 font-medium text-white hover:bg-[var(--accent-hover)]"
                onclick={() => void exportSelectedLatex()}
              >
                <Download class="h-3 w-3" />
                Export .tex
              </button>
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}
