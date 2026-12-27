<script lang="ts">
  import { X } from 'lucide-svelte';
  import SearchableSelect from './SearchableSelect.svelte';
  import type { Author, ItemType } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';
  import { ITEM_TYPE_OPTIONS } from '$lib/utils/format';

  let itemType = $state<ItemType>('article-journal');
  let title = $state('');
  let authorsText = $state('');
  let year = $state('');
  let venue = $state('');
  let doi = $state('');
  let abstractText = $state('');
  let saving = $state(false);
  let error = $state('');

  function close() {
    app.newItemOpen = false;
    title = '';
    authorsText = '';
    year = '';
    venue = '';
    doi = '';
    abstractText = '';
    error = '';
  }

  function parseAuthors(raw: string): Author[] {
    return raw
      .split(';')
      .map((s) => s.trim())
      .filter(Boolean)
      .map((entry) => {
        if (entry.includes(',')) {
          const [family, given] = entry.split(',').map((p) => p.trim());
          return { family: family || undefined, given: given || undefined };
        }
        const parts = entry.split(/\s+/);
        return {
          family: parts[parts.length - 1],
          given: parts.length > 1 ? parts.slice(0, -1).join(' ') : undefined
        };
      });
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!title.trim()) return;
    saving = true;
    error = '';
    try {
      await app.createItem(
        {
          item_type: itemType,
          title: title.trim(),
          authors: parseAuthors(authorsText),
          year: year.trim() ? Number(year) : undefined,
          venue: venue.trim() || undefined,
          doi: doi.trim() || undefined,
          abstract_text: abstractText.trim() || undefined
        },
        app.activeCollectionId
      );
      close();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to create reference';
    } finally {
      saving = false;
    }
  }
</script>

{#if app.newItemOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/45 px-4 backdrop-blur-[1px]">
    <button type="button" aria-label="Close modal" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label="New manual reference"
      class="relative z-10 w-full max-w-lg rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-5 shadow-2xl"
    >
      <div class="mb-4 flex items-center justify-between">
        <h2 class="text-sm font-semibold text-[var(--text-primary)]">New manual reference</h2>
        <button type="button" aria-label="Close" class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]" onclick={close}>
          <X class="h-4 w-4" />
        </button>
      </div>

      <form onsubmit={submit} class="space-y-3 text-xs">
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label for="new-item-type" class="mb-1 block font-medium text-[var(--text-secondary)]">Type</label>
            <SearchableSelect
              id="new-item-type"
              ariaLabel="Reference type"
              value={itemType}
              options={ITEM_TYPE_OPTIONS}
              searchPlaceholder="Search reference type…"
              onchange={(v) => (itemType = v as ItemType)}
            />
          </div>
          <div>
            <label for="new-item-year" class="mb-1 block font-medium text-[var(--text-secondary)]">Year</label>
            <input id="new-item-year" type="number" bind:value={year} placeholder="2026" class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 tabular-nums text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
          </div>
        </div>

        <div>
          <label for="new-item-title" class="mb-1 block font-medium text-[var(--text-secondary)]">Title</label>
          <input id="new-item-title" type="text" required bind:value={title} placeholder="Paper or book title" class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[var(--text-primary)]" />
        </div>

        <div>
          <label for="new-item-authors" class="mb-1 block font-medium text-[var(--text-secondary)]">
            Authors <span class="font-normal text-[var(--text-muted)]">(separate with semicolons)</span>
          </label>
          <input id="new-item-authors" type="text" bind:value={authorsText} placeholder="Vaswani, Ashish; Shazeer, Noam" class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[var(--text-primary)]" />
        </div>

        <div class="grid grid-cols-2 gap-3">
          <div>
            <label for="new-item-venue" class="mb-1 block font-medium text-[var(--text-secondary)]">Journal / Conference</label>
            <input id="new-item-venue" type="text" bind:value={venue} class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[var(--text-primary)]" />
          </div>
          <div>
            <label for="new-item-doi" class="mb-1 block font-medium text-[var(--text-secondary)]">DOI</label>
            <input id="new-item-doi" type="text" bind:value={doi} placeholder="10.1145/..." class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-2 font-mono text-[var(--text-primary)]" />
          </div>
        </div>

        <div>
          <label for="new-item-abs" class="mb-1 block font-medium text-[var(--text-secondary)]">Abstract</label>
          <textarea id="new-item-abs" rows="3" bind:value={abstractText} class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[var(--text-primary)]"></textarea>
        </div>

        {#if error}
          <p role="alert" class="rounded bg-red-50 px-3 py-2 text-red-700 dark:bg-red-950/40 dark:text-red-300">{error}</p>
        {/if}

        <div class="flex justify-end gap-2 pt-1">
          <button type="button" class="rounded-md border border-[var(--border)] px-3 py-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]" onclick={close}>
            Cancel
          </button>
          <button type="submit" disabled={saving} class="rounded-md bg-[var(--accent)] px-3.5 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60">
            {saving ? 'Adding...' : 'Add reference'}
          </button>
        </div>
      </form>
    </div>
  </div>
{/if}
