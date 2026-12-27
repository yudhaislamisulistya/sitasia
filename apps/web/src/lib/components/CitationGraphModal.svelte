<script lang="ts">
  import { Check, ExternalLink, Loader2, Network, Plus, X } from 'lucide-svelte';
  import type { CitationGraph, GraphPaper } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';

  type RelationFilter = 'all' | 'reference' | 'cited_by' | 'related';

  interface PositionedNode {
    paper: GraphPaper;
    x: number;
    y: number;
    radius: number;
  }

  const SVG_W = 680;
  const SVG_H = 440;
  const CX = SVG_W / 2;
  const CY = 205;

  let graph = $state<CitationGraph | null>(null);
  let loading = $state(false);
  let error = $state('');
  let filter = $state<RelationFilter>('all');
  let activeNodeId = $state<string | null>(null);
  let addingId = $state<string | null>(null);
  let loadedForItemId = $state<string | null>(null);

  const selectedItem = $derived(app.selectedItem);

  $effect(() => {
    if (app.citationGraphOpen && selectedItem && loadedForItemId !== selectedItem.id) {
      void loadGraph(selectedItem.id, selectedItem.doi, selectedItem.title);
    }
  });

  async function loadGraph(itemId: string, doi: string | null, title: string) {
    loadedForItemId = itemId;
    loading = true;
    error = '';
    graph = null;
    activeNodeId = null;
    filter = 'all';
    try {
      const res = await app.api.fetchCitationGraph({ doi, title, max_per_group: 6 });
      graph = res;
      activeNodeId = res.seed.id;
    } catch (err) {
      error = err instanceof Error ? err.message : 'Unable to load OpenAlex citation graph';
    } finally {
      loading = false;
    }
  }

  const positionedNodes = $derived.by<PositionedNode[]>(() => {
    if (!graph) return [];
    const out: PositionedNode[] = [
      { paper: graph.seed, x: CX, y: CY, radius: 22 }
    ];

    const placeArc = (
      papers: GraphPaper[],
      startAngle: number,
      endAngle: number,
      rx: number,
      ry: number
    ) => {
      const n = papers.length;
      if (n === 0) return;
      papers.forEach((paper, idx) => {
        const t = n === 1 ? 0.5 : idx / (n - 1);
        const angle = startAngle + (endAngle - startAngle) * t;
        const sizeBoost = Math.min(8, Math.log10(Math.max(10, paper.cited_by_count)) * 1.4);
        out.push({
          paper,
          x: CX + Math.cos(angle) * rx,
          y: CY + Math.sin(angle) * ry,
          radius: 10 + sizeBoost
        });
      });
    };

    const refs = graph.nodes.filter((n) => n.relation === 'reference');
    const citedBy = graph.nodes.filter((n) => n.relation === 'cited_by');
    const related = graph.nodes.filter((n) => n.relation === 'related');

    placeArc(refs, Math.PI * 0.68, Math.PI * 1.32, 235, 148);
    placeArc(citedBy, -Math.PI * 0.32, Math.PI * 0.32, 235, 148);
    placeArc(related, Math.PI * 0.28, Math.PI * 0.72, 210, 175);

    return out;
  });

  const nodeMap = $derived.by(() => {
    const map = new Map<string, PositionedNode>();
    for (const n of positionedNodes) map.set(n.paper.id, n);
    return map;
  });

  const visibleNodes = $derived(
    positionedNodes.filter((n) => filter === 'all' || n.paper.relation === 'seed' || n.paper.relation === filter)
  );

  const visibleEdgeSegments = $derived.by(() => {
    if (!graph) return [];
    const allowed = new Set(visibleNodes.map((n) => n.paper.id));
    return graph.edges
      .filter((e) => allowed.has(e.source) && allowed.has(e.target))
      .map((edge) => {
        const src = nodeMap.get(edge.source);
        const dst = nodeMap.get(edge.target);
        return src && dst ? { edge, src, dst } : null;
      })
      .filter((seg): seg is NonNullable<typeof seg> => seg !== null);
  });

  const activePaper = $derived(
    activeNodeId ? (nodeMap.get(activeNodeId)?.paper ?? graph?.seed ?? null) : (graph?.seed ?? null)
  );

  function nodeColor(relation: string): string {
    switch (relation) {
      case 'seed':
        return 'var(--accent)';
      case 'reference':
        return '#2563eb';
      case 'cited_by':
        return '#059669';
      case 'related':
        return '#d97706';
      default:
        return '#64748b';
    }
  }

  function relationLabel(relation: string): string {
    switch (relation) {
      case 'seed':
        return 'Selected paper';
      case 'reference':
        return 'Reference';
      case 'cited_by':
        return 'Cited by';
      case 'related':
        return 'Related';
      default:
        return relation;
    }
  }

  function isInLibrary(paper: GraphPaper): boolean {
    const normDoi = paper.doi?.trim().toLowerCase();
    const normTitle = paper.title.trim().toLowerCase();
    return app.items.some(
      (i) =>
        (normDoi && i.doi?.trim().toLowerCase() === normDoi) ||
        i.title.trim().toLowerCase() === normTitle
    );
  }

  async function addPaperToLibrary(paper: GraphPaper) {
    if (!app.activeWorkspaceId || addingId || isInLibrary(paper)) return;
    addingId = paper.id;
    try {
      if (paper.doi) {
        try {
          const draft = await app.api.lookupIdentifier(paper.doi);
          await app.createItem(draft);
          return;
        } catch {
          // fall back to OpenAlex summary metadata
        }
      }
      await app.createItem({
        item_type: 'article-journal',
        title: paper.title,
        authors: paper.authors.map((full) => {
          const parts = full.trim().split(/\s+/);
          const family = parts[parts.length - 1];
          const given = parts.length > 1 ? parts.slice(0, -1).join(' ') : undefined;
          return { family, given };
        }),
        year: paper.year ?? undefined,
        venue: paper.venue ?? undefined,
        doi: paper.doi ?? undefined,
        url: paper.openalex_id
      });
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to add paper', 'error');
    } finally {
      addingId = null;
    }
  }

  function close() {
    app.citationGraphOpen = false;
    loadedForItemId = null;
  }

  function shortLabel(paper: GraphPaper): string {
    const first = paper.authors[0]?.split(/\s+/).slice(-1)[0] ?? paper.title.split(/\s+/)[0] ?? 'Paper';
    return `${first}${paper.year ? ` ${paper.year}` : ''}`;
  }
