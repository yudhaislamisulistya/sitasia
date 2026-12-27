<script lang="ts">
  import { untrack } from 'svelte';
  import { get } from 'svelte/store';
  import { createVirtualizer } from '@tanstack/svelte-virtual';
  import {
    ArrowDown,
    ArrowUp,
    BookOpen,
    Check,
    Clock,
    FileUp,
    GitMerge,
    Loader2,
    PanelRightClose,
    PanelRightOpen,
    Plus,
    Quote,
    RefreshCw,
    RotateCcw,
    Search,
    SlidersHorizontal,
    Sparkles,
    Star,
    Trash2,
    Upload,
    Users,
    X
  } from 'lucide-svelte';
  import SearchableSelect from './SearchableSelect.svelte';
  import type { Item, ItemType, SlrDecision } from '$lib/api/types';
  import { app, type SortField } from '$lib/stores/app.svelte';
  import {
    formatAddedDateTime,
    formatAuthorsShort,
    formatDuplicateReason,
    formatItemType,
    getItemSlr,
    ITEM_TYPE_OPTIONS
  } from '$lib/utils/format';

  const SORT_OPTIONS: { value: SortField; label: string }[] = [
    { value: 'added', label: 'Added date' },
    { value: 'updated', label: 'Updated date' },
    { value: 'year', label: 'Year' },
    { value: 'title', label: 'Title' },
    { value: 'author', label: 'Author' }
  ];

  let scrollEl = $state<HTMLDivElement | null>(null);
  let pdfDropInputEl = $state<HTMLInputElement | null>(null);
  let dragDepth = $state(0);
  let filtersOpen = $state(false);
  let bulkBusy = $state(false);
  let emptyingTrash = $state(false);
  const isDragging = $derived(dragDepth > 0);
  const targetGroupOptions = $derived(
    app.workspaces
      .filter((w) => w.type === 'group' && w.id !== app.activeWorkspaceId)
      .map((w) => ({ value: w.id, label: w.name, description: 'Group library' }))
  );

  const items = $derived(app.filteredItems);

  const ROW_HEIGHT_PX = 94;
  const estimateSize = () => ROW_HEIGHT_PX;

  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => scrollEl,
    estimateSize,
    overscan: 4
  });

  let lastVirtualCount = -1;
  let lastScrollEl: HTMLDivElement | null = null;

  $effect(() => {
    const count = items.length;
    const el = scrollEl;
    if (count === lastVirtualCount && el === lastScrollEl) return;
    lastVirtualCount = count;
    lastScrollEl = el;
    untrack(() => {
      get(virtualizer).setOptions({
        count,
        getScrollElement: () => el,
        estimateSize,
        overscan: 4
      });
    });
  });

  interface RowDisplayMeta {
    authorsShort: string;
    typeLabel: string;
    addedLabel: string;
    sintaQuartile: string | null;
    isRetracted: boolean;
  }

  const rowMetaCache = new WeakMap<Item, RowDisplayMeta>();

  function getRowMeta(item: Item): RowDisplayMeta {
    const cached = rowMetaCache.get(item);
    if (cached) return cached;
    const slr = getItemSlr(item);
    const meta: RowDisplayMeta = {
      authorsShort: formatAuthorsShort(item.authors),
      typeLabel: formatItemType(item.item_type),
      addedLabel: formatAddedDateTime(item.created_at),
      sintaQuartile: slr.sinta_quartile?.trim() || null,
      isRetracted: item.extra_json?.retracted === true
    };
    rowMetaCache.set(item, meta);
    return meta;
  }

  const viewTitle = $derived.by(() => {
    switch (app.view) {
      case 'favorites':
        return app.t('list.favorites');
      case 'unread':
        return app.t('list.unread');
      case 'trash':
        return app.t('list.trash');
      case 'duplicates':
        return app.t('list.duplicates');
      case 'collection':
        return app.collections.find((c) => c.id === app.activeCollectionId)?.name ?? app.t('list.collection');
      case 'tag':
        return app.tags.find((t) => t.id === app.activeTagId)?.name ?? app.t('list.tag');
      case 'smart':
        return app.smartCollections.find((s) => s.id === app.activeSmartId)?.name ?? app.t('list.smartCollection');
      default:
        return app.t('list.allPapers');
    }
  });

  let confirmMergeAll = $state(false);
  let rescanningDuplicates = $state(false);

  async function handleRescanDuplicates() {
    if (!app.activeWorkspaceId || rescanningDuplicates) return;
    rescanningDuplicates = true;
    try {
      app.duplicateCandidates = await app.api.findDuplicates(app.activeWorkspaceId);
    } finally {
      rescanningDuplicates = false;
    }
  }

  async function handleConfirmMergeAll() {
    confirmMergeAll = false;
    await app.mergeAllDuplicates();
  }

  const duplicateRows = $derived(
    app.duplicateCandidates
      .map((dup) => ({
        dup,
        primary: app.itemsById.get(dup.primary_id),
        duplicate: app.itemsById.get(dup.duplicate_id)
      }))
      .filter((row): row is { dup: typeof row.dup; primary: NonNullable<typeof row.primary>; duplicate: NonNullable<typeof row.duplicate> } =>
        Boolean(row.primary && row.duplicate)
      )
  );

  const checkedSet = $derived(new Set(app.checkedIds));
  const selectedSet = $derived(new Set(app.selectedIds));
  const allVisibleChecked = $derived(
    items.length > 0 && items.every((item) => checkedSet.has(item.id))
  );
  const someVisibleChecked = $derived(
    items.some((item) => checkedSet.has(item.id))
  );

  function rowIsSelected(id: string): boolean {
    return app.selectedItemId === id || selectedSet.has(id);
  }

  const visibleVirtualRows = $derived.by(() => {
    const rows = $virtualizer.getVirtualItems();
    const out: {
      virtualRow: (typeof rows)[number];
      item: Item;
      meta: RowDisplayMeta;
      isChecked: boolean;
      isSelected: boolean;
      hasPdf: boolean;
    }[] = [];
    for (const virtualRow of rows) {
      const item = items[virtualRow.index];
      if (!item) continue;
      out.push({
        virtualRow,
        item,
        meta: getRowMeta(item),
        isChecked: checkedSet.has(item.id),
        isSelected: rowIsSelected(item.id),
        hasPdf: app.pdfItemIds.has(item.id)
      });
    }
    return out;
  });

  function rowMatchedSources(id: string): string[] {
    return app.searchSourcesById[id] ?? [];
  }

  function handleDragEnter(event: DragEvent) {
    if (!event.dataTransfer?.types.includes('Files')) return;
    event.preventDefault();
    dragDepth += 1;
  }

  function handleDragOver(event: DragEvent) {
    if (!event.dataTransfer?.types.includes('Files')) return;
    event.preventDefault();
  }

  function handleDragLeave() {
    dragDepth = Math.max(0, dragDepth - 1);
  }

  async function handleDrop(event: DragEvent) {
    event.preventDefault();
    dragDepth = 0;
    const files = Array.from(event.dataTransfer?.files ?? []).filter(
      (f) => f.type === 'application/pdf' || f.name.toLowerCase().endsWith('.pdf')
    );
    if (files.length === 0) {
      app.notify('Drop PDF files to import into your library', 'info');
      return;
    }
    await app.uploadPdfFiles(files, null);
  }

  function setSortField(field: SortField) {
    app.sortBy = field;
    app.sortDir = field === 'title' || field === 'author' ? 'asc' : 'desc';
  }
