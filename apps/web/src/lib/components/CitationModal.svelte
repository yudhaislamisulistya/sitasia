<script lang="ts">
  import { Copy, Loader2, Quote, Upload, X } from 'lucide-svelte';
  import SearchableSelect from './SearchableSelect.svelte';
  import { app } from '$lib/stores/app.svelte';
  import { copyToClipboard } from '$lib/utils/format';

  let style = $state('apa');
  let outputFormat = $state<'plain' | 'html'>('plain');
  let inText = $state<string[]>([]);
  let bibliography = $state<string[]>([]);
  let loading = $state(false);
  let error = $state('');

  let showCustomUpload = $state(false);
  let customName = $state('');
  let customXml = $state('');

  const targetIds = $derived(
    app.checkedIds.length > 0
      ? app.checkedIds
      : app.selectedIds.length > 0
        ? app.selectedIds
        : app.selectedItemId
          ? [app.selectedItemId]
          : []
  );

  $effect(() => {
    if (app.citationModalOpen) {
      style = app.defaultCitationStyle;
      if (targetIds.length > 0) void renderCitations();
    }
  });

  function close() {
    app.citationModalOpen = false;
    error = '';
  }

  async function renderCitations() {
    if (targetIds.length === 0) return;
    loading = true;
    error = '';
    try {
      const res = await app.api.formatCitations({
        workspace_id: app.activeWorkspaceId ?? undefined,
        item_ids: targetIds,
        style,
        format: outputFormat
      });
      inText = res.in_text;
      bibliography = res.bibliography;
      app.setDefaultCitationStyle(style);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to format citations';
    } finally {
      loading = false;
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
      await renderCitations();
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
      class="relative z-10 w-full max-w-xl rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-5 shadow-2xl"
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
          bind:value={style}
          options={app.citationStyles.map((s) => ({
            value: s.id,
            label: `${s.name}${s.custom ? ' (custom)' : ''}`
          }))}
          searchPlaceholder="Search citation style…"
          class="min-w-0 flex-1"
          onchange={() => void renderCitations()}
        />

        <div class="flex rounded-md bg-[var(--bg-subtle)] p-0.5 text-[11px]">
          <button
            type="button"
            class="rounded px-2 py-1 {outputFormat === 'plain' ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs' : 'text-[var(--text-secondary)]'}"
            onclick={() => { outputFormat = 'plain'; void renderCitations(); }}
          >
            Plain
          </button>
          <button
            type="button"
            class="rounded px-2 py-1 {outputFormat === 'html' ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs' : 'text-[var(--text-secondary)]'}"
            onclick={() => { outputFormat = 'html'; void renderCitations(); }}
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
          Rendering with CSL engine...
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
                  if (await copyToClipboard(inText.join('; '))) app.notify('Copied in-text citations', 'success');
                }}
              >
                <Copy class="h-3 w-3" />
                Copy
              </button>
            </div>
            <p class="font-mono text-[var(--text-primary)]">{inText.join(' ; ') || '—'}</p>
          </div>

          <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
            <div class="mb-1.5 flex items-center justify-between">
              <span class="font-medium text-[var(--text-secondary)]">Bibliography</span>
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
                {#if outputFormat === 'html'}
                  <p>{@html entry}</p>
                {:else}
                  <p>{entry}</p>
                {/if}
              {/each}
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}
