<script lang="ts">
  import { Filter, X } from 'lucide-svelte';
  import SearchableSelect from './SearchableSelect.svelte';
  import type { ItemType, SmartCollection } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';
  import { hasExplicitSmartCriteria } from '$lib/utils/smart-collections';

  let name = $state('');
  let query = $state('');
  let matchMode = $state<'phrase' | 'all_words' | 'any_word'>('phrase');
  let searchScope = $state<'title_abstract' | 'title_only' | 'all_metadata'>('title_abstract');
  let itemType = $state<ItemType | ''>('');
  let yearFrom = $state('');
  let yearTo = $state('');
  let tagId = $state('');
  let collectionId = $state('');
  let isFavorite = $state(false);
  let unreadOnly = $state(false);
  let hasDoi = $state(false);
  let hasPdf = $state(false);

  $effect(() => {
    if (app.smartCollectionModalOpen) {
      const existing = app.editingSmartCollection;
      name = existing?.name ?? '';
      query = existing?.query ?? '';
      matchMode = existing?.match_mode ?? 'phrase';
      searchScope = existing?.search_scope ?? 'title_abstract';
      itemType = existing?.item_type ?? '';
      yearFrom = existing?.year_from != null ? String(existing.year_from) : '';
      yearTo = existing?.year_to != null ? String(existing.year_to) : '';
      tagId = existing?.tag_id ?? '';
      collectionId = existing?.collection_id ?? '';
      isFavorite = Boolean(existing?.is_favorite);
      unreadOnly = Boolean(existing?.unread_only);
      hasDoi = Boolean(existing?.has_doi);
      hasPdf = Boolean(existing?.has_pdf);
    }
  });

  const draftRule = $derived<Omit<SmartCollection, 'id'>>({
    name: name.trim(),
    query: query.trim() || undefined,
    match_mode: matchMode,
    search_scope: searchScope,
    item_type: itemType || undefined,
    year_from: yearFrom.trim() ? Number.parseInt(yearFrom, 10) : null,
    year_to: yearTo.trim() ? Number.parseInt(yearTo, 10) : null,
    tag_id: tagId || null,
    collection_id: collectionId || null,
    is_favorite: isFavorite || undefined,
    unread_only: unreadOnly || undefined,
    has_doi: hasDoi || undefined,
    has_pdf: hasPdf || undefined
  });

  const hasCriteria = $derived(hasExplicitSmartCriteria(draftRule));

  const matchingItems = $derived(
    app.smartCollectionModalOpen
      ? app.items.filter((i) => app.matchesSmartCollection(i, draftRule))
      : []
  );

  function close() {
    app.smartCollectionModalOpen = false;
    app.editingSmartCollection = null;
  }

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    if (!draftRule.name) return;
    await app.saveSmartCollection(draftRule, app.editingSmartCollection?.id);
    close();
  }
</script>