</script>

{#if app.citationGraphOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-[1px]">
    <button type="button" aria-label="Close citation graph" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label="OpenAlex citation graph"
      class="relative z-10 flex max-h-[90vh] w-full max-w-5xl flex-col overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] shadow-2xl"
    >
      <div class="flex items-center justify-between border-b border-[var(--border)] px-5 py-3">
        <div class="flex min-w-0 items-center gap-2">
          <Network class="h-4 w-4 shrink-0 text-[var(--accent)]" />
          <div class="min-w-0">
            <h2 class="truncate text-sm font-semibold text-[var(--text-primary)]">
              Citation Graph &amp; Discovery
            </h2>
            {#if selectedItem}
              <p class="truncate text-[11px] text-[var(--text-muted)]">{selectedItem.title}</p>
            {/if}
          </div>
        </div>
        <button
          type="button"
          aria-label="Close"
          class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
          onclick={close}
        >
          <X class="h-4 w-4" />
        </button>
      </div>

      {#if loading}
        <div class="flex h-[460px] flex-col items-center justify-center gap-2 text-xs text-[var(--text-muted)]">
          <Loader2 class="h-5 w-5 animate-spin text-[var(--accent)]" />
          <span>Querying OpenAlex references, citing papers, and venue metrics...</span>
        </div>
      {:else if error}
        <div class="flex h-[320px] flex-col items-center justify-center gap-3 px-6 text-center text-xs">
          <p class="text-[var(--danger)]">{error}</p>
          {#if selectedItem}
            <button
              type="button"
              class="rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
              onclick={() => loadGraph(selectedItem.id, selectedItem.doi, selectedItem.title)}
            >
              Retry
            </button>
          {/if}
        </div>
      {:else if graph}
        <!-- Journal Metrics & Filter Strip -->
        <div class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg-canvas)] px-4 py-2 text-[11px]">
          <div class="flex flex-wrap items-center gap-1">
            {#each [
              { id: 'all', label: 'All' },
              { id: 'reference', label: 'References' },
              { id: 'cited_by', label: 'Cited by' },
              { id: 'related', label: 'Related' }
            ] as pill (pill.id)}
              <button
                type="button"
                class="rounded-md px-2.5 py-1 font-medium transition-colors {filter === pill.id
                  ? 'bg-[var(--accent)] text-white'
                  : 'border border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
                onclick={() => (filter = pill.id as RelationFilter)}
              >
                {pill.label}
              </button>
            {/each}
          </div>

          {#if graph.journal_metrics}
            <div class="flex flex-wrap items-center gap-1.5">
              {#if graph.journal_metrics.estimated_quartile}
                <span class="rounded bg-emerald-500/15 px-1.5 py-0.5 font-semibold text-emerald-700 dark:text-emerald-300">
                  Est. {graph.journal_metrics.estimated_quartile}
                </span>
              {/if}
              {#if graph.journal_metrics.is_doaj}
                <span class="rounded bg-sky-500/15 px-1.5 py-0.5 font-semibold text-sky-700 dark:text-sky-300">
                  DOAJ
                </span>
              {:else if graph.journal_metrics.is_oa}
                <span class="rounded bg-teal-500/15 px-1.5 py-0.5 font-semibold text-teal-700 dark:text-teal-300">
                  Open Access
                </span>
              {/if}
              {#if graph.journal_metrics.h_index != null}
                <span class="text-[var(--text-secondary)] tabular-nums">
                  h-index: <strong>{graph.journal_metrics.h_index}</strong>
                </span>
              {/if}
              {#if graph.journal_metrics.two_yr_mean_citedness != null}
                <span class="text-[var(--text-secondary)] tabular-nums">
                  2yr citedness: <strong>{graph.journal_metrics.two_yr_mean_citedness.toFixed(2)}</strong>
                </span>
              {/if}
            </div>
          {/if}
        </div>

        <div class="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[1fr_290px]">
          <!-- Interactive SVG Canvas -->
          <div class="overflow-auto bg-[var(--bg-canvas)] p-2">
            <svg viewBox={`0 0 ${SVG_W} ${SVG_H}`} class="h-full min-h-[360px] w-full">
              {#each visibleEdgeSegments as seg (`${seg.edge.source}-${seg.edge.target}-${seg.edge.kind}`)}
                <line
                  x1={seg.src.x}
                  y1={seg.src.y}
                  x2={seg.dst.x}
                  y2={seg.dst.y}
                  stroke={seg.edge.kind === 'related' ? '#d97706' : 'var(--border-strong)'}
                  stroke-width={activeNodeId === seg.edge.source || activeNodeId === seg.edge.target ? 2 : 1.2}
                  stroke-dasharray={seg.edge.kind === 'related' ? '4 4' : undefined}
                  opacity={activeNodeId && activeNodeId !== seg.edge.source && activeNodeId !== seg.edge.target ? 0.3 : 0.75}
                />
              {/each}

              {#each visibleNodes as node (node.paper.id)}
                <g
                  role="button"
                  tabindex="0"
                  aria-label={`${relationLabel(node.paper.relation)}: ${node.paper.title}`}
                  class="cursor-pointer outline-none"
                  onclick={() => (activeNodeId = node.paper.id)}
                  onkeydown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      activeNodeId = node.paper.id;
                    }
                  }}
                >
                  {#if activeNodeId === node.paper.id}
                    <circle
                      cx={node.x}
                      cy={node.y}
                      r={node.radius + 5}
                      fill="none"
                      stroke={nodeColor(node.paper.relation)}
                      stroke-width="2"
                      opacity="0.6"
                    />
                  {/if}
                  <circle
                    cx={node.x}
                    cy={node.y}
                    r={node.radius}
                    fill={nodeColor(node.paper.relation)}
                    opacity={activeNodeId === node.paper.id ? 1 : 0.88}
                  />
                  <text
                    x={node.x}
                    y={node.y + node.radius + 13}
                    text-anchor="middle"
                    class="fill-[var(--text-primary)] text-[10px] font-medium"
                  >
                    {shortLabel(node.paper)}
                  </text>
                </g>
              {/each}
            </svg>
          </div>

          <!-- Active Node Inspector -->
          <div class="flex flex-col gap-3 overflow-y-auto border-t border-[var(--border)] bg-[var(--bg-surface)] p-4 text-xs lg:border-l lg:border-t-0">
            <div class="flex flex-wrap gap-2 text-[10px] text-[var(--text-muted)]">
              <span class="flex items-center gap-1"><span class="h-2 w-2 rounded-full bg-[var(--accent)]"></span>Seed</span>
              <span class="flex items-center gap-1"><span class="h-2 w-2 rounded-full bg-[#2563eb]"></span>References</span>
              <span class="flex items-center gap-1"><span class="h-2 w-2 rounded-full bg-[#059669]"></span>Cited by</span>
              <span class="flex items-center gap-1"><span class="h-2 w-2 rounded-full bg-[#d97706]"></span>Related</span>
            </div>

            {#if activePaper}
              <div class="space-y-2 border-t border-[var(--border)] pt-3">
                <span class="inline-block rounded bg-[var(--bg-subtle)] px-2 py-0.5 text-[10px] font-semibold text-[var(--text-secondary)]">
                  {relationLabel(activePaper.relation)}
                </span>
                <h3 class="font-serif text-sm font-semibold leading-snug text-[var(--text-primary)]">
                  {activePaper.title}
                </h3>
                {#if activePaper.authors.length > 0}
                  <p class="text-[11px] text-[var(--text-secondary)]">
                    {activePaper.authors.join(', ')}
                  </p>
                {/if}
                <div class="flex flex-wrap gap-x-3 gap-y-1 text-[11px] text-[var(--text-muted)] tabular-nums">
                  {#if activePaper.year}<span>Year: {activePaper.year}</span>{/if}
                  <span>Citations: {activePaper.cited_by_count.toLocaleString()}</span>
                </div>
                {#if activePaper.venue}
                  <p class="text-[11px] italic text-[var(--text-secondary)]">{activePaper.venue}</p>
                {/if}
                {#if activePaper.doi}
                  <a
                    href={`https://doi.org/${activePaper.doi}`}
                    target="_blank"
                    rel="noopener noreferrer"
                    class="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--accent)] hover:underline"
                  >
                    doi:{activePaper.doi}
                    <ExternalLink class="h-3 w-3" />
                  </a>
                {:else}
                  <a
                    href={activePaper.openalex_id}
                    target="_blank"
                    rel="noopener noreferrer"
                    class="inline-flex items-center gap-1 text-[11px] text-[var(--accent)] hover:underline"
                  >
                    Open in OpenAlex
                    <ExternalLink class="h-3 w-3" />
                  </a>
                {/if}

                {#if activePaper.relation !== 'seed'}
                  <div class="pt-2">
                    {#if isInLibrary(activePaper)}
                      <div class="flex items-center gap-1.5 rounded-md border border-emerald-500/35 bg-emerald-500/10 px-2.5 py-1.5 text-[11px] font-medium text-emerald-700 dark:text-emerald-300">
                        <Check class="h-3.5 w-3.5" />
                        Already in library
                      </div>
                    {:else}
                      <button
                        type="button"
                        disabled={addingId === activePaper.id}
                        class="flex w-full items-center justify-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
                        onclick={() => addPaperToLibrary(activePaper)}
                      >
                        {#if addingId === activePaper.id}
                          <Loader2 class="h-3.5 w-3.5 animate-spin" />
                          Adding...
                        {:else}
                          <Plus class="h-3.5 w-3.5" />
                          Add to library
                        {/if}
                      </button>
                    {/if}
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}