</script>

<section
  aria-label="Reference list"
  class="relative flex min-w-0 flex-1 flex-col bg-[var(--bg-surface)]"
  ondragenter={handleDragEnter}
  ondragover={handleDragOver}
  ondragleave={handleDragLeave}
  ondrop={handleDrop}
>
  <!-- Toolbar -->
  <div class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] px-3.5 py-2.5">
    <div class="flex min-w-0 items-center gap-2">
      <h1 class="truncate text-sm font-semibold text-[var(--text-primary)]">{viewTitle}</h1>
      <span class="inline-flex items-center gap-1 rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 tabular-nums text-[11px] font-medium text-[var(--text-muted)]">
        {#if app.dataLoading}
          <Loader2 class="h-3 w-3 animate-spin text-[var(--accent)]" />
        {/if}
        {app.view === 'duplicates' ? app.duplicateCandidates.length : items.length}
      </span>
    </div>

    <div class="flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-2.5 py-1.5 text-xs font-medium text-white transition-colors hover:bg-[var(--accent-hover)]"
        onclick={() => (app.addIdentifierOpen = true)}
      >
        <Sparkles class="h-3.5 w-3.5" />
        <span>{app.t('list.addIdentifier')}</span>
      </button>

      <button
        type="button"
        class="flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1.5 text-xs font-medium text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)]"
        onclick={() => (app.newItemOpen = true)}
      >
        <Plus class="h-3.5 w-3.5" />
        <span class="hidden sm:inline">{app.t('list.manual')}</span>
      </button>

      <input
        bind:this={pdfDropInputEl}
        type="file"
        accept=".pdf,application/pdf"
        multiple
        class="hidden"
        onchange={async (e) => {
          const input = e.currentTarget as HTMLInputElement;
          const files = Array.from(input.files ?? []);
          input.value = '';
          if (files.length > 0) await app.uploadPdfFiles(files, null);
        }}
      />
      <button
        type="button"
        class="flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1.5 text-xs font-medium text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)]"
        onclick={() => pdfDropInputEl?.click()}
        title="Upload PDF files and auto-extract article metadata"
      >
        <FileUp class="h-3.5 w-3.5" />
        <span class="hidden sm:inline">{app.t('list.uploadPdf')}</span>
      </button>

      <button
        type="button"
        class="flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1.5 text-xs font-medium text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)]"
        onclick={() => (app.importExportOpen = true)}
      >
        <Upload class="h-3.5 w-3.5" />
        <span class="hidden sm:inline">{app.t('list.importExport')}</span>
      </button>

      <button
        type="button"
        disabled={app.checkedIds.length === 0 && app.selectedIds.length === 0 && !app.selectedItemId}
        class="flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1.5 text-xs font-medium text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)] disabled:opacity-45"
        onclick={() => (app.citationModalOpen = true)}
      >
        <Quote class="h-3.5 w-3.5" />
        <span class="hidden sm:inline">{app.t('list.cite')}</span>
      </button>

      {#if app.view === 'trash' && app.trashItems.length > 0}
        <button
          type="button"
          disabled={emptyingTrash || bulkBusy}
          class="flex items-center gap-1 rounded-md border border-red-500/40 bg-red-500/10 px-2.5 py-1.5 text-xs font-medium text-[var(--danger)] transition-colors hover:bg-red-500/20 disabled:opacity-55"
          onclick={async () => {
            const count = app.trashItems.length;
            if (!window.confirm(`Permanently delete all ${count} paper(s) in Trash? This cannot be undone.`)) {
              return;
            }
            emptyingTrash = true;
            try {
              await app.emptyTrash();
            } finally {
              emptyingTrash = false;
            }
          }}
        >
          {#if emptyingTrash}
            <Loader2 class="h-3.5 w-3.5 animate-spin" />
          {:else}
            <Trash2 class="h-3.5 w-3.5" />
          {/if}
          <span>{app.t('list.emptyTrash')}</span>
        </button>
      {/if}

      {#if app.inspectorOpen}
        <button
          type="button"
          aria-label="Hide details panel"
          title="Hide details panel"
          class="hidden items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] lg:inline-flex"
          onclick={() => app.hideInspector()}
        >
          <PanelRightClose class="h-3.5 w-3.5" />
        </button>
      {:else}
        <button
          type="button"
          aria-label="Show details panel"
          title="Show details panel"
          class="hidden items-center gap-1 rounded-md border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-2 py-1.5 text-xs font-medium text-[var(--accent-text)] transition-colors hover:bg-[var(--accent)]/20 lg:inline-flex"
          onclick={() => app.showInspector()}
        >
          <PanelRightOpen class="h-3.5 w-3.5" />
          <span>Details</span>
        </button>
      {/if}
    </div>
  </div>

  <!-- Group Library contextual banner -->
  {#if app.activeWorkspace?.type === 'group'}
    <div class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg-canvas)] px-3.5 py-1.5 text-[11px]">
      <div class="flex items-center gap-1.5 text-[var(--text-secondary)]">
        <Users class="h-3.5 w-3.5 text-[var(--accent)]" />
        <span>Group library:</span>
        <strong class="text-[var(--text-primary)]">{app.activeWorkspace.name}</strong>
      </div>
      <div class="flex items-center gap-2">
        {#if app.personalWorkspaces.length > 0}
          <button
            type="button"
            class="text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:underline"
            onclick={() => app.selectWorkspace(app.personalWorkspaces[0].id)}
          >
            Back to personal
          </button>
        {/if}
        {#if !app.isTauri}
          <button
            type="button"
            class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-0.5 font-medium text-[var(--accent-text)] hover:bg-[var(--bg-hover)]"
            onclick={() => app.openSettings('members')}
          >
            Manage members
          </button>
        {/if}
      </div>
    </div>
  {/if}

  <!-- Search & Sort bar -->
  {#if app.view !== 'duplicates'}
    <div class="flex items-center gap-2 border-b border-[var(--border)] bg-[var(--bg-canvas)]/60 px-3.5 py-2">
      <div class="relative flex-1">
        {#if app.searching || app.semanticSearching}
          <Loader2 class="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 animate-spin text-[var(--accent)]" />
        {:else}
          <Search class="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
        {/if}
        <label for="library-search" class="sr-only">Search references, notes, and PDFs</label>
        <input
          id="library-search"
          type="search"
          value={app.searchQuery}
          oninput={(e) => app.setSearchQuery((e.currentTarget as HTMLInputElement).value)}
          placeholder={app.t('list.searchPlaceholder')}
          class="box-border h-[30px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] pl-8 pr-8 text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        />
        {#if app.searchQuery}
          <button
            type="button"
            aria-label="Clear search"
            class="absolute right-2 top-1/2 -translate-y-1/2 rounded p-0.5 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            onclick={() => app.setSearchQuery('')}
          >
            <X class="h-3.5 w-3.5" />
          </button>
        {/if}
      </div>

      <div class="flex shrink-0 items-center gap-1 text-xs">
        <button
          type="button"
          onclick={() => (filtersOpen = !filtersOpen)}
          aria-expanded={filtersOpen}
          class="box-border flex h-[30px] items-center gap-1 rounded-md border px-2 text-[11px] font-medium transition-colors {filtersOpen || app.activeFilterCount > 0
            ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        >
          <SlidersHorizontal class="h-3 w-3" />
          <span class="hidden sm:inline">{app.t('list.filters')}</span>
          {#if app.activeFilterCount > 0}
            <span class="rounded-full bg-[var(--accent)] px-1.5 text-[10px] font-semibold leading-tight text-white">
              {app.activeFilterCount}
            </span>
          {/if}
        </button>

        <button
          type="button"
          onclick={() => app.toggleSemanticSearch()}
          title="Toggle Hybrid Semantic Vector Search (Ollama/BYOK embeddings with BM25 fallback)"
          class="box-border flex h-[30px] items-center gap-1 rounded-md border px-2 text-[11px] font-medium transition-colors {app.semanticSearchEnabled
            ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        >
          <Sparkles class="h-3 w-3" />
          <span class="hidden sm:inline">{app.semanticSearching ? 'Ranking…' : app.t('list.semantic')}</span>
        </button>

        <SearchableSelect
          ariaLabel="Sort references by"
          size="sm"
          value={app.sortBy}
          options={SORT_OPTIONS}
          searchPlaceholder="Sort field…"
          class="w-[126px]"
          onchange={(v) => setSortField(v as SortField)}
        />

        <button
          type="button"
          class="box-border flex h-[30px] w-[30px] items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          onclick={() => (app.sortDir = app.sortDir === 'asc' ? 'desc' : 'asc')}
          aria-label={app.sortDir === 'asc' ? 'Sort descending' : 'Sort ascending'}
          title={app.sortDir === 'asc' ? 'Ascending (click for descending)' : 'Descending (click for ascending)'}
        >
          {#if app.sortDir === 'asc'}
            <ArrowUp class="h-3.5 w-3.5" />
          {:else}
            <ArrowDown class="h-3.5 w-3.5" />
          {/if}
        </button>
      </div>
    </div>

    {#if filtersOpen}
      <div class="space-y-2.5 border-b border-[var(--border)] bg-[var(--bg-canvas)]/80 px-3.5 py-2.5 text-[11px]">
        <div class="grid grid-cols-2 gap-2 sm:grid-cols-4 xl:grid-cols-7">
          <SearchableSelect
            ariaLabel="Filter by reference type"
            size="sm"
            value={app.listFilters.itemType}
            options={[{ value: '', label: 'All types' }, ...ITEM_TYPE_OPTIONS]}
            searchPlaceholder="Type…"
            onchange={(v) => (app.listFilters.itemType = v as ItemType | '')}
          />
          <SearchableSelect
            ariaLabel="Filter by read status"
            size="sm"
            value={app.listFilters.readStatus}
            options={[
              { value: 'all', label: 'All read states' },
              { value: 'unread', label: 'Unread only' },
              { value: 'read', label: 'Read only' }
            ]}
            searchPlaceholder="Read state…"
            onchange={(v) => (app.listFilters.readStatus = v as 'all' | 'unread' | 'read')}
          />
          <SearchableSelect
            ariaLabel="Filter by PDF availability"
            size="sm"
            value={app.listFilters.pdfStatus}
            options={[
              { value: 'all', label: 'Any PDF' },
              { value: 'has_pdf', label: 'Has PDF' },
              { value: 'no_pdf', label: 'No PDF' }
            ]}
            searchPlaceholder="PDF…"
            onchange={(v) => (app.listFilters.pdfStatus = v as 'all' | 'has_pdf' | 'no_pdf')}
          />
          <SearchableSelect
            ariaLabel="Filter by DOI availability"
            size="sm"
            value={app.listFilters.doiStatus}
            options={[
              { value: 'all', label: 'Any DOI' },
              { value: 'has_doi', label: 'Has DOI' },
              { value: 'no_doi', label: 'No DOI' }
            ]}
            searchPlaceholder="DOI…"
            onchange={(v) => (app.listFilters.doiStatus = v as 'all' | 'has_doi' | 'no_doi')}
          />
          <SearchableSelect
            ariaLabel="Filter by collection"
            size="sm"
            value={app.listFilters.collectionId}
            options={[
              { value: '', label: 'All collections' },
              ...app.collections.map((c) => ({ value: c.id, label: c.name }))
            ]}
            searchPlaceholder="Collection…"
            onchange={(v) => void app.setFilterCollection(v)}
          />
          <SearchableSelect
            ariaLabel="Filter by tag"
            size="sm"
            value={app.listFilters.tagId}
            options={[
              { value: '', label: 'All tags' },
              ...app.tags.map((t) => ({ value: t.id, label: t.name, color: t.color_hex }))
            ]}
            searchPlaceholder="Tag…"
            onchange={(v) => void app.setFilterTag(v)}
          />
          <SearchableSelect
            ariaLabel="Filter by SLR status"
            size="sm"
            value={app.listFilters.slrDecision}
            options={[
              { value: 'all', label: 'All SLR states' },
              { value: 'unscreened', label: 'Unscreened' },
              { value: 'include', label: 'Include' },
              { value: 'maybe', label: 'Maybe' },
              { value: 'exclude', label: 'Exclude' }
            ]}
            searchPlaceholder="SLR…"
            onchange={(v) => (app.listFilters.slrDecision = v as 'all' | SlrDecision)}
          />
        </div>

        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2">
            <div class="flex items-center gap-1">
              <label for="filter-year-from" class="text-[var(--text-muted)]">Year</label>
              <input
                id="filter-year-from"
                type="number"
                min="1800"
                max="2100"
                bind:value={app.listFilters.yearFrom}
                placeholder="From"
                class="box-border h-[30px] w-20 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 tabular-nums text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <span class="text-[var(--text-muted)]">–</span>
              <input
                id="filter-year-to"
                type="number"
                min="1800"
                max="2100"
                bind:value={app.listFilters.yearTo}
                placeholder="To"
                class="box-border h-[30px] w-20 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 tabular-nums text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>

            <button
              type="button"
              onclick={() => (app.listFilters.favoriteOnly = !app.listFilters.favoriteOnly)}
              class="box-border flex h-[30px] items-center gap-1 rounded-md border px-2.5 font-medium transition-colors {app.listFilters.favoriteOnly
                ? 'border-amber-400/60 bg-amber-500/15 text-amber-700 dark:text-amber-300'
                : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
            >
              <Star class="h-3 w-3 {app.listFilters.favoriteOnly ? 'fill-amber-400 text-amber-400' : ''}" />
              Favorites only
            </button>

            <button
              type="button"
              onclick={() => (app.listFilters.retractedOnly = !app.listFilters.retractedOnly)}
              class="box-border flex h-[30px] items-center gap-1 rounded-md border px-2.5 font-medium transition-colors {app.listFilters.retractedOnly
                ? 'border-red-500/50 bg-red-500/15 text-red-700 dark:text-red-300'
                : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
            >
              Retracted only
            </button>
          </div>

          {#if app.activeFilterCount > 0}
            <button
              type="button"
              class="font-medium text-[var(--accent)] hover:underline"
              onclick={() => app.resetListFilters()}
            >
              Reset filters
            </button>
          {/if}
        </div>
      </div>
    {/if}
  {/if}

  <!-- Bulk Actions Bar (shown when checkboxes are selected) -->
  {#if app.checkedIds.length > 0 && app.view !== 'duplicates'}
    <div class="flex flex-wrap items-center gap-2 border-b border-[var(--accent)]/30 bg-[var(--accent-soft)]/70 px-3.5 py-2 text-[11px]">
      <span class="font-semibold text-[var(--accent-text)]">
        {app.checkedIds.length} {app.t('list.selected')}
      </span>

      {#if app.view !== 'trash'}
        <div class="flex flex-wrap items-center gap-1.5">
          <SearchableSelect
            ariaLabel="Add selected papers to collection"
            size="sm"
            value=""
            disabled={bulkBusy || app.collections.length === 0}
            placeholder={app.collections.length === 0 ? 'No collections' : 'Add to collection…'}
            options={app.collections.map((c) => ({ value: c.id, label: c.name }))}
            searchPlaceholder="Search collection…"
            class="w-[152px]"
            onchange={async (cid) => {
              if (!cid) return;
              bulkBusy = true;
              try {
                await app.bulkAddToCollection([...app.checkedIds], cid);
              } finally {
                bulkBusy = false;
              }
            }}
          />

          <SearchableSelect
            ariaLabel="Add selected papers to group"
            size="sm"
            value=""
            disabled={bulkBusy || targetGroupOptions.length === 0}
            placeholder={targetGroupOptions.length === 0 ? 'No groups yet' : 'Add to group…'}
            options={targetGroupOptions}
            searchPlaceholder="Search group…"
            class="w-[144px]"
            onchange={async (gid) => {
              if (!gid) return;
              bulkBusy = true;
              try {
                await app.bulkAddToGroup([...app.checkedIds], gid);
              } finally {
                bulkBusy = false;
              }
            }}
          />

          <SearchableSelect
            ariaLabel="Add tags to selected papers"
            size="sm"
            value=""
            disabled={bulkBusy || app.tags.length === 0}
            placeholder={app.tags.length === 0 ? 'No tags' : 'Add to tags…'}
            options={app.tags.map((t) => ({ value: t.id, label: t.name, color: t.color_hex }))}
            searchPlaceholder="Search tag…"
            class="w-[132px]"
            onchange={async (tid) => {
              if (!tid) return;
              bulkBusy = true;
              try {
                await app.bulkAddToTag([...app.checkedIds], tid);
              } finally {
                bulkBusy = false;
              }
            }}
          />
        </div>
      {/if}

      <div class="ml-auto flex flex-wrap items-center gap-1">
        {#if app.view === 'trash'}
          <button
            type="button"
            disabled={bulkBusy || emptyingTrash}
            onclick={async () => {
              bulkBusy = true;
              try {
                await app.bulkUpdateItems([...app.checkedIds], { is_trashed: false });
              } finally {
                bulkBusy = false;
              }
            }}
            class="box-border inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50"
          >
            <RotateCcw class="h-3 w-3" />
            {app.t('list.restore')}
          </button>
          <button
            type="button"
            disabled={bulkBusy || emptyingTrash}
            onclick={async () => {
              const count = app.checkedIds.length;
              if (!window.confirm(`Permanently delete ${count} selected paper(s)? This cannot be undone.`)) {
                return;
              }
              bulkBusy = true;
              try {
                await app.bulkDeletePermanently([...app.checkedIds]);
              } finally {
                bulkBusy = false;
              }
            }}
            class="box-border inline-flex h-[30px] items-center gap-1 rounded-md border border-red-500/45 bg-red-500/10 px-2 font-medium text-[var(--danger)] hover:bg-red-500/20 disabled:opacity-50"
          >
            {#if bulkBusy}
              <Loader2 class="h-3 w-3 animate-spin" />
            {:else}
              <Trash2 class="h-3 w-3" />
            {/if}
            {app.t('list.deleteForever')}
          </button>
        {:else}
          <button
            type="button"
            disabled={bulkBusy}
            onclick={() => (app.citationModalOpen = true)}
            class="box-border inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50"
          >
            <Quote class="h-3 w-3" />
            Cite
          </button>
          <button
            type="button"
            disabled={bulkBusy}
            onclick={async () => {
              bulkBusy = true;
              try {
                await app.bulkUpdateItems([...app.checkedIds], { is_read: true });
              } finally {
                bulkBusy = false;
              }
            }}
            class="box-border inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50"
          >
            <Check class="h-3 w-3" />
            Mark read
          </button>
          <button
            type="button"
            disabled={bulkBusy}
            onclick={async () => {
              bulkBusy = true;
              try {
                await app.bulkUpdateItems([...app.checkedIds], { is_favorite: true });
              } finally {
                bulkBusy = false;
              }
            }}
            class="box-border inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50"
          >
            <Star class="h-3 w-3" />
            Star
          </button>
          <button
            type="button"
            disabled={bulkBusy}
            onclick={async () => {
              bulkBusy = true;
              try {
                await app.bulkUpdateItems([...app.checkedIds], { is_trashed: true });
              } finally {
                bulkBusy = false;
              }
            }}
            class="box-border inline-flex h-[30px] items-center gap-1 rounded-md border border-red-400/40 bg-[var(--bg-surface)] px-2 font-medium text-[var(--danger)] hover:bg-red-500/10 disabled:opacity-50"
          >
            <Trash2 class="h-3 w-3" />
            Trash
          </button>
        {/if}
        <button
          type="button"
          onclick={() => app.clearChecked()}
          class="px-1.5 font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:underline"
        >
          Clear
        </button>
      </div>
    </div>
  {/if}

  <!-- Content: Duplicate Merger OR Virtualized List -->
  {#if app.view === 'duplicates'}
    <div class="flex-1 overflow-y-auto p-4">
      {#if app.duplicateCandidates.length === 0}
        <div class="flex h-full flex-col items-center justify-center text-center">
          <div class="mb-3 flex h-10 w-10 items-center justify-center rounded-full bg-emerald-500/10 text-emerald-600 dark:text-emerald-400">
            <Check class="h-5 w-5" />
          </div>
          <h2 class="text-sm font-semibold text-[var(--text-primary)]">No duplicates found</h2>
          <p class="mt-1 max-w-xs text-xs text-[var(--text-muted)]">
            All active references in this workspace have unique DOIs, identifiers, and titles.
          </p>
        </div>
      {:else}
        <div class="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5">
          <div class="text-xs text-[var(--text-secondary)]">
            <strong class="text-[var(--text-primary)]">{app.duplicateCandidates.length}</strong> duplicate pair{app.duplicateCandidates.length === 1 ? '' : 's'} detected. Merging keeps the richest metadata, collections, tags, notes, and PDFs.
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={rescanningDuplicates || app.mergingAllDuplicates}
              onclick={() => void handleRescanDuplicates()}
              class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50"
            >
              {#if rescanningDuplicates}
                <Loader2 class="h-3.5 w-3.5 animate-spin" />
              {:else}
                <RefreshCw class="h-3.5 w-3.5" />
              {/if}
              Rescan
            </button>
            {#if confirmMergeAll}
              <button
                type="button"
                onclick={() => (confirmMergeAll = false)}
                class="rounded-md border border-[var(--border)] px-2.5 py-1.5 text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={app.mergingAllDuplicates}
                onclick={() => void handleConfirmMergeAll()}
                class="inline-flex items-center gap-1.5 rounded-md bg-[var(--danger)] px-3 py-1.5 text-xs font-semibold text-white hover:opacity-90 disabled:opacity-60"
              >
                {#if app.mergingAllDuplicates}
                  <Loader2 class="h-3.5 w-3.5 animate-spin" />
                  Merging…
                {:else}
                  <GitMerge class="h-3.5 w-3.5" />
                  Confirm merge all
                {/if}
              </button>
            {:else}
              <button
                type="button"
                disabled={app.mergingAllDuplicates}
                onclick={() => (confirmMergeAll = true)}
                class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-xs font-semibold text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
              >
                {#if app.mergingAllDuplicates}
                  <Loader2 class="h-3.5 w-3.5 animate-spin" />
                  Merging…
                {:else}
                  <GitMerge class="h-3.5 w-3.5" />
                  Merge All ({app.duplicateCandidates.length})
                {/if}
              </button>
            {/if}
          </div>
        </div>
        <div class="space-y-3">
          {#each duplicateRows as { dup, primary, duplicate } (`${dup.primary_id}-${dup.duplicate_id}`)}
              <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3.5">
                <div class="mb-2.5 flex flex-wrap items-center justify-between gap-2">
                  <div class="flex items-center gap-2 text-xs">
                    <span class="rounded bg-amber-500/15 px-2 py-0.5 font-medium text-amber-700 dark:text-amber-300">
                      {Math.round(dup.confidence * 100)}% match
                    </span>
                    <span class="text-[var(--text-secondary)]">{formatDuplicateReason(dup.reason)}</span>
                  </div>
                  <button
                    type="button"
                    class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-2.5 py-1 text-xs font-medium text-white hover:bg-[var(--accent-hover)]"
                    onclick={() => app.mergeDuplicate(primary.id, duplicate.id)}
                  >
                    <GitMerge class="h-3.5 w-3.5" />
                    Merge into primary
                  </button>
                </div>
                <div class="grid gap-3 md:grid-cols-2">
                  <div class="rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-2.5">
                    <div class="mb-1 text-[10px] font-semibold text-[var(--accent)]">Primary (kept)</div>
                    <div class="font-serif text-sm font-medium text-[var(--text-primary)]">{primary.title}</div>
                    <div class="mt-0.5 text-xs text-[var(--text-secondary)]">
                      {formatAuthorsShort(primary.authors)} ({primary.year ?? 'n.d.'})
                    </div>
                    {#if primary.doi}
                      <div class="mt-1 truncate font-mono text-[11px] text-[var(--text-muted)]">{primary.doi}</div>
                    {/if}
                  </div>
                  <div class="rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-2.5">
                    <div class="mb-1 text-[10px] font-semibold text-[var(--text-muted)]">Duplicate (merged & removed)</div>
                    <div class="font-serif text-sm font-medium text-[var(--text-primary)]">{duplicate.title}</div>
                    <div class="mt-0.5 text-xs text-[var(--text-secondary)]">
                      {formatAuthorsShort(duplicate.authors)} ({duplicate.year ?? 'n.d.'})
                    </div>
                    {#if duplicate.doi}
                      <div class="mt-1 truncate font-mono text-[11px] text-[var(--text-muted)]">{duplicate.doi}</div>
                    {/if}
                  </div>
                </div>
              </div>
          {/each}
        </div>
      {/if}
    </div>
  {:else if app.dataLoading && items.length === 0}
    <div class="flex-1 overflow-hidden" role="status" aria-label="Loading references">
      {#each [0, 1, 2, 3, 4, 5, 6, 7] as idx (idx)}
        <div class="flex h-[94px] items-center gap-3 border-b border-[var(--border)] px-4">
          <div class="sitasia-shimmer h-4 w-4 shrink-0 rounded"></div>
          <div class="min-w-0 flex-1 space-y-2">
            <div class="sitasia-shimmer h-3.5 w-4/5 rounded"></div>
            <div class="sitasia-shimmer h-3 w-2/5 rounded"></div>
            <div class="flex gap-2">
              <div class="sitasia-shimmer h-4 w-16 rounded"></div>
              <div class="sitasia-shimmer h-4 w-28 rounded"></div>
            </div>
          </div>
          <div class="sitasia-shimmer h-7 w-14 shrink-0 rounded-md"></div>
        </div>
      {/each}
    </div>
  {:else if items.length === 0}
    <div class="flex flex-1 flex-col items-center justify-center px-6 text-center">
      <div class="mb-3 flex h-11 w-11 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[var(--text-muted)]">
        <FileUp class="h-5 w-5" />
      </div>
      <h2 class="text-sm font-semibold text-[var(--text-primary)]">
        {app.searchQuery ? 'No matching references' : 'Your library view is empty'}
      </h2>
      <p class="mt-1 max-w-sm text-xs text-[var(--text-muted)]">
        {app.searchQuery
          ? 'Try another search term or clear your active filter.'
          : 'Add a paper by DOI/arXiv/ISBN, import a BibTeX or RIS file, or drop PDFs right here.'}
      </p>
      {#if !app.searchQuery && app.view !== 'trash'}
        <div class="mt-4 flex flex-wrap items-center justify-center gap-2">
          <button
            type="button"
            class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-xs font-medium text-white hover:bg-[var(--accent-hover)]"
            onclick={() => (app.addIdentifierOpen = true)}
          >
            <Sparkles class="h-3.5 w-3.5" />
            Add by DOI / ISBN
          </button>
          <button
            type="button"
            class="rounded-md border border-[var(--border)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            onclick={() => (app.importExportOpen = true)}
          >
            Import BibTeX / RIS
          </button>
        </div>
      {/if}
    </div>
  {:else}
    <div class="flex items-center justify-between border-b border-[var(--border)] bg-[var(--bg-canvas)]/40 px-3.5 py-1.5 text-[11px] text-[var(--text-muted)]">
      <div class="flex items-center gap-2.5">
        <label class="flex cursor-pointer items-center gap-2 text-[var(--text-secondary)] hover:text-[var(--text-primary)]">
          <input
            type="checkbox"
            checked={allVisibleChecked}
            indeterminate={someVisibleChecked && !allVisibleChecked}
            onchange={() => app.toggleCheckAll(items.map((i) => i.id))}
            class="h-3.5 w-3.5 cursor-pointer accent-[var(--accent)]"
          />
          <span>{app.t('list.selectAll')} ({items.length})</span>
        </label>
        {#if app.checkedIds.length > 0}
          <span class="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 tabular-nums text-[10px] font-medium text-[var(--accent-text)]">
            {app.checkedIds.length} checked
          </span>
          <button
            type="button"
            class="text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:underline"
            onclick={() => app.clearChecked()}
          >
            Clear
          </button>
        {/if}
      </div>
    </div>

    <div bind:this={scrollEl} class="min-h-0 flex-1 overflow-y-auto" style="contain: layout style;">
      <div
        class="relative w-full"
        style={`height: ${$virtualizer.getTotalSize()}px;`}
      >
        {#each visibleVirtualRows as { virtualRow, item, meta, isChecked, isSelected, hasPdf } (item.id)}
            <div
              class="absolute left-0 top-0 w-full border-b border-[var(--border)] {isChecked
                ? 'bg-[var(--accent-soft)]/55 ring-1 ring-inset ring-[var(--accent)]/25'
                : isSelected
                  ? 'bg-[var(--bg-selected)]'
                  : 'hover:bg-[var(--bg-hover)]'}"
              style={`height: ${virtualRow.size}px; transform: translate3d(0, ${virtualRow.start}px, 0); contain: layout style paint;`}
            >
              <div class="flex h-full w-full items-center gap-2 px-3 py-1.5">
                <div class="flex shrink-0 items-center gap-1.5">
                  <span
                    class="w-7 text-right tabular-nums text-[11px] text-[var(--text-muted)]"
                    title={`Row ${virtualRow.index + 1}`}
                  >
                    {virtualRow.index + 1}
                  </span>
                  <input
                    type="checkbox"
                    aria-label={`Select ${item.title}`}
                    checked={isChecked}
                    onchange={() => app.toggleChecked(item.id)}
                    class="h-3.5 w-3.5 cursor-pointer accent-[var(--accent)]"
                  />
                  <button
                    type="button"
                    aria-label={item.is_favorite ? 'Remove from favorites' : 'Add to favorites'}
                    title={item.is_favorite ? 'Remove from favorites' : 'Add to favorites'}
                    class="flex h-6 w-6 items-center justify-center rounded hover:bg-[var(--bg-hover)] {item.is_favorite
                      ? 'text-amber-500'
                      : 'text-[var(--text-muted)] hover:text-amber-500'}"
                    onclick={(e) => {
                      e.stopPropagation();
                      void app.updateItem(item.id, { is_favorite: !item.is_favorite });
                    }}
                  >
                    <Star class="h-3.5 w-3.5 {item.is_favorite ? 'fill-amber-400 text-amber-400' : ''}" />
                  </button>
                </div>

                <button
                  type="button"
                  class="flex min-w-0 flex-1 flex-col justify-center py-0.5 text-left"
                  onclick={(e) => app.selectItem(item.id, { multi: e.metaKey || e.ctrlKey, openDrawer: true })}
                >
                  <div class="flex min-w-0 items-center gap-2">
                    {#if !item.is_read}
                      <span class="h-2 w-2 shrink-0 rounded-full bg-[var(--accent)]" title="Unread" aria-label="Unread"></span>
                    {/if}
                    <span class="line-clamp-1 font-serif text-[14px] font-medium text-[var(--text-primary)]">
                      {item.title}
                    </span>
                  </div>

                  <div class="mt-0.5 flex items-center gap-2 text-xs text-[var(--text-secondary)]">
                    <span class="truncate">{meta.authorsShort}</span>
                    {#if item.venue}
                      <span class="text-[var(--border-strong)]" aria-hidden="true">|</span>
                      <span class="truncate italic text-[var(--text-muted)]">{item.venue}</span>
                    {/if}
                  </div>

                  <div class="mt-1 flex flex-wrap items-center gap-1.5 text-[11px]">
                    <span class="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-secondary)]">
                      {meta.typeLabel}
                    </span>
                    {#if meta.sintaQuartile}
                      <span class="rounded border border-emerald-500/30 bg-emerald-500/10 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-700 dark:text-emerald-300">
                        {meta.sintaQuartile}
                      </span>
                    {/if}
                    {#if meta.isRetracted}
                      <span
                        class="rounded border border-red-500/35 bg-red-500/15 px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-red-700 dark:text-red-300"
                        title="This publication has been flagged as retracted"
                      >
                        Retracted
                      </span>
                    {/if}
                    <span class="inline-flex items-center gap-1 tabular-nums text-[10px] text-[var(--text-muted)]" title={`Added at ${item.created_at}`}>
                      <Clock class="h-2.5 w-2.5 shrink-0" />
                      {meta.addedLabel}
                    </span>
                    <span class="truncate font-mono text-[10px] text-[var(--text-muted)]">
                      {item.citation_key}
                    </span>
                    {#each rowMatchedSources(item.id) as source (source)}
                      <span class="rounded bg-blue-500/10 px-1.5 py-0.5 text-[10px] font-medium text-[var(--accent)]">
                        match: {source}
                      </span>
                    {/each}
                  </div>
                </button>

                <div class="flex shrink-0 items-center gap-2 pl-1">
                  <span
                    class="w-11 text-right tabular-nums text-[11.5px] font-medium text-[var(--text-secondary)]"
                    title={item.year ? `Published ${item.year}` : 'No year'}
                  >
                    {item.year ?? '—'}
                  </span>
                  <div class="flex w-[68px] shrink-0 justify-end">
                    {#if hasPdf}
                      <button
                        type="button"
                        disabled={app.openingPdfItemId === item.id}
                        onclick={(e) => {
                          e.stopPropagation();
                          void app.openPrimaryPdfForItem(item.id);
                        }}
                        title="Read attached PDF"
                        aria-label={`Read PDF for ${item.title}`}
                        class="box-border flex h-[30px] w-full items-center justify-center gap-1 rounded-md border border-[var(--accent)]/35 bg-[var(--accent-soft)] px-2 text-[11px] font-medium text-[var(--accent-text)] hover:bg-[var(--accent)] hover:text-white disabled:opacity-60"
                      >
                        {#if app.openingPdfItemId === item.id}
                          <Loader2 class="h-3 w-3 animate-spin" />
                        {:else}
                          <BookOpen class="h-3 w-3" />
                        {/if}
                        <span>{app.t('list.read')}</span>
                      </button>
                    {/if}
                  </div>
                </div>
              </div>
            </div>
        {/each}
      </div>
    </div>
  {/if}

  <!-- Drag & Drop PDF overlay -->
  {#if isDragging}
    <div class="pointer-events-none absolute inset-2 z-20 flex flex-col items-center justify-center rounded-xl border-2 border-dashed border-[var(--accent)] bg-[var(--bg-surface)]/95 backdrop-blur-xs">
      <FileUp class="mb-2 h-9 w-9 text-[var(--accent)]" />
      <p class="text-sm font-semibold text-[var(--text-primary)]">Drop PDF files here to auto-extract metadata</p>
      <p class="mt-0.5 text-xs text-[var(--text-secondary)]">
        Sitasia extracts text, computes SHA-256, checks DOI/arXiv, and enriches details from Crossref automatically.
      </p>
    </div>
  {/if}
</section>
