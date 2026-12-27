<script lang="ts">
  import { onMount } from 'svelte';
  import {
    Check,
    ChevronLeft,
    ChevronRight,
    Compass,
    Database,
    ExternalLink,
    FileText,
    Loader2,
    Plus,
    RefreshCw,
    Search,
    Trash2,
    Wifi,
    WifiOff
  } from 'lucide-svelte';
  import SearchableSelect from './SearchableSelect.svelte';
  import type { PaperSearchQuery, PaperSearchResult } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';
  import { formatAuthorsShort } from '$lib/utils/format';
  import {
    clearPaperSearchCache,
    getCachedPaperSearch,
    getPaperSearchCacheStats,
    listCachedPaperSearchQueries,
    setCachedPaperSearch,
    type CachedPaperSearchEntry
  } from '$lib/utils/search-cache';

  const SOURCE_OPTIONS = [
    { id: 'openalex', label: 'OpenAlex' },
    { id: 'semantic_scholar', label: 'Semantic Scholar' },
    { id: 'crossref', label: 'Crossref' },
    { id: 'arxiv', label: 'arXiv' }
  ];

  let query = $state('');
  let selectedSources = $state<string[]>(['openalex', 'semantic_scholar', 'crossref', 'arxiv']);
  let yearFrom = $state('');
  let yearTo = $state('');
  let oaOnly = $state(false);
  let sortMode = $state<'relevance' | 'citations' | 'newest'>('relevance');
  let autoFetchPdf = $state(true);

  const isOnline = $derived(app.isOnline);
  let searching = $state(false);
  let addingId = $state<string | null>(null);
  let expandedAbstractIds = $state<Set<string>>(new Set());

  let results = $state<PaperSearchResult[]>([]);
  let warnings = $state<string[]>([]);
  let lastQuery = $state('');
  let servedFromCache = $state(false);
  let cachedSavedAt = $state<number | null>(null);
  let cacheEntries = $state<CachedPaperSearchEntry[]>([]);
  let cacheStats = $state<{ count: number; bytes: number }>({ count: 0, bytes: 0 });

  let page = $state(1);
  let perPage = $state(10);
  let totalEstimate = $state<number | null>(null);
  let hasMore = $state(false);
  let resultsScrollEl = $state<HTMLDivElement | null>(null);

  function refreshCacheMeta() {
    cacheEntries = listCachedPaperSearchQueries().slice(0, 8);
    cacheStats = getPaperSearchCacheStats();
  }

  onMount(() => {
    refreshCacheMeta();
  });

  const existingDois = $derived(
    new Set(
      app.items
        .map((i) => i.doi?.trim().toLowerCase())
        .filter((d): d is string => Boolean(d))
    )
  );
  const existingTitles = $derived(
    new Set(app.items.map((i) => i.title.trim().toLowerCase()))
  );

  function isInLibrary(paper: PaperSearchResult): boolean {
    if (paper.doi && existingDois.has(paper.doi.trim().toLowerCase())) return true;
    return existingTitles.has(paper.title.trim().toLowerCase());
  }

  const sortedResults = $derived.by(() => {
    const list = [...results];
    if (sortMode === 'citations') {
      list.sort((a, b) => (b.citation_count ?? 0) - (a.citation_count ?? 0));
    } else if (sortMode === 'newest') {
      list.sort((a, b) => (b.year ?? 0) - (a.year ?? 0));
    }
    return list;
  });

  const rangeStart = $derived(sortedResults.length === 0 ? 0 : (page - 1) * perPage + 1);
  const rangeEnd = $derived(sortedResults.length === 0 ? 0 : (page - 1) * perPage + sortedResults.length);

  const totalPagesEstimate = $derived.by(() => {
    if (totalEstimate != null && totalEstimate > 0) {
      return Math.max(page, Math.ceil(totalEstimate / perPage));
    }
    return hasMore ? page + 1 : page;
  });

  const pageNumbers = $derived.by(() => {
    const endCap = totalEstimate != null ? Math.min(totalPagesEstimate, Math.max(page + 2, 5)) : hasMore ? page + 1 : page;
    const start = Math.max(1, Math.min(page - 2, endCap - 4));
    const end = Math.min(endCap, start + 4);
    const out: number[] = [];
    for (let p = start; p <= end; p += 1) out.push(p);
    return out;
  });

  const hasCachedNextPage = $derived.by(() => {
    if (!lastQuery) return false;
    const nextKey = buildQueryPayload(false, page + 1);
    return cacheEntries.some(
      (e) =>
        e.query.toLowerCase() === nextKey.query.toLowerCase() &&
        (e.page ?? 1) === page + 1 &&
        (e.limit ?? 10) === perPage
    );
  });

  function toggleSource(id: string) {
    if (selectedSources.includes(id)) {
      if (selectedSources.length === 1) return;
      selectedSources = selectedSources.filter((s) => s !== id);
    } else {
      selectedSources = [...selectedSources, id];
    }
  }

  function buildQueryPayload(refresh = false, targetPage = page): PaperSearchQuery {
    return {
      query: query.trim(),
      sources: selectedSources,
      year_from: yearFrom.trim() ? Number.parseInt(yearFrom, 10) : null,
      year_to: yearTo.trim() ? Number.parseInt(yearTo, 10) : null,
      oa_only: oaOnly,
      page: Math.max(1, targetPage),
      limit: perPage,
      refresh,
      s2_api_key: app.semanticScholarApiKey || undefined
    };
  }

  async function runSearch(refresh = false, targetPage = 1) {
    const trimmed = query.trim();
    if (!trimmed) return;
    const safePage = Math.max(1, targetPage);

    const payload = buildQueryPayload(refresh, safePage);
    if (!refresh) {
      const cached = getCachedPaperSearch(payload);
      if (cached) {
        results = cached.response.results;
        warnings = cached.response.warnings;
        lastQuery = cached.query;
        page = cached.page ?? cached.response.page ?? safePage;
        totalEstimate = cached.response.total_estimate ?? null;
        hasMore = Boolean(cached.response.has_more ?? cached.response.results.length >= perPage);
        servedFromCache = true;
        cachedSavedAt = cached.saved_at;
        refreshCacheMeta();
        resultsScrollEl?.scrollTo({ top: 0, behavior: 'smooth' });
        return;
      }
    }

    if (!isOnline) {
      app.notify('You are offline — showing local PC cached results only', 'info');
      return;
    }

    searching = true;
    warnings = [];
    try {
      const resp = await app.api.searchPapers(payload);
      results = resp.results;
      warnings = resp.warnings;
      lastQuery = resp.query;
      page = resp.page ?? safePage;
      totalEstimate = resp.total_estimate ?? null;
      hasMore = Boolean(resp.has_more ?? resp.results.length >= perPage);
      servedFromCache = resp.cached;
      cachedSavedAt = Date.now();
      setCachedPaperSearch(payload, resp);
      refreshCacheMeta();
      resultsScrollEl?.scrollTo({ top: 0, behavior: 'smooth' });
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Paper search failed', 'error');
    } finally {
      searching = false;
    }
  }

  async function replayCachedEntry(entry: CachedPaperSearchEntry) {
    query = entry.query;
    selectedSources = entry.sources.length > 0 ? [...entry.sources] : ['openalex', 'semantic_scholar', 'crossref', 'arxiv'];
    yearFrom = entry.year_from != null ? String(entry.year_from) : '';
    yearTo = entry.year_to != null ? String(entry.year_to) : '';
    oaOnly = Boolean(entry.oa_only);
    page = entry.page ?? entry.response.page ?? 1;
    perPage = entry.limit ?? entry.response.per_page ?? 10;
    totalEstimate = entry.response.total_estimate ?? null;
    hasMore = Boolean(entry.response.has_more ?? entry.response.results.length >= perPage);
    results = entry.response.results;
    warnings = entry.response.warnings;
    lastQuery = entry.query;
    servedFromCache = true;
    cachedSavedAt = entry.saved_at;
    resultsScrollEl?.scrollTo({ top: 0, behavior: 'smooth' });
  }

  async function addToLibrary(paper: PaperSearchResult) {
    if (!app.activeWorkspaceId || isInLibrary(paper)) return;
    addingId = paper.id;
    try {
      const created = await app.createItem(
        {
          item_type: paper.item_type,
          title: paper.title,
          authors: paper.authors,
          year: paper.year ?? undefined,
          venue: paper.venue ?? undefined,
          publisher: paper.publisher ?? undefined,
          doi: paper.doi ?? undefined,
          arxiv_id: paper.arxiv_id ?? undefined,
          url: paper.url ?? undefined,
          abstract_text: paper.abstract_text ?? undefined
        },
        app.activeCollectionId
      );
      if (created && autoFetchPdf && (paper.doi || paper.arxiv_id)) {
        void app.api
          .fetchOpenAccessPdf(app.activeWorkspaceId, created.id)
          .then((res) => {
            const nextPdfIds = new Set(app.pdfItemIds);
            nextPdfIds.add(created.id);
            app.pdfItemIds = nextPdfIds;
            app.notify(`Auto-attached OA PDF (${res.oa_source ?? 'OA'})`, 'success');
          })
          .catch(() => {
            // metadata was already saved cleanly
          });
      }
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to add paper', 'error');
    } finally {
      addingId = null;
    }
  }

  function toggleAbstract(id: string) {
    const next = new Set(expandedAbstractIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    expandedAbstractIds = next;
  }

  function googleScholarUrl(): string {
    const q = query.trim() || lastQuery || 'machine learning';
    return `https://scholar.google.com/scholar?q=${encodeURIComponent(q)}`;
  }

  function formatCacheTime(ts: number): string {
    const d = new Date(ts);
    return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  }

  function handleClearCache() {
    clearPaperSearchCache();
    refreshCacheMeta();
    app.notify('Local PC paper search cache cleared', 'info');
  }
</script>

<section class="flex min-h-0 flex-1 flex-col bg-[var(--bg-canvas)]" aria-label="Paper Discovery">
  <!-- Header & Search Controls -->
  <div class="border-b border-[var(--border)] bg-[var(--bg-surface)] px-4 py-3 space-y-2.5">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Compass class="h-4 w-4 text-[var(--accent)]" />
        <h1 class="font-serif text-base font-semibold text-[var(--text-primary)]">
          Paper Discovery
        </h1>
        <span
          class="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold {isOnline
            ? 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300'
            : 'bg-amber-500/15 text-amber-700 dark:text-amber-300'}"
        >
          {#if isOnline}
            <Wifi class="h-2.5 w-2.5" />
            Online
          {:else}
            <WifiOff class="h-2.5 w-2.5" />
            Offline (Cache only)
          {/if}
        </span>
      </div>

      <div class="flex flex-wrap items-center gap-2 text-[11px]">
        <span class="inline-flex items-center gap-1 text-[var(--text-muted)]">
          <Database class="h-3 w-3" />
          Local cache: <strong class="text-[var(--text-primary)]">{cacheStats.count}</strong> ({Math.round(cacheStats.bytes / 1024)} KB)
        </span>
        {#if cacheStats.count > 0}
          <button
            type="button"
            onclick={handleClearCache}
            class="inline-flex items-center gap-1 rounded border border-[var(--border)] px-2 py-0.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
          >
            <Trash2 class="h-3 w-3" />
            Clear cache
          </button>
        {/if}
        <a
          href={googleScholarUrl()}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-1 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
        >
          Open in Google Scholar
          <ExternalLink class="h-3 w-3" />
        </a>
      </div>
    </div>

    <form
      onsubmit={(e) => {
        e.preventDefault();
        void runSearch(false);
      }}
      class="flex flex-wrap items-center gap-2"
    >
      <div class="relative min-w-[220px] flex-1">
        <Search class="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
        <input
          type="search"
          bind:value={query}
          placeholder="Search scholarly papers across OpenAlex, Semantic Scholar, Crossref, arXiv…"
          class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] pl-8 pr-3 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
        />
      </div>

      <button
        type="submit"
        disabled={searching || !query.trim()}
        class="box-border inline-flex h-[34px] items-center gap-1.5 rounded-md bg-[var(--accent)] px-3.5 text-xs font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-55"
      >
        {#if searching}
          <Loader2 class="h-3.5 w-3.5 animate-spin" />
          Searching…
        {:else}
          <Search class="h-3.5 w-3.5" />
          Search
        {/if}
      </button>

      {#if lastQuery}
        <button
          type="button"
          disabled={searching || !isOnline}
          onclick={() => void runSearch(true, page)}
          title="Bypass local PC cache and fetch fresh results for this page"
          class="box-border inline-flex h-[34px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-50"
        >
          <RefreshCw class="h-3.5 w-3.5 {searching ? 'animate-spin' : ''}" />
          Refresh
        </button>
      {/if}
    </form>

    <div class="flex flex-wrap items-center justify-between gap-2 text-[11px]">
      <div class="flex flex-wrap items-center gap-1.5">
        {#each SOURCE_OPTIONS as src (src.id)}
          <button
            type="button"
            onclick={() => toggleSource(src.id)}
            class="rounded-md border px-2 py-1 font-medium transition-colors {selectedSources.includes(src.id)
              ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]'
              : 'border-[var(--border)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
          >
            {src.label}
          </button>
        {/each}
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <div class="flex items-center gap-1">
          <input
            type="number"
            bind:value={yearFrom}
            placeholder="From"
            aria-label="Year from"
            class="box-border h-[30px] w-16 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 tabular-nums text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
          <span class="text-[var(--text-muted)]">–</span>
          <input
            type="number"
            bind:value={yearTo}
            placeholder="To"
            aria-label="Year to"
            class="box-border h-[30px] w-16 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 tabular-nums text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
        </div>

        <label class="flex items-center gap-1 text-[var(--text-secondary)]">
          <input type="checkbox" bind:checked={oaOnly} class="accent-[var(--accent)]" />
          OA PDF only
        </label>

        <label class="flex items-center gap-1 text-[var(--text-secondary)]">
          <input type="checkbox" bind:checked={autoFetchPdf} class="accent-[var(--accent)]" />
          Auto-fetch PDF
        </label>

        <SearchableSelect
          ariaLabel="Sort discovery results"
          size="sm"
          value={sortMode}
          options={[
            { value: 'relevance', label: 'Relevance' },
            { value: 'citations', label: 'Most cited' },
            { value: 'newest', label: 'Newest' }
          ]}
          searchPlaceholder="Sort…"
          class="w-[120px]"
          onchange={(v) => (sortMode = v as 'relevance' | 'citations' | 'newest')}
        />

        <SearchableSelect
          ariaLabel="Results per page"
          size="sm"
          value={String(perPage)}
          options={[
            { value: '10', label: '10 / page' },
            { value: '15', label: '15 / page' },
            { value: '20', label: '20 / page' }
          ]}
          searchPlaceholder="Per page…"
          class="w-[108px]"
          onchange={(v) => {
            const nextSize = Number.parseInt(v, 10) || 10;
            if (nextSize === perPage) return;
            perPage = nextSize;
            page = 1;
            if (lastQuery) void runSearch(false, 1);
          }}
        />
      </div>
    </div>

    {#if cacheEntries.length > 0}
      <div class="flex flex-wrap items-center gap-1.5 text-[10.5px]">
        <span class="text-[var(--text-muted)]">Cached on this PC:</span>
        {#each cacheEntries as entry (entry.key)}
          <button
            type="button"
            onclick={() => void replayCachedEntry(entry)}
            class="rounded-full border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-0.5 text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--accent-text)]"
          >
            {entry.query}{(entry.page ?? 1) > 1 ? ` · p.${entry.page}` : ''} ({entry.response.results.length})
          </button>
        {/each}
      </div>
    {/if}
  </div>

  <!-- Results Body -->
  <div bind:this={resultsScrollEl} class="min-h-0 flex-1 overflow-y-auto p-4">
    {#if warnings.length > 0}
      <div class="mb-3 rounded-lg border border-amber-500/35 bg-amber-500/10 px-3 py-2 text-[11px] text-amber-800 dark:text-amber-200">
        {warnings.join(' · ')}
      </div>
    {/if}

    {#if lastQuery && servedFromCache && cachedSavedAt}
      <div class="mb-3 flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--text-muted)]">
        <span class="flex items-center gap-1.5">
          <Database class="h-3 w-3 text-[var(--accent)]" />
          <span>
            Loaded from local PC cache ({formatCacheTime(cachedSavedAt)}) — Showing {rangeStart}–{rangeEnd} for <strong>"{lastQuery}"</strong>
            {#if totalEstimate != null}
              <span class="tabular-nums"> · ~{totalEstimate.toLocaleString()} matched</span>
            {/if}
          </span>
        </span>
        <span class="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 tabular-nums font-medium text-[var(--text-secondary)]">
          Page {page}
        </span>
      </div>
    {:else if lastQuery && !searching}
      <div class="mb-3 flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--text-muted)]">
        <span>
          Showing {rangeStart}–{rangeEnd} live result{sortedResults.length === 1 ? '' : 's'} for <strong>"{lastQuery}"</strong> (saved to local PC cache)
          {#if totalEstimate != null}
            <span class="tabular-nums"> · ~{totalEstimate.toLocaleString()} matched</span>
          {/if}
        </span>
        <span class="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 tabular-nums font-medium text-[var(--text-secondary)]">
          Page {page}
        </span>
      </div>
    {/if}

    {#if searching}
      <div class="space-y-2.5" role="status" aria-label="Loading search results">
        {#each [0, 1, 2, 3, 4] as idx (idx)}
          <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5 space-y-2">
            <div class="sitasia-shimmer h-4 w-3/4 rounded"></div>
            <div class="sitasia-shimmer h-3 w-1/2 rounded"></div>
            <div class="flex gap-2 pt-1">
              <div class="sitasia-shimmer h-4 w-16 rounded"></div>
              <div class="sitasia-shimmer h-4 w-20 rounded"></div>
              <div class="sitasia-shimmer h-4 w-24 rounded"></div>
            </div>
          </div>
        {/each}
      </div>
    {:else if sortedResults.length === 0}
      <div class="flex h-56 flex-col items-center justify-center text-center">
        <Compass class="mb-2.5 h-8 w-8 text-[var(--text-muted)]" />
        <p class="text-sm font-medium text-[var(--text-secondary)]">
          {lastQuery ? 'No papers found for this query' : 'Search millions of scholarly papers'}
        </p>
        <p class="mt-1 max-w-md text-xs text-[var(--text-muted)]">
          Results are fetched from OpenAlex, Semantic Scholar, Crossref, and arXiv, then cached on this PC so repeat searches load instantly even offline.
        </p>
      </div>
    {:else}
      <div class="space-y-2.5">
        {#each sortedResults as paper (paper.id)}
          <article class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3.5 transition-colors hover:border-[var(--border-strong)]">
            <div class="flex flex-wrap items-start justify-between gap-3">
              <div class="min-w-0 flex-1">
                <h2 class="font-serif text-[14px] font-semibold leading-snug text-[var(--text-primary)]">
                  {paper.title}
                </h2>
                <div class="mt-0.5 flex flex-wrap items-center gap-1.5 text-xs text-[var(--text-secondary)]">
                  <span>{formatAuthorsShort(paper.authors)}</span>
                  {#if paper.year}<span class="tabular-nums">({paper.year})</span>{/if}
                  {#if paper.venue}<span class="italic text-[var(--text-muted)]">{paper.venue}</span>{/if}
                </div>
                <div class="mt-1.5 flex flex-wrap items-center gap-1.5 text-[10.5px]">
                  {#each paper.sources as src (src)}
                    <span class="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-medium text-[var(--text-secondary)]">
                      {src.replace('_', ' ')}
                    </span>
                  {/each}
                  {#if paper.citation_count != null}
                    <span class="rounded border border-[var(--border)] px-1.5 py-0.5 tabular-nums text-[var(--text-secondary)]">
                      {paper.citation_count.toLocaleString()} citations
                    </span>
                  {/if}
                  {#if paper.oa_pdf_url}
                    <a
                      href={paper.oa_pdf_url}
                      target="_blank"
                      rel="noopener noreferrer"
                      class="inline-flex items-center gap-1 rounded border border-emerald-500/35 bg-emerald-500/10 px-1.5 py-0.5 font-medium text-emerald-700 hover:opacity-85 dark:text-emerald-300"
                    >
                      <FileText class="h-2.5 w-2.5" />
                      OA PDF
                    </a>
                  {/if}
                  {#if paper.doi}
                    <a
                      href={`https://doi.org/${paper.doi}`}
                      target="_blank"
                      rel="noopener noreferrer"
                      class="font-mono text-[var(--accent)] hover:underline"
                    >
                      {paper.doi}
                    </a>
                  {/if}
                </div>
              </div>

              <div class="flex shrink-0 items-center gap-1.5">
                {#if isInLibrary(paper)}
                  <span class="inline-flex h-[30px] items-center gap-1 rounded-md border border-emerald-500/35 bg-emerald-500/10 px-2.5 text-[11px] font-medium text-emerald-700 dark:text-emerald-300">
                    <Check class="h-3.5 w-3.5" />
                    In Library
                  </span>
                {:else}
                  <button
                    type="button"
                    disabled={addingId === paper.id}
                    onclick={() => void addToLibrary(paper)}
                    class="inline-flex h-[30px] items-center gap-1 rounded-md bg-[var(--accent)] px-2.5 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
                  >
                    {#if addingId === paper.id}
                      <Loader2 class="h-3 w-3 animate-spin" />
                    {:else}
                      <Plus class="h-3.5 w-3.5" />
                    {/if}
                    Add to Library
                  </button>
                {/if}
              </div>
            </div>

            {#if paper.abstract_text}
              <div class="mt-2">
                <p class="text-[11.5px] leading-relaxed text-[var(--text-secondary)] {expandedAbstractIds.has(paper.id) ? '' : 'line-clamp-2'}">
                  {paper.abstract_text}
                </p>
                {#if paper.abstract_text.length > 200}
                  <button
                    type="button"
                    onclick={() => toggleAbstract(paper.id)}
                    class="mt-0.5 text-[10.5px] font-medium text-[var(--accent)] hover:underline"
                  >
                    {expandedAbstractIds.has(paper.id) ? 'Show less' : 'Read full abstract'}
                  </button>
                {/if}
              </div>
            {/if}
          </article>
        {/each}
      </div>

      {#if lastQuery && (page > 1 || hasMore || totalEstimate != null)}
        <nav
          aria-label="Paper discovery pagination"
          class="mt-4 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-2 text-xs"
        >
          <span class="tabular-nums text-[11px] text-[var(--text-muted)]">
            Showing {rangeStart}–{rangeEnd} · Page {page}
            {#if totalEstimate != null}
              of ~{totalPagesEstimate.toLocaleString()} (~{totalEstimate.toLocaleString()} matched)
            {/if}
          </span>

          <div class="flex items-center gap-1">
            <button
              type="button"
              disabled={searching || page <= 1}
              onclick={() => void runSearch(false, page - 1)}
              class="inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-45"
            >
              <ChevronLeft class="h-3.5 w-3.5" />
              Previous
            </button>

            {#each pageNumbers as p (p)}
              <button
                type="button"
                disabled={searching || (p !== page && !isOnline && !cacheEntries.some((e) => e.query.toLowerCase() === lastQuery.toLowerCase() && (e.page ?? 1) === p))}
                aria-current={p === page ? 'page' : undefined}
                onclick={() => {
                  if (p !== page) void runSearch(false, p);
                }}
                class="inline-flex h-[30px] min-w-[30px] items-center justify-center rounded-md border px-2 tabular-nums text-[11px] font-medium transition-colors {p === page
                  ? 'border-[var(--accent)] bg-[var(--accent)] text-white'
                  : 'border-[var(--border)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'} disabled:opacity-45"
              >
                {p}
              </button>
            {/each}

            <button
              type="button"
              disabled={searching || !hasMore || (!isOnline && !hasCachedNextPage)}
              onclick={() => void runSearch(false, page + 1)}
              class="inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-45"
            >
              Next
              <ChevronRight class="h-3.5 w-3.5" />
            </button>
          </div>
        </nav>
      {/if}
    {/if}
  </div>
</section>
