<script lang="ts">
  import {
    ArrowLeft,
    Check,
    Compass,
    ExternalLink,
    Loader2,
    Maximize2,
    Network,
    Plus,
    Search,
    X,
    ZoomIn,
    ZoomOut
  } from 'lucide-svelte';
  import type { CitationGraph, GraphPaper } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';

  type RelationFilter = 'all' | 'reference' | 'cited_by' | 'related';
  type ColorMode = 'cluster' | 'year' | 'relation';
  type LabelMode = 'smart' | 'all' | 'hover';

  interface PositionedNode {
    paper: GraphPaper;
    x: number;
    y: number;
    radius: number;
  }

  const SVG_W = 860;
  const SVG_H = 560;
  const CX = SVG_W / 2;
  const CY = SVG_H / 2;
  const CLUSTER_PALETTE = [
    '#0e5a5f',
    '#2563eb',
    '#d94e28',
    '#059669',
    '#7c3aed',
    '#d97706',
    '#64748b'
  ];

  let graph = $state<CitationGraph | null>(null);
  let loading = $state(false);
  let error = $state('');
  let filter = $state<RelationFilter>('all');
  let colorMode = $state<ColorMode>('cluster');
  let labelMode = $state<LabelMode>('smart');
  let showInterLinks = $state(true);
  let activeClusterFilter = $state<number | null>(null);
  let nodeQuery = $state('');
  let activeNodeId = $state<string | null>(null);
  let hoveredNodeId = $state<string | null>(null);
  let addingId = $state<string | null>(null);
  let loadedForItemId = $state<string | null>(null);
  let seedHistory = $state<{ doi?: string | null; title: string }[]>([]);

  // Pan, zoom, and per-node drag overrides
  let zoom = $state(1);
  let panX = $state(0);
  let panY = $state(0);
  let nodeOverrides = $state<Record<string, { x: number; y: number }>>({});
  let draggingNodeId = $state<string | null>(null);
  let isPanning = $state(false);
  let pointerOrigin = $state<{ x: number; y: number; px: number; py: number }>({
    x: 0,
    y: 0,
    px: 0,
    py: 0
  });
  let svgEl = $state<SVGSVGElement | null>(null);

  const selectedItem = $derived(app.selectedItem);

  $effect(() => {
    if (app.citationGraphOpen && selectedItem && loadedForItemId !== selectedItem.id) {
      seedHistory = [];
      void loadGraph(selectedItem.id, selectedItem.doi, selectedItem.title);
    }
  });

  function resetViewport() {
    zoom = 1;
    panX = 0;
    panY = 0;
  }

  async function loadGraph(
    itemId: string,
    doi: string | null | undefined,
    title: string,
    pushHistory = false
  ) {
    if (pushHistory && graph) {
      seedHistory = [...seedHistory, { doi: graph.seed.doi, title: graph.seed.title }];
    }
    loadedForItemId = itemId;
    loading = true;
    error = '';
    graph = null;
    activeNodeId = null;
    hoveredNodeId = null;
    activeClusterFilter = null;
    nodeQuery = '';
    nodeOverrides = {};
    filter = 'all';
    resetViewport();
    try {
      const res = await app.api.fetchCitationGraph({
        doi: doi || null,
        title,
        max_per_group: 14
      });
      graph = res;
      activeNodeId = res.seed.id;
    } catch (err) {
      error = err instanceof Error ? err.message : 'Unable to load OpenAlex citation graph';
    } finally {
      loading = false;
    }
  }

  async function goBackSeed() {
    if (seedHistory.length === 0) return;
    const prev = seedHistory[seedHistory.length - 1];
    seedHistory = seedHistory.slice(0, -1);
    await loadGraph(loadedForItemId ?? 'history', prev.doi, prev.title, false);
  }

  // Deterministic VOSviewer-style force-directed layout with cluster wells
  const basePositionedNodes = $derived.by<PositionedNode[]>(() => {
    if (!graph) return [];
    const nodes = graph.nodes;
    const n = nodes.length;
    if (n === 0) return [];

    const maxCluster = Math.max(
      1,
      nodes.reduce((m, p) => Math.max(m, p.cluster_id ?? 0), 0) + 1
    );

    const pos = nodes.map((paper, idx) => {
      const r =
        paper.relation === 'seed'
          ? 24
          : 9 + Math.min(13, Math.log10(Math.max(10, paper.cited_by_count)) * 2.5 + (paper.degree ?? 0) * 0.45);
      if (idx === 0) {
        return { paper, x: CX, y: CY, vx: 0, vy: 0, radius: r };
      }
      const cid = paper.cluster_id ?? 0;
      const clusterAngle = (cid / maxCluster) * Math.PI * 2 - Math.PI / 2;
      const jitterAngle = ((idx * 137.508) % 360) * (Math.PI / 180);
      const dist = 140 + (idx % 3) * 42;
      return {
        paper,
        x: CX + Math.cos(clusterAngle) * 105 + Math.cos(jitterAngle) * (dist * 0.45),
        y: CY + Math.sin(clusterAngle) * 78 + Math.sin(jitterAngle) * (dist * 0.45),
        vx: 0,
        vy: 0,
        radius: r
      };
    });

    const idToIdx = new Map<string, number>();
    pos.forEach((p, idx) => idToIdx.set(p.paper.id, idx));

    const links = graph.edges
      .map((e) => {
        const s = idToIdx.get(e.source);
        const t = idToIdx.get(e.target);
        if (s === undefined || t === undefined) return null;
        return { s, t, weight: e.weight ?? 1.0, kind: e.kind };
      })
      .filter((l): l is NonNullable<typeof l> => l !== null);

    // Run 95 deterministic cooling iterations
    const iterations = 95;
    for (let iter = 0; iter < iterations; iter += 1) {
      const cool = 1 - iter / iterations;

      // Pairwise repulsion & hard collision spacing
      for (let i = 0; i < n; i += 1) {
        for (let j = i + 1; j < n; j += 1) {
          let dx = pos[j].x - pos[i].x;
          let dy = pos[j].y - pos[i].y;
          let d2 = dx * dx + dy * dy;
          if (d2 < 0.01) {
            dx = 0.5;
            dy = 0.5;
            d2 = 0.5;
          }
          const d = Math.sqrt(d2);
          const sameCluster = (pos[i].paper.cluster_id ?? 0) === (pos[j].paper.cluster_id ?? 0);
          const repulse = ((sameCluster ? 2100 : 3800) / d2) * cool;
          const fx = (dx / d) * repulse;
          const fy = (dy / d) * repulse;
          if (i !== 0) {
            pos[i].vx -= fx;
            pos[i].vy -= fy;
          }
          if (j !== 0) {
            pos[j].vx += fx;
            pos[j].vy += fy;
          }

          const minDist = pos[i].radius + pos[j].radius + 14;
          if (d < minDist) {
            const push = (minDist - d) * 0.42;
            const px = (dx / d) * push;
            const py = (dy / d) * push;
            if (i !== 0) {
              pos[i].x -= px;
              pos[i].y -= py;
            }
            if (j !== 0) {
              pos[j].x += px;
              pos[j].y += py;
            }
          }
        }
      }

      // Edge springs
      for (const l of links) {
        const a = pos[l.s];
        const b = pos[l.t];
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const d = Math.max(1, Math.hypot(dx, dy));
        const targetLen =
          l.kind === 'shared_topic' ? 95 : l.kind === 'co_cited' ? 115 : l.kind === 'cites' ? 165 : 195;
        const pull = (d - targetLen) * 0.016 * Math.min(2, l.weight) * cool;
        const fx = (dx / d) * pull;
        const fy = (dy / d) * pull;
        if (l.s !== 0) {
          a.vx += fx;
          a.vy += fy;
        }
        if (l.t !== 0) {
          b.vx -= fx;
          b.vy -= fy;
        }
      }

      // Gentle gravity toward cluster well + canvas center
      for (let i = 1; i < n; i += 1) {
        const p = pos[i];
        const cid = p.paper.cluster_id ?? 0;
        const cAngle = (cid / maxCluster) * Math.PI * 2 - Math.PI / 2;
        const wellX = CX + Math.cos(cAngle) * 145;
        const wellY = CY + Math.sin(cAngle) * 105;
        p.vx += (wellX - p.x) * 0.018 * cool + (CX - p.x) * 0.008 * cool;
        p.vy += (wellY - p.y) * 0.018 * cool + (CY - p.y) * 0.008 * cool;

        p.vx *= 0.65;
        p.vy *= 0.65;
        p.x = Math.max(48, Math.min(SVG_W - 48, p.x + p.vx));
        p.y = Math.max(42, Math.min(SVG_H - 42, p.y + p.vy));
      }
    }

    return pos.map(({ paper, x, y, radius }) => ({ paper, x, y, radius }));
  });

  const positionedNodes = $derived<PositionedNode[]>(
    basePositionedNodes.map((n) => {
      const ov = nodeOverrides[n.paper.id];
      return ov ? { ...n, x: ov.x, y: ov.y } : n;
    })
  );

  const nodeMap = $derived.by(() => {
    const map = new Map<string, PositionedNode>();
    for (const n of positionedNodes) map.set(n.paper.id, n);
    return map;
  });

  const yearBounds = $derived.by(() => {
    const years = (graph?.nodes ?? [])
      .map((n) => n.year)
      .filter((y): y is number => typeof y === 'number' && y > 1800);
    if (years.length === 0) return { min: 2015, max: 2025 };
    const min = Math.min(...years);
    const max = Math.max(...years);
    return { min, max: max === min ? min + 1 : max };
  });

  const queryLower = $derived(nodeQuery.trim().toLowerCase());

  const visibleNodes = $derived(
    positionedNodes.filter((n) => {
      if (filter !== 'all' && n.paper.relation !== 'seed' && n.paper.relation !== filter) {
        return false;
      }
      if (activeClusterFilter !== null && (n.paper.cluster_id ?? 0) !== activeClusterFilter) {
        return false;
      }
      return true;
    })
  );

  const visibleEdgeSegments = $derived.by(() => {
    if (!graph) return [];
    const allowed = new Set(visibleNodes.map((n) => n.paper.id));
    return graph.edges
      .filter((e) => {
        if (!allowed.has(e.source) || !allowed.has(e.target)) return false;
        if (!showInterLinks && e.source !== graph!.seed.id && e.target !== graph!.seed.id) {
          return false;
        }
        return true;
      })
      .map((edge) => {
        const src = nodeMap.get(edge.source);
        const dst = nodeMap.get(edge.target);
        return src && dst ? { edge, src, dst } : null;
      })
      .filter((seg): seg is NonNullable<typeof seg> => seg !== null);
  });

  const focusNodeId = $derived(hoveredNodeId ?? activeNodeId);

  const focusNeighbors = $derived.by(() => {
    const set = new Set<string>();
    if (!focusNodeId) return set;
    set.add(focusNodeId);
    for (const seg of visibleEdgeSegments) {
      if (seg.edge.source === focusNodeId) set.add(seg.edge.target);
      if (seg.edge.target === focusNodeId) set.add(seg.edge.source);
    }
    return set;
  });

  const topDegreeIds = $derived.by(() => {
    const sorted = [...visibleNodes].sort(
      (a, b) =>
        (b.paper.relation === 'seed' ? 1e9 : 0) - (a.paper.relation === 'seed' ? 1e9 : 0) ||
        (b.paper.degree ?? 0) * 5 + Math.log10(Math.max(10, b.paper.cited_by_count)) * 4 -
          ((a.paper.degree ?? 0) * 5 + Math.log10(Math.max(10, a.paper.cited_by_count)) * 4)
    );
    return new Set(sorted.slice(0, 12).map((n) => n.paper.id));
  });

  const renderEdges = $derived.by(() =>
    visibleEdgeSegments.map((seg) => {
      const isFocused = focusNodeId === seg.edge.source || focusNodeId === seg.edge.target;
      const mx = (seg.src.x + seg.dst.x) / 2 + (seg.dst.y - seg.src.y) * 0.08;
      const my = (seg.src.y + seg.dst.y) / 2 - (seg.dst.x - seg.src.x) * 0.08;
      return {
        key: `${seg.edge.source}-${seg.edge.target}-${seg.edge.kind}`,
        d: `M ${seg.src.x} ${seg.src.y} Q ${mx} ${my} ${seg.dst.x} ${seg.dst.y}`,
        stroke: edgeStroke(seg.edge.kind, seg.src.paper),
        strokeWidth: isFocused
          ? Math.max(1.8, (seg.edge.weight ?? 1) * 1.45)
          : Math.max(0.9, (seg.edge.weight ?? 1) * 0.8),
        dash:
          seg.edge.kind === 'related'
            ? '5 4'
            : seg.edge.kind === 'co_cited'
              ? '3 2'
              : undefined,
        opacity: focusNodeId
          ? isFocused
            ? 0.9
            : 0.1
          : seg.edge.kind === 'cites'
            ? 0.45
            : 0.34
      };
    })
  );

  const renderNodes = $derived.by(() =>
    visibleNodes.map((node) => {
      const hitSearch = matchesSearch(node.paper);
      const isHighlighted = !focusNodeId || focusNeighbors.has(node.paper.id);
      return {
        node,
        fillCol: nodeColor(node.paper),
        showLbl: shouldShowLabel(node),
        opacity: !hitSearch ? 0.15 : isHighlighted ? 1 : 0.22
      };
    })
  );

  const activePaper = $derived(
    activeNodeId ? (nodeMap.get(activeNodeId)?.paper ?? graph?.seed ?? null) : (graph?.seed ?? null)
  );

  function yearOverlayColor(year?: number): string {
    if (!year) return '#94a3b8';
    const t = Math.max(0, Math.min(1, (year - yearBounds.min) / (yearBounds.max - yearBounds.min)));
    // VOSviewer rainbow ramp: deep blue -> teal -> emerald -> yellow
    if (t < 0.35) {
      const k = t / 0.35;
      return `rgb(${Math.round(37 + (14 - 37) * k)}, ${Math.round(99 + (165 - 99) * k)}, ${Math.round(235 + (164 - 235) * k)})`;
    }
    if (t < 0.7) {
      const k = (t - 0.35) / 0.35;
      return `rgb(${Math.round(14 + (16 - 14) * k)}, ${Math.round(165 + (185 - 165) * k)}, ${Math.round(164 + (100 - 164) * k)})`;
    }
    const k = (t - 0.7) / 0.3;
    return `rgb(${Math.round(16 + (234 - 16) * k)}, ${Math.round(185 + (179 - 185) * k)}, ${Math.round(100 + (8 - 100) * k)})`;
  }

  function clusterColor(clusterId?: number): string {
    const idx = Math.abs(clusterId ?? 0) % CLUSTER_PALETTE.length;
    return CLUSTER_PALETTE[idx];
  }

  function nodeColor(paper: GraphPaper): string {
    if (colorMode === 'cluster') return clusterColor(paper.cluster_id);
    if (colorMode === 'year') return yearOverlayColor(paper.year);
    switch (paper.relation) {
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

  function edgeStroke(kind: string, srcPaper: GraphPaper): string {
    if (colorMode === 'cluster' && kind === 'shared_topic') return clusterColor(srcPaper.cluster_id);
    switch (kind) {
      case 'cites':
        return 'var(--border-strong)';
      case 'co_cited':
        return '#0ea5e9';
      case 'shared_author':
        return '#8b5cf6';
      case 'shared_topic':
        return '#10b981';
      case 'related':
        return '#d97706';
      default:
        return 'var(--border-strong)';
    }
  }

  function relationLabel(relation: string): string {
    switch (relation) {
      case 'seed':
        return 'Seed paper';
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

  function clusterLabelFor(clusterId?: number): string {
    const found = graph?.clusters?.find((c) => c.id === (clusterId ?? 0));
    return found?.label ?? `Cluster ${(clusterId ?? 0) + 1}`;
  }

  function matchesSearch(paper: GraphPaper): boolean {
    if (!queryLower) return true;
    return (
      paper.title.toLowerCase().includes(queryLower) ||
      paper.authors.some((a) => a.toLowerCase().includes(queryLower)) ||
      (paper.topic?.toLowerCase().includes(queryLower) ?? false) ||
      (paper.venue?.toLowerCase().includes(queryLower) ?? false) ||
      String(paper.year ?? '').includes(queryLower)
    );
  }

  function shouldShowLabel(node: PositionedNode): boolean {
    if (hoveredNodeId === node.paper.id || activeNodeId === node.paper.id) return true;
    if (queryLower && matchesSearch(node.paper)) return true;
    if (labelMode === 'all') return true;
    if (labelMode === 'hover') return node.paper.relation === 'seed';
    return topDegreeIds.has(node.paper.id) || (hoveredNodeId !== null && focusNeighbors.has(node.paper.id));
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

  function handleWheel(event: WheelEvent) {
    event.preventDefault();
    const factor = event.deltaY < 0 ? 1.12 : 0.89;
    zoom = Math.max(0.45, Math.min(2.8, Number((zoom * factor).toFixed(3))));
  }

  function clientToSvgDelta(dx: number, dy: number): { x: number; y: number } {
    if (!svgEl) return { x: dx / zoom, y: dy / zoom };
    const rect = svgEl.getBoundingClientRect();
    const sx = SVG_W / Math.max(1, rect.width);
    const sy = SVG_H / Math.max(1, rect.height);
    return { x: (dx * sx) / zoom, y: (dy * sy) / zoom };
  }

  function handleCanvasPointerDown(event: PointerEvent) {
    if (event.button !== 0) return;
    isPanning = true;
    pointerOrigin = { x: event.clientX, y: event.clientY, px: panX, py: panY };
  }

  function handleNodePointerDown(event: PointerEvent, node: PositionedNode) {
    event.stopPropagation();
    activeNodeId = node.paper.id;
    draggingNodeId = node.paper.id;
    pointerOrigin = { x: event.clientX, y: event.clientY, px: node.x, py: node.y };
  }

  function handlePointerMove(event: PointerEvent) {
    if (draggingNodeId) {
      const d = clientToSvgDelta(event.clientX - pointerOrigin.x, event.clientY - pointerOrigin.y);
      nodeOverrides = {
        ...nodeOverrides,
        [draggingNodeId]: {
          x: Math.max(36, Math.min(SVG_W - 36, pointerOrigin.px + d.x)),
          y: Math.max(36, Math.min(SVG_H - 36, pointerOrigin.py + d.y))
        }
      };
      return;
    }
    if (isPanning) {
      if (!svgEl) return;
      const rect = svgEl.getBoundingClientRect();
      panX = pointerOrigin.px + ((event.clientX - pointerOrigin.x) * SVG_W) / Math.max(1, rect.width);
      panY = pointerOrigin.py + ((event.clientY - pointerOrigin.y) * SVG_H) / Math.max(1, rect.height);
    }
  }

  function handlePointerUp() {
    draggingNodeId = null;
    isPanning = false;
  }

  function close() {
    app.citationGraphOpen = false;
    loadedForItemId = null;
  }

  function shortLabel(paper: GraphPaper): string {
    const first = paper.authors[0]?.split(/\s+/).slice(-1)[0] ?? paper.title.split(/\s+/)[0] ?? 'Paper';
    const clean = first.length > 14 ? `${first.slice(0, 12)}…` : first;
    return `${clean}${paper.year ? ` ${paper.year}` : ''}`;
  }
</script>

{#if app.citationGraphOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-3 backdrop-blur-[1px] sm:p-5">
    <button type="button" aria-label="Close citation graph" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label="OpenAlex citation graph"
      class="relative z-10 flex h-[90vh] max-h-[820px] w-full max-w-6xl flex-col overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] shadow-2xl"
    >
      <!-- Header -->
      <div class="flex items-center justify-between gap-3 border-b border-[var(--border)] px-5 py-3">
        <div class="flex min-w-0 items-center gap-2.5">
          <Network class="h-4 w-4 shrink-0 text-[var(--accent)]" />
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <h2 class="truncate text-sm font-semibold text-[var(--text-primary)]">
                Scholarly Citation Network
              </h2>
              {#if graph}
                <span class="rounded-full bg-[var(--bg-subtle)] px-2 py-0.5 text-[10px] font-medium text-[var(--text-muted)] tabular-nums">
                  {graph.nodes.length} papers · {graph.edges.length} links
                </span>
              {/if}
            </div>
            {#if graph}
              <p class="truncate text-[11px] text-[var(--text-muted)]">{graph.seed.title}</p>
            {:else if selectedItem}
              <p class="truncate text-[11px] text-[var(--text-muted)]">{selectedItem.title}</p>
            {/if}
          </div>
        </div>
        <div class="flex items-center gap-1.5">
          {#if seedHistory.length > 0}
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
              onclick={goBackSeed}
            >
              <ArrowLeft class="h-3 w-3" />
              Back
            </button>
          {/if}
          <button
            type="button"
            aria-label="Close"
            class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
            onclick={close}
          >
            <X class="h-4 w-4" />
          </button>
        </div>
      </div>

      {#if loading}
        <div class="flex flex-1 flex-col items-center justify-center gap-2 text-xs text-[var(--text-muted)]">
          <Loader2 class="h-6 w-6 animate-spin text-[var(--accent)]" />
          <span>Mapping OpenAlex references, co-citations, topics, and venue metrics…</span>
        </div>
      {:else if error}
        <div class="flex flex-1 flex-col items-center justify-center gap-3 px-6 text-center text-xs">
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
        <!-- VOSviewer Control Strip -->
        <div class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg-canvas)] px-4 py-2 text-[11px]">
          <div class="flex flex-wrap items-center gap-1.5">
            <!-- Color Mode -->
            <div class="flex items-center rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-0.5">
              {#each [
                { id: 'cluster', label: 'Clusters' },
                { id: 'year', label: 'Year Overlay' },
                { id: 'relation', label: 'Relation' }
              ] as mode (mode.id)}
                <button
                  type="button"
                  class="rounded px-2 py-0.5 font-medium transition-colors {colorMode === mode.id
                    ? 'bg-[var(--accent)] text-white'
                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
                  onclick={() => (colorMode = mode.id as ColorMode)}
                >
                  {mode.label}
                </button>
              {/each}
            </div>

            <!-- Relation Filter -->
            <div class="flex items-center gap-1">
              {#each [
                { id: 'all', label: 'All' },
                { id: 'reference', label: 'Refs' },
                { id: 'cited_by', label: 'Citing' },
                { id: 'related', label: 'Related' }
              ] as pill (pill.id)}
                <button
                  type="button"
                  class="rounded-md px-2 py-1 font-medium transition-colors {filter === pill.id
                    ? 'bg-[var(--accent-soft)] text-[var(--accent-text)] ring-1 ring-[var(--accent)]/40'
                    : 'border border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
                  onclick={() => (filter = pill.id as RelationFilter)}
                >
                  {pill.label}
                </button>
              {/each}
            </div>

            <button
              type="button"
              class="rounded-md border px-2 py-1 font-medium transition-colors {showInterLinks
                ? 'border-[var(--accent)]/45 bg-[var(--accent-soft)] text-[var(--accent-text)]'
                : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-muted)]'}"
              onclick={() => (showInterLinks = !showInterLinks)}
              title="Toggle co-citation, shared author, and topic links between papers"
            >
              Network links
            </button>

            <div class="flex items-center rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-0.5">
              {#each [
                { id: 'smart', label: 'Smart labels' },
                { id: 'all', label: 'All' },
                { id: 'hover', label: 'Hover' }
              ] as lm (lm.id)}
                <button
                  type="button"
                  class="rounded px-1.5 py-0.5 text-[10px] font-medium {labelMode === lm.id
                    ? 'bg-[var(--bg-subtle)] text-[var(--text-primary)]'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'}"
                  onclick={() => (labelMode = lm.id as LabelMode)}
                >
                  {lm.label}
                </button>
              {/each}
            </div>
          </div>

          <!-- Search + Journal Metrics -->
          <div class="flex flex-wrap items-center gap-2">
            <div class="relative">
              <Search class="pointer-events-none absolute left-2 top-1/2 h-3 w-3 -translate-y-1/2 text-[var(--text-muted)]" />
              <input
                type="text"
                bind:value={nodeQuery}
                placeholder="Find paper, author, topic…"
                class="w-44 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] py-1 pl-6 pr-2 text-[11px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>
            {#if graph.journal_metrics?.estimated_quartile}
              <span class="rounded bg-emerald-500/15 px-1.5 py-0.5 font-semibold text-emerald-700 dark:text-emerald-300">
                {graph.journal_metrics.estimated_quartile}
              </span>
            {/if}
            {#if graph.journal_metrics?.h_index != null}
              <span class="text-[var(--text-secondary)] tabular-nums">
                h:<strong>{graph.journal_metrics.h_index}</strong>
              </span>
            {/if}
          </div>
        </div>

        <div class="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[1fr_300px]">
          <!-- Interactive Pan/Zoom/Drag Network Canvas -->
          <div class="relative min-h-[380px] overflow-hidden bg-[var(--bg-canvas)] select-none">
            <!-- Floating zoom bar -->
            <div class="absolute right-3 top-3 z-10 flex flex-col gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)]/95 p-1 shadow-sm backdrop-blur-sm">
              <button
                type="button"
                aria-label="Zoom in"
                class="rounded p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                onclick={() => (zoom = Math.min(2.8, Number((zoom * 1.18).toFixed(3))))}
              >
                <ZoomIn class="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                aria-label="Zoom out"
                class="rounded p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                onclick={() => (zoom = Math.max(0.45, Number((zoom * 0.85).toFixed(3))))}
              >
                <ZoomOut class="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                aria-label="Reset view"
                title="Reset pan & zoom"
                class="rounded p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                onclick={() => {
                  resetViewport();
                  nodeOverrides = {};
                }}
              >
                <Maximize2 class="h-3.5 w-3.5" />
              </button>
            </div>

            <!-- Year Gradient Overlay Legend -->
            {#if colorMode === 'year'}
              <div class="absolute bottom-3 left-3 z-10 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)]/95 px-3 py-1.5 text-[10px] shadow-sm backdrop-blur-sm">
                <div class="mb-1 flex items-center justify-between gap-6 font-medium text-[var(--text-secondary)] tabular-nums">
                  <span>{yearBounds.min}</span>
                  <span class="text-[var(--text-muted)]">Avg. publication year</span>
                  <span>{yearBounds.max}</span>
                </div>
                <div
                  class="h-2 w-44 rounded-full"
                  style="background: linear-gradient(90deg, rgb(37,99,235), rgb(14,165,164), rgb(16,185,100), rgb(234,179,8));"
                ></div>
              </div>
            {:else}
              <div class="absolute bottom-3 left-3 z-10 flex max-w-[85%] flex-wrap gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)]/90 px-2.5 py-1.5 text-[10px] shadow-sm backdrop-blur-sm">
                {#if colorMode === 'cluster' && (graph.clusters?.length ?? 0) > 0}
                  {#each graph.clusters ?? [] as cl (cl.id)}
                    <button
                      type="button"
                      class="flex items-center gap-1 rounded-full border px-2 py-0.5 transition-colors {activeClusterFilter === cl.id
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)] font-semibold text-[var(--text-primary)]'
                        : 'border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
                      onclick={() =>
                        (activeClusterFilter = activeClusterFilter === cl.id ? null : cl.id)}
                    >
                      <span class="h-2 w-2 rounded-full" style={`background:${clusterColor(cl.id)};`}></span>
                      <span class="max-w-[140px] truncate">{cl.label}</span>
                      <span class="text-[var(--text-muted)] tabular-nums">({cl.count})</span>
                    </button>
                  {/each}
                {:else}
                  <span class="flex items-center gap-1 text-[var(--text-secondary)]"><span class="h-2 w-2 rounded-full bg-[var(--accent)]"></span>Seed</span>
                  <span class="flex items-center gap-1 text-[var(--text-secondary)]"><span class="h-2 w-2 rounded-full bg-[#2563eb]"></span>References</span>
                  <span class="flex items-center gap-1 text-[var(--text-secondary)]"><span class="h-2 w-2 rounded-full bg-[#059669]"></span>Cited by</span>
                  <span class="flex items-center gap-1 text-[var(--text-secondary)]"><span class="h-2 w-2 rounded-full bg-[#d97706]"></span>Related</span>
                {/if}
              </div>
            {/if}

            <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
            <svg
              bind:this={svgEl}
              viewBox={`0 0 ${SVG_W} ${SVG_H}`}
              role="application"
              aria-label="Interactive citation network map"
              class="h-full w-full {isPanning ? 'cursor-grabbing' : 'cursor-grab'}"
              onwheel={handleWheel}
              onpointerdown={handleCanvasPointerDown}
              onpointermove={handlePointerMove}
              onpointerup={handlePointerUp}
              onpointerleave={handlePointerUp}
            >
              <g transform={`translate(${panX + CX * (1 - zoom)}, ${panY + CY * (1 - zoom)}) scale(${zoom})`}>
                <!-- Edges -->
                {#each renderEdges as seg (seg.key)}
                  <path
                    d={seg.d}
                    fill="none"
                    stroke={seg.stroke}
                    stroke-width={seg.strokeWidth}
                    stroke-dasharray={seg.dash}
                    opacity={seg.opacity}
                  />
                {/each}

                <!-- Nodes -->
                {#each renderNodes as rn (rn.node.paper.id)}
                  <g
                    role="button"
                    tabindex="0"
                    aria-label={`${relationLabel(rn.node.paper.relation)}: ${rn.node.paper.title}`}
                    class="cursor-pointer outline-none"
                    opacity={rn.opacity}
                    onpointerdown={(e) => handleNodePointerDown(e, rn.node)}
                    onmouseenter={() => (hoveredNodeId = rn.node.paper.id)}
                    onmouseleave={() => {
                      if (hoveredNodeId === rn.node.paper.id) hoveredNodeId = null;
                    }}
                    onkeydown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        activeNodeId = rn.node.paper.id;
                      }
                    }}
                  >
                    {#if activeNodeId === rn.node.paper.id || hoveredNodeId === rn.node.paper.id}
                      <circle
                        cx={rn.node.x}
                        cy={rn.node.y}
                        r={rn.node.radius + 5}
                        fill={rn.fillCol}
                        opacity="0.18"
                      />
                      <circle
                        cx={rn.node.x}
                        cy={rn.node.y}
                        r={rn.node.radius + 2.5}
                        fill="none"
                        stroke={rn.fillCol}
                        stroke-width="2"
                      />
                    {/if}
                    <circle
                      cx={rn.node.x}
                      cy={rn.node.y}
                      r={rn.node.radius}
                      fill={rn.fillCol}
                      stroke="#ffffff"
                      stroke-width={rn.node.paper.relation === 'seed' ? 2.5 : 1.4}
                    />
                    {#if rn.showLbl}
                      <text
                        x={rn.node.x}
                        y={rn.node.y + rn.node.radius + 12}
                        text-anchor="middle"
                        paint-order="stroke"
                        stroke="var(--bg-canvas)"
                        stroke-width="3.2"
                        stroke-linejoin="round"
                        class="pointer-events-none fill-[var(--text-primary)] {rn.node.paper.relation === 'seed'
                          ? 'text-[11px] font-bold'
                          : 'text-[9.5px] font-medium'}"
                      >
                        {shortLabel(rn.node.paper)}
                      </text>
                    {/if}
                  </g>
                {/each}
              </g>
            </svg>
          </div>

          <!-- Active Node Inspector -->
          <div class="flex flex-col gap-3 overflow-y-auto border-t border-[var(--border)] bg-[var(--bg-surface)] p-4 text-xs lg:border-l lg:border-t-0">
            {#if activePaper}
              <div class="space-y-2.5">
                <div class="flex flex-wrap items-center gap-1.5">
                  <span
                    class="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold text-white"
                    style={`background:${nodeColor(activePaper)};`}
                  >
                    {relationLabel(activePaper.relation)}
                  </span>
                  <span class="rounded bg-[var(--bg-subtle)] px-2 py-0.5 text-[10px] font-medium text-[var(--text-secondary)]">
                    {clusterLabelFor(activePaper.cluster_id)}
                  </span>
                </div>

                <h3 class="font-serif text-sm font-semibold leading-snug text-[var(--text-primary)]">
                  {activePaper.title}
                </h3>

                {#if activePaper.authors.length > 0}
                  <p class="text-[11px] text-[var(--text-secondary)]">
                    {activePaper.authors.join(', ')}
                  </p>
                {/if}

                <div class="grid grid-cols-3 gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-2 text-center tabular-nums">
                  <div>
                    <div class="text-[9px] uppercase tracking-wider text-[var(--text-muted)]">Year</div>
                    <div class="text-xs font-semibold text-[var(--text-primary)]">{activePaper.year ?? '—'}</div>
                  </div>
                  <div>
                    <div class="text-[9px] uppercase tracking-wider text-[var(--text-muted)]">Cited</div>
                    <div class="text-xs font-semibold text-[var(--text-primary)]">{activePaper.cited_by_count.toLocaleString()}</div>
                  </div>
                  <div>
                    <div class="text-[9px] uppercase tracking-wider text-[var(--text-muted)]">Links</div>
                    <div class="text-xs font-semibold text-[var(--text-primary)]">{activePaper.degree ?? 0}</div>
                  </div>
                </div>

                {#if activePaper.topic}
                  <p class="text-[11px] text-[var(--text-secondary)]">
                    <span class="font-medium text-[var(--text-muted)]">Topic:</span>
                    {activePaper.topic}
                  </p>
                {/if}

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

                <div class="space-y-1.5 pt-2">
                  {#if activePaper.relation !== 'seed'}
                    {#if isInLibrary(activePaper)}
                      <div class="flex items-center justify-center gap-1.5 rounded-md border border-emerald-500/35 bg-emerald-500/10 px-2.5 py-1.5 text-[11px] font-medium text-emerald-700 dark:text-emerald-300">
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
                          Adding…
                        {:else}
                          <Plus class="h-3.5 w-3.5" />
                          Add to library
                        {/if}
                      </button>
                    {/if}

                    <button
                      type="button"
                      class="flex w-full items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-3 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                      onclick={() =>
                        loadGraph(activePaper.id, activePaper.doi, activePaper.title, true)}
                    >
                      <Compass class="h-3.5 w-3.5 text-[var(--accent)]" />
                      Expand from this paper
                    </button>
                  {/if}
                </div>
              </div>
            {/if}

            <!-- Edge Link Key -->
            <div class="mt-auto space-y-1 border-t border-[var(--border)] pt-3 text-[10px] text-[var(--text-muted)]">
              <div class="font-semibold uppercase tracking-wider text-[var(--text-secondary)]">Link types</div>
              <div class="flex flex-wrap gap-x-3 gap-y-1">
                <span class="flex items-center gap-1"><span class="inline-block h-0.5 w-3 bg-[var(--border-strong)]"></span>Cites</span>
                <span class="flex items-center gap-1"><span class="inline-block h-0.5 w-3 border-t border-dashed border-sky-500"></span>Co-cited</span>
                <span class="flex items-center gap-1"><span class="inline-block h-0.5 w-3 bg-emerald-500"></span>Topic</span>
                <span class="flex items-center gap-1"><span class="inline-block h-0.5 w-3 bg-violet-500"></span>Author</span>
                <span class="flex items-center gap-1"><span class="inline-block h-0.5 w-3 border-t border-dashed border-amber-500"></span>Related</span>
              </div>
              <p class="pt-1 text-[9.5px] opacity-80">Scroll to zoom · Drag canvas to pan · Drag nodes to arrange</p>
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}
