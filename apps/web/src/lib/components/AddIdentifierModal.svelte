<script lang="ts">
  import { Loader2, Sparkles, X } from 'lucide-svelte';
  import type { ItemDraft } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';
  import { formatAuthorsFull, formatItemType } from '$lib/utils/format';

  let identifier = $state('');
  let loading = $state(false);
  let saving = $state(false);
  let error = $state('');
  let preview = $state<ItemDraft | null>(null);

  function close() {
    app.addIdentifierOpen = false;
    identifier = '';
    error = '';
    preview = null;
  }

  async function lookup(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = identifier.trim();
    if (!trimmed) return;
    if (!app.requireOnline('DOI / arXiv / ISBN / PMID lookup')) return;
    loading = true;
    error = '';
    preview = null;
    try {
      preview = await app.api.lookupIdentifier(trimmed);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Could not fetch metadata for this identifier';
    } finally {
      loading = false;
    }
  }

  async function save() {
    if (!preview) return;
    saving = true;
    try {
      await app.createItem(preview, app.activeCollectionId);
      close();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to save reference';
    } finally {
      saving = false;
    }
  }
</script>

{#if app.addIdentifierOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/45 px-4 backdrop-blur-[1px]">
    <button type="button" aria-label="Close modal" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Add by identifier"
      class="relative z-10 w-full max-w-lg rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-5 shadow-2xl"
    >
      <div class="mb-4 flex items-center justify-between">
        <div class="flex items-center gap-2">
          <Sparkles class="h-4 w-4 text-[var(--accent)]" />
          <h2 class="text-sm font-semibold text-[var(--text-primary)]">Add by DOI, arXiv, ISBN, or PMID</h2>
        </div>
        <button type="button" aria-label="Close" class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]" onclick={close}>
          <X class="h-4 w-4" />
        </button>
      </div>

      <form onsubmit={lookup} class="flex gap-2">
        <label for="magic-id-input" class="sr-only">Scholarly identifier</label>
        <input
          id="magic-id-input"
          type="text"
          required
          bind:value={identifier}
          placeholder="e.g. 10.1038/nature14539, 1706.03762, 9780262035613, pmid:26017442"
          class="min-w-0 flex-1 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] px-3 py-2 font-mono text-xs text-[var(--text-primary)] placeholder:font-sans placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        />
        <button
          type="submit"
          disabled={loading || !app.isOnline}
          title={app.isOnline ? 'Lookup metadata' : 'Offline — online lookup unavailable'}
          class="flex shrink-0 items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3.5 py-2 text-xs font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
        >
          {#if loading}
            <Loader2 class="h-3.5 w-3.5 animate-spin" />
          {/if}
          Lookup
        </button>
      </form>

      {#if !app.isOnline}
        <p role="status" class="mt-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-xs text-amber-800 dark:text-amber-200">
          You are offline. Online metadata lookup (Crossref, arXiv, OpenLibrary, PubMed) requires an active internet connection.
        </p>
      {/if}

      {#if error}
        <p role="alert" class="mt-3 rounded-lg border border-red-300 bg-red-50 px-3 py-2 text-xs text-red-700 dark:border-red-900 dark:bg-red-950/40 dark:text-red-300">
          {error}
        </p>
      {/if}

      {#if preview}
        <div class="mt-4 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3.5">
          <div class="mb-1 flex items-center justify-between text-[11px] text-[var(--text-muted)]">
            <span>{formatItemType(preview.item_type)}</span>
            <span class="tabular-nums">{preview.year ?? 'n.d.'}</span>
          </div>
          <h3 class="font-serif text-base font-medium text-[var(--text-primary)]">{preview.title}</h3>
          <p class="mt-1 text-xs text-[var(--text-secondary)]">{formatAuthorsFull(preview.authors)}</p>
          {#if preview.venue}
            <p class="mt-0.5 text-xs italic text-[var(--text-muted)]">{preview.venue}</p>
          {/if}
          {#if preview.doi}
            <p class="mt-1.5 font-mono text-[11px] text-[var(--text-muted)]">DOI: {preview.doi}</p>
          {/if}

          <div class="mt-4 flex justify-end gap-2">
            <button
              type="button"
              class="rounded-md border border-[var(--border)] px-3 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
              onclick={() => (preview = null)}
            >
              Clear
            </button>
            <button
              type="button"
              disabled={saving}
              class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3.5 py-1.5 text-xs font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
              onclick={save}
            >
              {#if saving}
                <Loader2 class="h-3.5 w-3.5 animate-spin" />
              {/if}
              Save to library
            </button>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}