{#if app.smartCollectionModalOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/45 px-4 backdrop-blur-[1px]">
    <button type="button" aria-label="Close modal" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label={app.editingSmartCollection ? 'Edit smart collection' : 'Create smart collection'}
      class="relative z-10 flex max-h-[88vh] w-full max-w-lg flex-col overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-5 shadow-2xl"
    >
      <div class="mb-4 flex items-center justify-between">
        <div class="flex items-center gap-2">
          <Filter class="h-4 w-4 text-[var(--accent)]" />
          <h2 class="text-sm font-semibold text-[var(--text-primary)]">
            {app.editingSmartCollection ? 'Edit smart collection' : 'New smart collection'}
          </h2>
        </div>
        <button type="button" aria-label="Close" class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]" onclick={close}>
          <X class="h-4 w-4" />
        </button>
      </div>

      <form onsubmit={handleSubmit} class="space-y-3 overflow-y-auto pr-0.5 text-xs">
        <div>
          <label for="sc-name" class="mb-1 block font-medium text-[var(--text-secondary)]">Name</label>
          <input
            id="sc-name"
            type="text"
            required
            bind:value={name}
            placeholder="e.g. Jaringan Komputer"
            class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
        </div>

        <div>
          <label for="sc-query" class="mb-1 block font-medium text-[var(--text-secondary)]">Keyword contains</label>
          <input
            id="sc-query"
            type="text"
            bind:value={query}
            placeholder="e.g. Jaringan Komputer"
            class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
          {#if !hasCriteria && name.trim()}
            <div class="mt-1.5 flex flex-wrap items-center justify-between gap-2 rounded border border-amber-500/35 bg-amber-500/10 px-2.5 py-1.5 text-[11px] text-amber-800 dark:text-amber-200">
              <span>No filter rule set — Sitasia will match the name as an exact phrase.</span>
              <button
                type="button"
                onclick={() => (query = name.trim())}
                class="font-semibold underline hover:opacity-80"
              >
                Use name as keyword
              </button>
            </div>
          {/if}
        </div>

        <div class="grid grid-cols-2 gap-2.5">
          <div>
            <label for="sc-match-mode" class="mb-1 block font-medium text-[var(--text-secondary)]">Match mode</label>
            <SearchableSelect
              id="sc-match-mode"
              ariaLabel="Keyword match mode"
              value={matchMode}
              options={[
                { value: 'phrase', label: 'Exact phrase (strict)' },
                { value: 'all_words', label: 'All words (AND)' },
                { value: 'any_word', label: 'Any word (OR)' }
              ]}
              searchPlaceholder="Match mode…"
              onchange={(v) => (matchMode = v as 'phrase' | 'all_words' | 'any_word')}
            />
          </div>
          <div>
            <label for="sc-scope" class="mb-1 block font-medium text-[var(--text-secondary)]">Search scope</label>
            <SearchableSelect
              id="sc-scope"
              ariaLabel="Keyword search scope"
              value={searchScope}
              options={[
                { value: 'title_abstract', label: 'Title, Abstract & Venue' },
                { value: 'title_only', label: 'Title only' },
                { value: 'all_metadata', label: 'All metadata' }
              ]}
              searchPlaceholder="Scope…"
              onchange={(v) => (searchScope = v as 'title_abstract' | 'title_only' | 'all_metadata')}
            />
          </div>
        </div>

        <div class="grid grid-cols-2 gap-2.5">
          <div>
            <label for="sc-type" class="mb-1 block font-medium text-[var(--text-secondary)]">Type</label>
            <SearchableSelect
              id="sc-type"
              ariaLabel="Reference type filter"
              value={itemType}
              options={[
                { value: '', label: 'Any type' },
                { value: 'article-journal', label: 'Journal Article' },
                { value: 'paper-conference', label: 'Conference Paper' },
                { value: 'book', label: 'Book' },
                { value: 'chapter', label: 'Book Chapter' },
                { value: 'thesis', label: 'Thesis' },
                { value: 'report', label: 'Report' },
                { value: 'article', label: 'Preprint / Article' },
                { value: 'webpage', label: 'Web Page' }
              ]}
              searchPlaceholder="Search type…"
              onchange={(v) => (itemType = v as ItemType | '')}
            />
          </div>
          <div>
            <label for="sc-tag" class="mb-1 block font-medium text-[var(--text-secondary)]">Tag</label>
            <SearchableSelect
              id="sc-tag"
              ariaLabel="Tag filter"
              bind:value={tagId}
              options={[
                { value: '', label: 'Any tag' },
                ...app.tags.map((tag) => ({
                  value: tag.id,
                  label: tag.name,
                  color: tag.color_hex
                }))
              ]}
              searchPlaceholder="Search tag…"
            />
          </div>
        </div>

        <div>
          <label for="sc-collection" class="mb-1 block font-medium text-[var(--text-secondary)]">Collection</label>
          <SearchableSelect
            id="sc-collection"
            ariaLabel="Collection filter"
            bind:value={collectionId}
            options={[
              { value: '', label: 'Any collection' },
              ...app.collections.map((c) => ({ value: c.id, label: c.name }))
            ]}
            searchPlaceholder="Search collection…"
          />
        </div>

        <div class="grid grid-cols-2 gap-2.5">
          <div>
            <label for="sc-from" class="mb-1 block font-medium text-[var(--text-secondary)]">Year from</label>
            <input
              id="sc-from"
              type="number"
              min="1800"
              max="2100"
              bind:value={yearFrom}
              placeholder="2022"
              class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 tabular-nums text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>
          <div>
            <label for="sc-to" class="mb-1 block font-medium text-[var(--text-secondary)]">Year to</label>
            <input
              id="sc-to"
              type="number"
              min="1800"
              max="2100"
              bind:value={yearTo}
              placeholder="2026"
              class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 tabular-nums text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>
        </div>

        <div class="flex flex-wrap gap-4 pt-1">
          <label class="flex items-center gap-1.5 text-[var(--text-secondary)]">
            <input type="checkbox" bind:checked={isFavorite} class="accent-[var(--accent)]" />
            Favorites only
          </label>
          <label class="flex items-center gap-1.5 text-[var(--text-secondary)]">
            <input type="checkbox" bind:checked={unreadOnly} class="accent-[var(--accent)]" />
            Unread only
          </label>
          <label class="flex items-center gap-1.5 text-[var(--text-secondary)]">
            <input type="checkbox" bind:checked={hasDoi} class="accent-[var(--accent)]" />
            Has DOI
          </label>
          <label class="flex items-center gap-1.5 text-[var(--text-secondary)]">
            <input type="checkbox" bind:checked={hasPdf} class="accent-[var(--accent)]" />
            Has PDF
          </label>
        </div>

        <!-- Live preview of matching papers -->
        <div class="rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] p-2.5">
          <div class="mb-1 text-[10.5px] font-medium text-[var(--text-muted)]">
            Live preview ({matchingItems.length} match{matchingItems.length === 1 ? '' : 'es'})
          </div>
          {#if matchingItems.length === 0}
            <p class="text-[11px] text-[var(--text-muted)]">No papers currently match this rule.</p>
          {:else}
            <ul class="space-y-1">
              {#each matchingItems.slice(0, 3) as match (match.id)}
                <li class="truncate text-[11px] text-[var(--text-primary)]">
                  • {match.title}
                </li>
              {/each}
              {#if matchingItems.length > 3}
                <li class="text-[10.5px] text-[var(--text-muted)]">
                  + {matchingItems.length - 3} more…
                </li>
              {/if}
            </ul>
          {/if}
        </div>

        <div class="flex items-center justify-end gap-2 border-t border-[var(--border)] pt-3">
          <button type="button" class="rounded-md border border-[var(--border)] px-3 py-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]" onclick={close}>
            Cancel
          </button>
          <button type="submit" class="rounded-md bg-[var(--accent)] px-3.5 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]">
            {app.editingSmartCollection ? 'Save changes' : 'Create'}
          </button>
        </div>
      </form>
    </div>
  </div>
{/if}
