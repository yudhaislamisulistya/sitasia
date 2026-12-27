<script lang="ts">
  import {
    BarChart3,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ClipboardList,
    Download,
    FileCode,
    FileSpreadsheet,
    GitBranch,
    Loader2,
    Plus,
    Search,
    Sparkles,
    Trash2
  } from 'lucide-svelte';
  import SearchableSelect from './SearchableSelect.svelte';
  import type { Item, SlrDecision, SlrProtocol, SlrRecord, SlrStage } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';
  import {
    computeSlrQaScore,
    downloadTextFile,
    exportSlrMatrixCsv,
    exportSlrMatrixLatex,
    exportSlrMatrixMarkdown,
    formatAuthorsShort,
    getItemSlr
  } from '$lib/utils/format';

  const TIER_OPTIONS = [
    '',
    'Q1',
    'Q2',
    'Q3',
    'Q4',
    'SINTA 1',
    'SINTA 2',
    'SINTA 3',
    'SINTA 4',
    'SINTA 5',
    'SINTA 6'
  ];

  const STAGE_OPTIONS: { value: SlrStage; label: string }[] = [
    { value: 'title_abstract', label: 'Title / Abstract' },
    { value: 'full_text', label: 'Full-text' },
    { value: 'completed', label: 'Completed' }
  ];

  const DECISION_OPTIONS: { value: SlrDecision; label: string }[] = [
    { value: 'unscreened', label: 'Unscreened' },
    { value: 'include', label: 'Include' },
    { value: 'maybe', label: 'Maybe' },
    { value: 'exclude', label: 'Exclude' }
  ];

  const PAGE_SIZE_OPTIONS = [
    { value: '40', label: '40 / page' },
    { value: '80', label: '80 / page' },
    { value: '150', label: '150 / page' },
    { value: '0', label: 'Show all' }
  ];

  function stageLabel(stage?: SlrStage): string {
    return STAGE_OPTIONS.find((o) => o.value === (stage ?? 'title_abstract'))?.label ?? 'Title / Abstract';
  }

  function decisionLabel(decision: SlrDecision): string {
    return DECISION_OPTIONS.find((o) => o.value === decision)?.label ?? decision;
  }

  function defaultProtocol(): SlrProtocol {
    return {
      title: 'Systematic Literature Review Matrix',
      research_questions: ['What methods and architectures are used in the selected studies?'],
      inclusion_criteria: ['Peer-reviewed journal or conference article', 'Directly addresses the research questions'],
      exclusion_criteria: ['Duplicate study', 'Out of scope', 'Full-text unavailable', 'Non-empirical opinion / editorial'],
      qa_criteria: [
        { id: 'qa1', label: 'Clear research objective & problem statement' },
        { id: 'qa2', label: 'Methodology is reproducible & well described' },
        { id: 'qa3', label: 'Evaluation metrics & datasets clearly reported' },
        { id: 'qa4', label: 'Limitations and threats to validity discussed' }
      ],
      custom_columns: []
    };
  }

  let protocol = $state<SlrProtocol>(defaultProtocol());
  let decisionFilter = $state<'all' | SlrDecision>('all');
  let stageFilter = $state<'all' | SlrStage>('all');
  let query = $state('');
  let showPrisma = $state(false);
  let showProtocol = $state(false);
  let showAnalytics = $state(false);
  let activeQaItemId = $state<string | null>(null);
  let selectedIds = $state<string[]>([]);
  let savingId = $state<string | null>(null);
  let aiExtractingId = $state<string | null>(null);
  let prismaSvgEl = $state<SVGSVGElement | null>(null);

  // Pagination & single shared searchable cell picker
  let pageSize = $state<number>(40);
  let currentPage = $state<number>(1);

  interface CellPickerState {
    itemId: string;
    field: 'stage' | 'decision' | 'tier' | 'exclusion';
    currentValue: string;
    options: { value: string; label: string }[];
    title: string;
    style: string;
  }

  let activeCellPicker = $state<CellPickerState | null>(null);
  let cellPickerQuery = $state('');
  let cellPickerSearchEl = $state<HTMLInputElement | null>(null);

  // Protocol builder inputs
  let newRq = $state('');
  let newInclusion = $state('');
  let newExclusion = $state('');
  let newQaLabel = $state('');
  let newColLabel = $state('');

  function protocolStorageKey(wid: string): string {
    return `sitasia.slrProtocol.${wid}`;
  }

  $effect(() => {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    try {
      const raw = localStorage.getItem(protocolStorageKey(wid));
      if (raw) {
        const parsed = JSON.parse(raw) as Partial<SlrProtocol>;
        protocol = {
          title: parsed.title || 'Systematic Literature Review Matrix',
          research_questions: Array.isArray(parsed.research_questions) ? parsed.research_questions : [],
          inclusion_criteria: Array.isArray(parsed.inclusion_criteria) ? parsed.inclusion_criteria : [],
          exclusion_criteria: Array.isArray(parsed.exclusion_criteria) ? parsed.exclusion_criteria : [],
          qa_criteria: Array.isArray(parsed.qa_criteria) ? parsed.qa_criteria : [],
          custom_columns: Array.isArray(parsed.custom_columns) ? parsed.custom_columns : []
        };
      } else {
        protocol = defaultProtocol();
      }
    } catch {
      protocol = defaultProtocol();
    }
  });

  function persistProtocol() {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    try {
      localStorage.setItem(protocolStorageKey(wid), JSON.stringify(protocol));
    } catch {
      // ignore
    }
  }

  const prismaCounts = $derived.by(() => {
    let screened = 0;
    let include = 0;
    let maybe = 0;
    let exclude = 0;
    let fullText = 0;
    const reasons = new Map<string, number>();

    for (const item of app.items) {
      const slr = getItemSlr(item);
      if (slr.decision !== 'unscreened') screened += 1;
      if (slr.stage === 'full_text' || slr.stage === 'completed') fullText += 1;
      if (slr.decision === 'include') include += 1;
      else if (slr.decision === 'maybe') maybe += 1;
      else if (slr.decision === 'exclude') {
        exclude += 1;
        const r = slr.exclusion_reason?.trim() || 'Unspecified';
        reasons.set(r, (reasons.get(r) ?? 0) + 1);
      }
    }

    return {
      identified: app.items.length,
      screened,
      unscreened: app.items.length - screened,
      fullText,
      include,
      maybe,
      exclude,
      progressPct: app.items.length === 0 ? 0 : Math.round((screened / app.items.length) * 100),
      topReasons: Array.from(reasons.entries()).sort((a, b) => b[1] - a[1]).slice(0, 4)
    };
  });

  const analytics = $derived.by(() => {
    if (!showAnalytics) {
      return { yearBars: [] as [number, number][], maxYear: 1, tierBars: [] as [string, number][], maxTier: 1 };
    }
    const years = new Map<number, number>();
    const tiers = new Map<string, number>();
    for (const item of app.items) {
      const slr = getItemSlr(item);
      if (item.year && item.year >= 1980 && item.year <= 2100) {
        years.set(item.year, (years.get(item.year) ?? 0) + 1);
      }
      const tier = slr.sinta_quartile?.trim() || 'Unassigned';
      tiers.set(tier, (tiers.get(tier) ?? 0) + 1);
    }
    const yearBars = Array.from(years.entries()).sort((a, b) => a[0] - b[0]).slice(-10);
    const maxYear = yearBars.reduce((m, [, c]) => Math.max(m, c), 1);
    const tierBars = Array.from(tiers.entries()).sort((a, b) => b[1] - a[1]).slice(0, 8);
    const maxTier = tierBars.reduce((m, [, c]) => Math.max(m, c), 1);
    return { yearBars, maxYear, tierBars, maxTier };
  });

  const rows = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return app.items
      .map((item) => {
        const slr = getItemSlr(item);
        return {
          item,
          slr,
          qa: computeSlrQaScore(slr, protocol.qa_criteria)
        };
      })
      .filter(({ item, slr }) => {
        if (decisionFilter !== 'all' && slr.decision !== decisionFilter) return false;
        if (stageFilter !== 'all' && (slr.stage ?? 'title_abstract') !== stageFilter) return false;
        if (!q) return true;
        const customVals = Object.values(slr.custom_fields ?? {}).join(' ');
        const hay = `${item.title} ${formatAuthorsShort(item.authors)} ${item.venue ?? ''} ${slr.method ?? ''} ${slr.dataset ?? ''} ${slr.metric ?? ''} ${slr.gap ?? ''} ${slr.exclusion_reason ?? ''} ${slr.sinta_quartile ?? ''} ${customVals}`.toLowerCase();
        return hay.includes(q);
      });
  });

  const totalPages = $derived(pageSize === 0 ? 1 : Math.max(1, Math.ceil(rows.length / pageSize)));
  const visibleRows = $derived(
    pageSize === 0 ? rows : rows.slice((currentPage - 1) * pageSize, currentPage * pageSize)
  );
  const pageStart = $derived(rows.length === 0 ? 0 : pageSize === 0 ? 1 : (currentPage - 1) * pageSize + 1);
  const pageEnd = $derived(pageSize === 0 ? rows.length : Math.min(rows.length, currentPage * pageSize));

  $effect(() => {
    void decisionFilter;
    void stageFilter;
    void query;
    void pageSize;
    currentPage = 1;
  });

  $effect(() => {
    if (currentPage > totalPages) {
      currentPage = totalPages;
    }
  });

  const filteredCellPickerOptions = $derived.by(() => {
    if (!activeCellPicker) return [];
    const q = cellPickerQuery.trim().toLowerCase();
    if (!q) return activeCellPicker.options;
    return activeCellPicker.options.filter(
      (opt) => opt.label.toLowerCase().includes(q) || opt.value.toLowerCase().includes(q)
    );
  });

  function openCellPicker(
    event: MouseEvent,
    itemId: string,
    field: CellPickerState['field'],
    currentValue: string,
    title: string,
    options: { value: string; label: string }[]
  ) {
    const trigger = event.currentTarget as HTMLElement | null;
    if (!trigger || typeof window === 'undefined') return;
    const rect = trigger.getBoundingClientRect();
    const minWidth = Math.max(rect.width, 190);
    const maxMenuHeight = 264;
    const spaceBelow = window.innerHeight - rect.bottom - 8;
    const spaceAbove = rect.top - 8;
    const openUpward = spaceBelow < 180 && spaceAbove > spaceBelow;
    const available = Math.max(120, Math.min(maxMenuHeight, openUpward ? spaceAbove : spaceBelow));
    let left = rect.left;
    if (left + minWidth > window.innerWidth - 8) {
      left = Math.max(8, window.innerWidth - minWidth - 8);
    }
    const style = openUpward
      ? `left:${Math.round(left)}px;bottom:${Math.round(window.innerHeight - rect.top + 4)}px;width:${Math.round(minWidth)}px;max-height:${Math.round(available)}px;`
      : `left:${Math.round(left)}px;top:${Math.round(rect.bottom + 4)}px;width:${Math.round(minWidth)}px;max-height:${Math.round(available)}px;`;

    cellPickerQuery = '';
    activeCellPicker = { itemId, field, currentValue, options, title, style };
    queueMicrotask(() => {
      cellPickerSearchEl?.focus();
    });
  }

  function closeCellPicker() {
    activeCellPicker = null;
    cellPickerQuery = '';
  }

  function selectCellPickerOption(val: string) {
    const picker = activeCellPicker;
    closeCellPicker();
    if (!picker) return;
    const item = app.itemsById.get(picker.itemId);
    if (!item) return;
    if (picker.field === 'stage') {
      void patchSlr(item, { stage: val as SlrStage });
    } else if (picker.field === 'decision') {
      void patchSlr(item, { decision: val as SlrDecision });
    } else if (picker.field === 'tier') {
      void patchSlr(item, { sinta_quartile: val });
    } else if (picker.field === 'exclusion' && val) {
      void patchSlr(item, { exclusion_reason: val });
    }
  }

  $effect(() => {
    if (!activeCellPicker || typeof window === 'undefined') return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        closeCellPicker();
      }
    };
    const onResize = () => closeCellPicker();
    const onScroll = (event: Event) => {
      const target = event.target as HTMLElement | null;
      if (target?.closest('[data-slr-cell-picker]')) return;
      closeCellPicker();
    };
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('resize', onResize);
    window.addEventListener('scroll', onScroll, true);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('resize', onResize);
      window.removeEventListener('scroll', onScroll, true);
    };
  });

  const selectedSet = $derived(new Set(selectedIds));
  const allVisibleSelected = $derived(rows.length > 0 && rows.every((r) => selectedSet.has(r.item.id)));

  function toggleRowSelected(id: string) {
    selectedIds = selectedIds.includes(id) ? selectedIds.filter((x) => x !== id) : [...selectedIds, id];
  }

  function toggleAllVisible() {
    if (allVisibleSelected) {
      const drop = new Set(rows.map((r) => r.item.id));
      selectedIds = selectedIds.filter((id) => !drop.has(id));
    } else {
      selectedIds = Array.from(new Set([...selectedIds, ...rows.map((r) => r.item.id)]));
    }
  }

  async function patchSlr(item: Item, partial: Partial<SlrRecord>) {
    const current = getItemSlr(item);
    const nextSlr: SlrRecord = { ...current, ...partial };
    savingId = item.id;
    try {
      await app.updateItem(item.id, {
        extra_json: {
          ...item.extra_json,
          slr: nextSlr
        }
      });
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to update SLR field', 'error');
    } finally {
      savingId = null;
    }
  }

  async function patchCustomField(item: Item, colId: string, value: string) {
    const current = getItemSlr(item);
    const nextCustom = { ...(current.custom_fields ?? {}), [colId]: value };
    await patchSlr(item, { custom_fields: nextCustom });
  }

  async function setQaCriterion(item: Item, qaId: string, score: 0 | 0.5 | 1) {
    const current = getItemSlr(item);
    const nextScores = { ...(current.qa_scores ?? {}), [qaId]: score };
    await patchSlr(item, { qa_scores: nextScores });
  }

  async function bulkPatchSlr(partial: Partial<SlrRecord>, label: string) {
    if (selectedIds.length === 0) return;
    for (const id of selectedIds) {
      const item = app.itemsById.get(id);
      if (item) await patchSlr(item, partial);
    }
    app.notify(`Updated ${selectedIds.length} paper(s): ${label}`, 'success');
  }

  async function aiExtractRow(item: Item) {
    if (!app.activeWorkspaceId || aiExtractingId) return;
    aiExtractingId = item.id;
    try {
      const summary = await app.api.summarizePaperAi(
        app.activeWorkspaceId,
        item.id,
        app.aiConfig,
        false
      );
      await patchSlr(item, {
        method: summary.method,
        dataset: summary.dataset,
        findings: summary.results,
        gap: summary.limitations
      });
      app.notify(`AI extracted SLR fields for "${item.title.slice(0, 36)}…"`, 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'AI extraction failed (check AI settings)', 'error');
    } finally {
      aiExtractingId = null;
    }
  }

  function downloadPrismaSvg() {
    if (!prismaSvgEl) return;
    const serialized = new XMLSerializer().serializeToString(prismaSvgEl);
    downloadTextFile(
      'sitasia-prisma-2020.svg',
      `<?xml version="1.0" encoding="UTF-8"?>\n${serialized}`,
      'image/svg+xml;charset=utf-8'
    );
    app.notify('Downloaded sitasia-prisma-2020.svg', 'success');
  }

  function exportCsv() {
    const csv = exportSlrMatrixCsv(rows.map((r) => r.item), protocol);
    downloadTextFile('sitasia-slr-matrix.csv', csv, 'text/csv;charset=utf-8');
    app.notify('Exported sitasia-slr-matrix.csv', 'success');
  }

  function exportMd() {
    const md = exportSlrMatrixMarkdown(rows.map((r) => r.item), protocol);
    downloadTextFile('sitasia-slr-matrix.md', md, 'text/markdown;charset=utf-8');
    app.notify('Exported sitasia-slr-matrix.md', 'success');
  }

  function exportTex() {
    const tex = exportSlrMatrixLatex(rows.map((r) => r.item), protocol);
    downloadTextFile('sitasia-slr-matrix.tex', tex, 'application/x-tex;charset=utf-8');
    app.notify('Exported sitasia-slr-matrix.tex', 'success');
  }

  function makeId(prefix: string): string {
    return `${prefix}_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
  }
</script>

<section class="flex min-h-0 flex-1 flex-col bg-[var(--bg-canvas)]" aria-label="SLR Comparison Matrix">
  <!-- Header & Action Toolbar -->
  <div class="border-b border-[var(--border)] bg-[var(--bg-surface)] px-4 py-3 space-y-2.5">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex flex-wrap items-center gap-2 text-xs">
        <h1 class="mr-2 font-serif text-base font-semibold text-[var(--text-primary)]">
          SLR &amp; PRISMA Matrix
        </h1>
        <span class="rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-1 tabular-nums text-[var(--text-secondary)]">
          Identified: <strong class="text-[var(--text-primary)]">{prismaCounts.identified}</strong>
        </span>
        <span class="rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-1 tabular-nums text-[var(--text-secondary)]">
          Screened: <strong class="text-[var(--text-primary)]">{prismaCounts.screened}</strong> ({prismaCounts.progressPct}%)
        </span>
        <span class="rounded-md border border-emerald-500/35 bg-emerald-500/10 px-2 py-1 tabular-nums text-emerald-700 dark:text-emerald-300">
          Included: <strong>{prismaCounts.include}</strong>
        </span>
        <span class="rounded-md border border-amber-500/35 bg-amber-500/10 px-2 py-1 tabular-nums text-amber-700 dark:text-amber-300">
          Maybe: <strong>{prismaCounts.maybe}</strong>
        </span>
        <span class="rounded-md border border-red-500/35 bg-red-500/10 px-2 py-1 tabular-nums text-red-700 dark:text-red-300">
          Excluded: <strong>{prismaCounts.exclude}</strong>
        </span>
      </div>

      <div class="flex flex-wrap items-center gap-1.5 text-xs">
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 font-medium transition-colors {showProtocol
            ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'}"
          onclick={() => (showProtocol = !showProtocol)}
        >
          <ClipboardList class="h-3.5 w-3.5" />
          Protocol &amp; Columns
        </button>
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 font-medium transition-colors {showAnalytics
            ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'}"
          onclick={() => (showAnalytics = !showAnalytics)}
        >
          <BarChart3 class="h-3.5 w-3.5" />
          Analytics
        </button>
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 font-medium transition-colors {showPrisma
            ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'}"
          onclick={() => (showPrisma = !showPrisma)}
        >
          <GitBranch class="h-3.5 w-3.5" />
          PRISMA
        </button>
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          onclick={exportCsv}
        >
          <FileSpreadsheet class="h-3.5 w-3.5" />
          CSV
        </button>
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          onclick={exportTex}
        >
          <FileCode class="h-3.5 w-3.5" />
          LaTeX
        </button>
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-2.5 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
          onclick={exportMd}
        >
          <Download class="h-3.5 w-3.5" />
          Markdown
        </button>
      </div>
    </div>

    <!-- Collapsible Protocol & Custom Columns Panel -->
    {#if showProtocol}
      <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3.5 text-xs space-y-3">
        <div class="flex flex-wrap items-center gap-2">
          <label for="slr-protocol-title" class="font-semibold text-[var(--text-secondary)]">Review Title</label>
          <input
            id="slr-protocol-title"
            type="text"
            bind:value={protocol.title}
            onblur={persistProtocol}
            class="box-border h-[30px] min-w-[240px] flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
        </div>

        <div class="grid gap-3 md:grid-cols-2 xl:grid-cols-4">
          <!-- RQs -->
          <div class="space-y-1.5">
            <div class="font-semibold text-[var(--text-secondary)]">Research Questions</div>
            <ul class="space-y-1">
              {#each protocol.research_questions as rq, idx (idx)}
                <li class="flex items-start justify-between gap-1 rounded bg-[var(--bg-surface)] px-2 py-1 text-[11px]">
                  <span><strong>RQ{idx + 1}:</strong> {rq}</span>
                  <button
                    type="button"
                    aria-label="Remove RQ"
                    onclick={() => {
                      protocol.research_questions = protocol.research_questions.filter((_, i) => i !== idx);
                      persistProtocol();
                    }}
                    class="text-[var(--text-muted)] hover:text-[var(--danger)]"
                  >
                    <Trash2 class="h-3 w-3" />
                  </button>
                </li>
              {/each}
            </ul>
            <form
              onsubmit={(e) => {
                e.preventDefault();
                if (!newRq.trim()) return;
                protocol.research_questions = [...protocol.research_questions, newRq.trim()];
                newRq = '';
                persistProtocol();
              }}
              class="flex gap-1"
            >
              <input type="text" bind:value={newRq} placeholder="Add RQ…" class="box-border h-[28px] min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-[11px]" />
              <button type="submit" class="box-border h-[28px] rounded bg-[var(--accent)] px-2 text-white"><Plus class="h-3 w-3" /></button>
            </form>
          </div>

          <!-- Inclusion / Exclusion Criteria -->
          <div class="space-y-1.5">
            <div class="font-semibold text-[var(--text-secondary)]">Exclusion Criteria</div>
            <ul class="space-y-1">
              {#each protocol.exclusion_criteria as ec, idx (idx)}
                <li class="flex items-center justify-between gap-1 rounded bg-[var(--bg-surface)] px-2 py-1 text-[11px]">
                  <span class="truncate"><strong>EC{idx + 1}:</strong> {ec}</span>
                  <button
                    type="button"
                    aria-label="Remove exclusion criterion"
                    onclick={() => {
                      protocol.exclusion_criteria = protocol.exclusion_criteria.filter((_, i) => i !== idx);
                      persistProtocol();
                    }}
                    class="text-[var(--text-muted)] hover:text-[var(--danger)]"
                  >
                    <Trash2 class="h-3 w-3" />
                  </button>
                </li>
              {/each}
            </ul>
            <form
              onsubmit={(e) => {
                e.preventDefault();
                if (!newExclusion.trim()) return;
                protocol.exclusion_criteria = [...protocol.exclusion_criteria, newExclusion.trim()];
                newExclusion = '';
                persistProtocol();
              }}
              class="flex gap-1"
            >
              <input type="text" bind:value={newExclusion} placeholder="Add exclusion reason…" class="box-border h-[28px] min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-[11px]" />
              <button type="submit" class="box-border h-[28px] rounded bg-[var(--accent)] px-2 text-white"><Plus class="h-3 w-3" /></button>
            </form>
            <form
              onsubmit={(e) => {
                e.preventDefault();
                if (!newInclusion.trim()) return;
                protocol.inclusion_criteria = [...protocol.inclusion_criteria, newInclusion.trim()];
                newInclusion = '';
                persistProtocol();
              }}
              class="flex gap-1 pt-1"
            >
              <input type="text" bind:value={newInclusion} placeholder="Add inclusion rule ({protocol.inclusion_criteria.length})…" class="box-border h-[28px] min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-[11px]" />
              <button type="submit" class="box-border h-[28px] rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2"><Plus class="h-3 w-3" /></button>
            </form>
          </div>

          <!-- QA Checklist Criteria -->
          <div class="space-y-1.5">
            <div class="font-semibold text-[var(--text-secondary)]">Quality Assessment (QA)</div>
            <ul class="space-y-1">
              {#each protocol.qa_criteria as qa (qa.id)}
                <li class="flex items-center justify-between gap-1 rounded bg-[var(--bg-surface)] px-2 py-1 text-[11px]">
                  <span class="truncate">{qa.label}</span>
                  <button
                    type="button"
                    aria-label="Remove QA item"
                    onclick={() => {
                      protocol.qa_criteria = protocol.qa_criteria.filter((x) => x.id !== qa.id);
                      persistProtocol();
                    }}
                    class="text-[var(--text-muted)] hover:text-[var(--danger)]"
                  >
                    <Trash2 class="h-3 w-3" />
                  </button>
                </li>
              {/each}
            </ul>
            <form
              onsubmit={(e) => {
                e.preventDefault();
                if (!newQaLabel.trim()) return;
                protocol.qa_criteria = [...protocol.qa_criteria, { id: makeId('qa'), label: newQaLabel.trim() }];
                newQaLabel = '';
                persistProtocol();
              }}
              class="flex gap-1"
            >
              <input type="text" bind:value={newQaLabel} placeholder="Add QA question…" class="box-border h-[28px] min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-[11px]" />
              <button type="submit" class="box-border h-[28px] rounded bg-[var(--accent)] px-2 text-white"><Plus class="h-3 w-3" /></button>
            </form>
          </div>

          <!-- Custom Extraction Columns -->
          <div class="space-y-1.5">
            <div class="font-semibold text-[var(--text-secondary)]">Custom Extraction Columns</div>
            {#if protocol.custom_columns.length === 0}
              <p class="text-[11px] text-[var(--text-muted)]">Add custom columns like Architecture, Hardware, or Domain.</p>
            {:else}
              <ul class="space-y-1">
                {#each protocol.custom_columns as col (col.id)}
                  <li class="flex items-center justify-between gap-1 rounded bg-[var(--bg-surface)] px-2 py-1 text-[11px]">
                    <span class="truncate">{col.label}</span>
                    <button
                      type="button"
                      aria-label={`Remove ${col.label}`}
                      onclick={() => {
                        protocol.custom_columns = protocol.custom_columns.filter((c) => c.id !== col.id);
                        persistProtocol();
                      }}
                      class="text-[var(--text-muted)] hover:text-[var(--danger)]"
                    >
                      <Trash2 class="h-3 w-3" />
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
            <form
              onsubmit={(e) => {
                e.preventDefault();
                if (!newColLabel.trim()) return;
                protocol.custom_columns = [...protocol.custom_columns, { id: makeId('col'), label: newColLabel.trim() }];
                newColLabel = '';
                persistProtocol();
              }}
              class="flex gap-1"
            >
              <input type="text" bind:value={newColLabel} placeholder="Add column…" class="box-border h-[28px] min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-[11px]" />
              <button type="submit" class="box-border h-[28px] rounded bg-[var(--accent)] px-2 text-white"><Plus class="h-3 w-3" /></button>
            </form>
          </div>
        </div>
      </div>
    {/if}

    <!-- Collapsible Analytics Panel -->
    {#if showAnalytics}
      <div class="grid gap-3 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3.5 text-xs md:grid-cols-2">
        <div>
          <div class="mb-2 flex items-center justify-between text-[11px] font-semibold text-[var(--text-secondary)]">
            <span>Publications by Year</span>
            <span>Screening {prismaCounts.progressPct}% done</span>
          </div>
          <div class="mb-2.5 h-1.5 w-full overflow-hidden rounded-full bg-black/10 dark:bg-white/10">
            <div class="h-full rounded-full bg-[var(--accent)]" style={`width: ${prismaCounts.progressPct}%;`}></div>
          </div>
          {#if analytics.yearBars.length === 0}
            <p class="text-[11px] text-[var(--text-muted)]">No publication years recorded.</p>
          {:else}
            <div class="flex h-24 items-end gap-2">
              {#each analytics.yearBars as [yr, count] (yr)}
                <div class="flex flex-1 flex-col items-center gap-1">
                  <span class="tabular-nums text-[10px] text-[var(--text-muted)]">{count}</span>
                  <div
                    class="w-full max-w-[34px] rounded-t bg-[var(--accent)]"
                    style={`height: ${Math.max(6, Math.round((count / analytics.maxYear) * 58))}px;`}
                  ></div>
                  <span class="tabular-nums text-[10px] text-[var(--text-secondary)]">{yr}</span>
                </div>
              {/each}
            </div>
          {/if}
        </div>

        <div>
          <div class="mb-2 text-[11px] font-semibold text-[var(--text-secondary)]">Quartile / SINTA Distribution</div>
          <div class="space-y-1.5">
            {#each analytics.tierBars as [tier, count] (tier)}
              <div class="flex items-center gap-2 text-[11px]">
                <span class="w-20 shrink-0 truncate text-[var(--text-secondary)]">{tier}</span>
                <div class="h-2 flex-1 overflow-hidden rounded-full bg-black/10 dark:bg-white/10">
                  <div
                    class="h-full rounded-full bg-emerald-600 dark:bg-emerald-400"
                    style={`width: ${Math.round((count / analytics.maxTier) * 100)}%;`}
                  ></div>
                </div>
                <span class="w-7 text-right tabular-nums text-[var(--text-muted)]">{count}</span>
              </div>
            {/each}
          </div>
        </div>
      </div>
    {/if}

    <!-- PRISMA 2020 Flow Diagram -->
    {#if showPrisma}
      <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
        <div class="mb-2 flex justify-end">
          <button
            type="button"
            onclick={downloadPrismaSvg}
            class="inline-flex items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          >
            <Download class="h-3 w-3" />
            Download PRISMA SVG
          </button>
        </div>
        <div class="overflow-x-auto">
          <svg
            bind:this={prismaSvgEl}
            viewBox="0 0 760 220"
            class="mx-auto h-[210px] w-full max-w-[760px]"
            role="img"
            aria-label="PRISMA 2020 flow diagram"
          >
            <defs>
              <marker id="prisma-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
                <path d="M 0 0 L 10 5 L 0 10 z" fill="#64748b" />
              </marker>
            </defs>

            <rect x="20" y="18" width="210" height="52" rx="8" fill="#ffffff" stroke="#0e5a5f" stroke-width="1.5" />
            <text x="125" y="39" text-anchor="middle" fill="#121a20" font-size="12" font-weight="600">Records Identified</text>
            <text x="125" y="57" text-anchor="middle" fill="#0e5a5f" font-size="13" font-weight="700">n = {prismaCounts.identified}</text>

            <line x1="125" y1="70" x2="125" y2="96" stroke="#64748b" stroke-width="1.5" marker-end="url(#prisma-arrow)" />

            <rect x="20" y="98" width="210" height="52" rx="8" fill="#ffffff" stroke="#94a3b8" stroke-width="1.5" />
            <text x="125" y="119" text-anchor="middle" fill="#121a20" font-size="12" font-weight="600">Records Screened</text>
            <text x="125" y="137" text-anchor="middle" fill="#475569" font-size="11.5">n = {prismaCounts.screened} (pending: {prismaCounts.unscreened})</text>

            <line x1="230" y1="124" x2="430" y2="124" stroke="#64748b" stroke-width="1.5" marker-end="url(#prisma-arrow)" />
            <rect x="434" y="88" width="300" height="72" rx="8" fill="#ffffff" stroke="#dc2626" stroke-width="1.5" />
            <text x="584" y="110" text-anchor="middle" fill="#b91c1c" font-size="12" font-weight="600">Excluded (n = {prismaCounts.exclude})</text>
            {#if prismaCounts.topReasons.length === 0}
              <text x="584" y="131" text-anchor="middle" fill="#64748b" font-size="11">No exclusion reasons recorded</text>
            {:else}
              <text x="584" y="131" text-anchor="middle" fill="#334155" font-size="10.5">
                {prismaCounts.topReasons.slice(0, 2).map(([r, c]) => `${r} (${c})`).join(' · ')}
              </text>
              {#if prismaCounts.topReasons.length > 2}
                <text x="584" y="147" text-anchor="middle" fill="#334155" font-size="10.5">
                  {prismaCounts.topReasons.slice(2, 4).map(([r, c]) => `${r} (${c})`).join(' · ')}
                </text>
              {/if}
            {/if}

            <line x1="125" y1="150" x2="125" y2="164" stroke="#64748b" stroke-width="1.5" />
            <line x1="125" y1="164" x2="290" y2="164" stroke="#64748b" stroke-width="1.5" marker-end="url(#prisma-arrow)" />

            <rect x="20" y="164" width="210" height="44" rx="8" fill="#ffffff" stroke="#059669" stroke-width="1.5" />
            <text x="125" y="191" text-anchor="middle" fill="#047857" font-size="12" font-weight="600">Included Studies: n = {prismaCounts.include}</text>

            <rect x="294" y="164" width="190" height="44" rx="8" fill="#ffffff" stroke="#d97706" stroke-width="1.5" />
            <text x="389" y="191" text-anchor="middle" fill="#b45309" font-size="12" font-weight="600">Maybe / Full-text: n = {prismaCounts.maybe}</text>
          </svg>
        </div>
      </div>
    {/if}

    <!-- Filters Bar -->
    <div class="flex flex-wrap items-center justify-between gap-2 text-xs">
      <div class="flex flex-wrap items-center gap-1.5">
        {#each [
          { id: 'all', label: 'All' },
          { id: 'unscreened', label: 'Unscreened' },
          { id: 'include', label: 'Include' },
          { id: 'maybe', label: 'Maybe' },
          { id: 'exclude', label: 'Exclude' }
        ] as pill (pill.id)}
          <button
            type="button"
            class="rounded-md px-2.5 py-1 font-medium transition-colors {decisionFilter === pill.id
              ? 'bg-[var(--accent)] text-white'
              : 'border border-[var(--border)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
            onclick={() => (decisionFilter = pill.id as 'all' | SlrDecision)}
          >
            {pill.label}
          </button>
        {/each}

        <SearchableSelect
          ariaLabel="Filter by screening stage"
          size="sm"
          value={stageFilter}
          options={[
            { value: 'all', label: 'All stages' },
            ...STAGE_OPTIONS
          ]}
          searchPlaceholder="Stage…"
          class="w-[138px]"
          onchange={(v) => (stageFilter = v as 'all' | SlrStage)}
        />
      </div>

      <div class="relative w-full max-w-xs">
        <Search class="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-[var(--text-muted)]" />
        <input
          type="search"
          bind:value={query}
          placeholder="Filter by title, method, dataset, tier…"
          aria-label="Filter SLR matrix"
          class="box-border h-[30px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] pl-8 pr-2.5 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
        />
      </div>
    </div>
  </div>

  <!-- Bulk Screening Bar -->
  {#if selectedIds.length > 0}
    <div class="flex flex-wrap items-center gap-2 border-b border-[var(--accent)]/30 bg-[var(--accent-soft)]/70 px-4 py-2 text-[11px]">
      <span class="font-semibold text-[var(--accent-text)]">{selectedIds.length} selected</span>
      <SearchableSelect
        ariaLabel="Bulk set decision"
        size="sm"
        value=""
        placeholder="Set decision…"
        options={[
          { value: 'include', label: 'Include' },
          { value: 'maybe', label: 'Maybe' },
          { value: 'exclude', label: 'Exclude' },
          { value: 'unscreened', label: 'Unscreened' }
        ]}
        class="w-[132px]"
        onchange={(v) => {
          if (v) void bulkPatchSlr({ decision: v as SlrDecision }, `decision = ${v}`);
        }}
      />
      <SearchableSelect
        ariaLabel="Bulk set stage"
        size="sm"
        value=""
        placeholder="Set stage…"
        options={STAGE_OPTIONS}
        class="w-[138px]"
        onchange={(v) => {
          if (v) void bulkPatchSlr({ stage: v as SlrStage }, `stage = ${v}`);
        }}
      />
      <SearchableSelect
        ariaLabel="Bulk set tier"
        size="sm"
        value=""
        placeholder="Set tier…"
        options={TIER_OPTIONS.filter(Boolean).map((opt) => ({ value: opt, label: opt }))}
        class="w-[116px]"
        onchange={(v) => {
          if (v) void bulkPatchSlr({ sinta_quartile: v }, `tier = ${v}`);
        }}
      />
      <button
        type="button"
        onclick={() => (selectedIds = [])}
        class="ml-auto font-medium text-[var(--text-secondary)] hover:underline"
      >
        Clear
      </button>
    </div>
  {/if}

  <!-- Matrix Table -->
  <div class="min-h-0 flex-1 overflow-auto">
    {#if rows.length === 0}
      <div class="flex h-48 flex-col items-center justify-center px-6 text-center text-xs text-[var(--text-muted)]">
        No references match the current SLR filter.
      </div>
    {:else}
      <table class="w-full min-w-[1360px] border-collapse text-left text-xs">
        <thead class="sticky top-0 z-10 border-b border-[var(--border)] bg-[var(--bg-subtle)] text-[11px] font-semibold text-[var(--text-secondary)]">
          <tr>
            <th class="w-9 px-2 py-2 text-center">
              <input
                type="checkbox"
                checked={allVisibleSelected}
                onchange={toggleAllVisible}
                aria-label="Select all SLR rows"
                class="h-3.5 w-3.5 accent-[var(--accent)]"
              />
            </th>
            <th class="w-[240px] px-2.5 py-2">Paper</th>
            <th class="w-[126px] px-2 py-2">Stage</th>
            <th class="w-[118px] px-2 py-2">Decision</th>
            <th class="w-[96px] px-2 py-2">Tier / SINTA</th>
            <th class="w-[82px] px-2 py-2 text-center">QA</th>
            <th class="w-[148px] px-2 py-2">Method</th>
            <th class="w-[130px] px-2 py-2">Dataset</th>
            <th class="w-[112px] px-2 py-2">Metric</th>
            <th class="w-[160px] px-2 py-2">Gap / Findings</th>
            <th class="w-[156px] px-2 py-2">Exclusion Reason</th>
            {#each protocol.custom_columns as col (col.id)}
              <th class="w-[140px] px-2 py-2">{col.label}</th>
            {/each}
            <th class="w-[74px] px-2 py-2 text-center">AI</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-[var(--border)] bg-[var(--bg-surface)]">
          {#each visibleRows as row (row.item.id)}
            <tr class="align-top transition-colors hover:bg-[var(--bg-hover)]/45 {savingId === row.item.id ? 'opacity-75' : ''}">
              <td class="px-2 py-2.5 text-center">
                <input
                  type="checkbox"
                  checked={selectedSet.has(row.item.id)}
                  onchange={() => toggleRowSelected(row.item.id)}
                  aria-label={`Select ${row.item.title}`}
                  class="h-3.5 w-3.5 accent-[var(--accent)]"
                />
              </td>

              <td class="px-2.5 py-2">
                <button
                  type="button"
                  class="line-clamp-2 text-left font-serif text-[13px] font-semibold text-[var(--text-primary)] hover:text-[var(--accent)] hover:underline"
                  onclick={() => {
                    app.activeTabId = 'library';
                    void app.selectItem(row.item.id, { openDrawer: true });
                  }}
                >
                  {row.item.title}
                </button>
                <div class="mt-0.5 flex flex-wrap items-center gap-1.5 text-[10px] text-[var(--text-muted)]">
                  <span>{formatAuthorsShort(row.item.authors)}</span>
                  {#if row.item.year}<span class="tabular-nums">({row.item.year})</span>{/if}
                  {#if row.item.extra_json?.retracted === true}
                    <span class="rounded bg-red-500/15 px-1 py-0.5 font-semibold uppercase text-red-700 dark:text-red-300">
                      Retracted
                    </span>
                  {/if}
                </div>
              </td>

              <td class="px-2 py-2">
                <button
                  type="button"
                  aria-label={`Stage for ${row.item.title}`}
                  onclick={(e) =>
                    openCellPicker(
                      e,
                      row.item.id,
                      'stage',
                      row.slr.stage ?? 'title_abstract',
                      'Select stage',
                      STAGE_OPTIONS
                    )}
                  class="box-border inline-flex h-[30px] w-full items-center justify-between gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-left text-[11px] text-[var(--text-primary)] hover:border-[var(--border-strong)] focus:border-[var(--accent)] focus:outline-none"
                >
                  <span class="truncate">{stageLabel(row.slr.stage)}</span>
                  <ChevronDown class="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                </button>
              </td>

              <td class="px-2 py-2">
                <button
                  type="button"
                  aria-label={`SLR decision for ${row.item.title}`}
                  onclick={(e) =>
                    openCellPicker(
                      e,
                      row.item.id,
                      'decision',
                      row.slr.decision,
                      'Select decision',
                      DECISION_OPTIONS
                    )}
                  class="box-border inline-flex h-[30px] w-full items-center justify-between gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-left text-[11px] text-[var(--text-primary)] hover:border-[var(--border-strong)] focus:border-[var(--accent)] focus:outline-none"
                >
                  <span class="truncate">{decisionLabel(row.slr.decision)}</span>
                  <ChevronDown class="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                </button>
              </td>

              <td class="px-2 py-2">
                <button
                  type="button"
                  aria-label={`Tier for ${row.item.title}`}
                  onclick={(e) =>
                    openCellPicker(
                      e,
                      row.item.id,
                      'tier',
                      row.slr.sinta_quartile ?? '',
                      'Select tier / SINTA',
                      TIER_OPTIONS.map((opt) => ({ value: opt, label: opt || '—' }))
                    )}
                  class="box-border inline-flex h-[30px] w-full items-center justify-between gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-left text-[11px] text-[var(--text-primary)] hover:border-[var(--border-strong)] focus:border-[var(--accent)] focus:outline-none"
                >
                  <span class="truncate">{row.slr.sinta_quartile || '—'}</span>
                  <ChevronDown class="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                </button>
              </td>

              <td class="px-2 py-2 text-center">
                <button
                  type="button"
                  onclick={() => (activeQaItemId = activeQaItemId === row.item.id ? null : row.item.id)}
                  class="rounded border px-2 py-1 tabular-nums text-[10.5px] font-semibold transition-colors {row.qa.percent >= 75
                    ? 'border-emerald-500/40 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300'
                    : row.qa.score > 0
                      ? 'border-amber-500/40 bg-amber-500/10 text-amber-700 dark:text-amber-300'
                      : 'border-[var(--border)] bg-[var(--bg-canvas)] text-[var(--text-muted)]'}"
                  title="Open Quality Assessment checklist"
                >
                  {row.qa.percent}%
                </button>
              </td>

              <td class="px-2 py-2">
                <input
                  type="text"
                  value={row.slr.method ?? ''}
                  placeholder="e.g. Transformer"
                  onblur={(e) => {
                    const v = (e.currentTarget as HTMLInputElement).value;
                    if (v !== (row.slr.method ?? '')) void patchSlr(row.item, { method: v });
                  }}
                  class="w-full rounded border border-transparent bg-transparent px-1.5 py-1 text-[11px] text-[var(--text-primary)] hover:border-[var(--border)] focus:border-[var(--accent)] focus:bg-[var(--bg-canvas)] focus:outline-none"
                />
              </td>

              <td class="px-2 py-2">
                <input
                  type="text"
                  value={row.slr.dataset ?? ''}
                  placeholder="e.g. WMT-14"
                  onblur={(e) => {
                    const v = (e.currentTarget as HTMLInputElement).value;
                    if (v !== (row.slr.dataset ?? '')) void patchSlr(row.item, { dataset: v });
                  }}
                  class="w-full rounded border border-transparent bg-transparent px-1.5 py-1 text-[11px] text-[var(--text-primary)] hover:border-[var(--border)] focus:border-[var(--accent)] focus:bg-[var(--bg-canvas)] focus:outline-none"
                />
              </td>

              <td class="px-2 py-2">
                <input
                  type="text"
                  value={row.slr.metric ?? ''}
                  placeholder="e.g. F1 92.4"
                  onblur={(e) => {
                    const v = (e.currentTarget as HTMLInputElement).value;
                    if (v !== (row.slr.metric ?? '')) void patchSlr(row.item, { metric: v });
                  }}
                  class="w-full rounded border border-transparent bg-transparent px-1.5 py-1 text-[11px] text-[var(--text-primary)] hover:border-[var(--border)] focus:border-[var(--accent)] focus:bg-[var(--bg-canvas)] focus:outline-none"
                />
              </td>

              <td class="px-2 py-2">
                <input
                  type="text"
                  value={row.slr.gap ?? ''}
                  placeholder="Research gap / finding"
                  onblur={(e) => {
                    const v = (e.currentTarget as HTMLInputElement).value;
                    if (v !== (row.slr.gap ?? '')) void patchSlr(row.item, { gap: v });
                  }}
                  class="w-full rounded border border-transparent bg-transparent px-1.5 py-1 text-[11px] text-[var(--text-primary)] hover:border-[var(--border)] focus:border-[var(--accent)] focus:bg-[var(--bg-canvas)] focus:outline-none"
                />
              </td>

              <td class="px-2 py-2 space-y-1">
                {#if protocol.exclusion_criteria.length > 0}
                  <button
                    type="button"
                    aria-label={`Preset exclusion reason for ${row.item.title}`}
                    onclick={(e) =>
                      openCellPicker(
                        e,
                        row.item.id,
                        'exclusion',
                        protocol.exclusion_criteria.includes(row.slr.exclusion_reason ?? '')
                          ? (row.slr.exclusion_reason ?? '')
                          : '',
                        'Pick exclusion reason',
                        [
                          { value: '', label: 'Custom / None' },
                          ...protocol.exclusion_criteria.map((ec) => ({ value: ec, label: ec }))
                        ]
                      )}
                    class="box-border inline-flex h-[30px] w-full items-center justify-between gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-left text-[11px] hover:border-[var(--border-strong)] focus:border-[var(--accent)] focus:outline-none {protocol.exclusion_criteria.includes(row.slr.exclusion_reason ?? '')
                      ? 'text-[var(--text-primary)]'
                      : 'text-[var(--text-muted)]'}"
                  >
                    <span class="truncate">
                      {protocol.exclusion_criteria.includes(row.slr.exclusion_reason ?? '')
                        ? row.slr.exclusion_reason
                        : row.slr.decision === 'exclude'
                          ? 'Pick reason…'
                          : '—'}
                    </span>
                    <ChevronDown class="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                  </button>
                {/if}
                <input
                  type="text"
                  value={row.slr.exclusion_reason ?? ''}
                  placeholder="Custom note…"
                  onblur={(e) => {
                    const v = (e.currentTarget as HTMLInputElement).value;
                    if (v !== (row.slr.exclusion_reason ?? '')) {
                      void patchSlr(row.item, { exclusion_reason: v });
                    }
                  }}
                  class="w-full rounded border border-transparent bg-transparent px-1.5 py-0.5 text-[10.5px] text-[var(--text-secondary)] hover:border-[var(--border)] focus:border-[var(--accent)] focus:bg-[var(--bg-canvas)] focus:outline-none"
                />
              </td>

              {#each protocol.custom_columns as col (col.id)}
                <td class="px-2 py-2">
                  <input
                    type="text"
                    value={row.slr.custom_fields?.[col.id] ?? ''}
                    placeholder={col.label}
                    onblur={(e) => {
                      const v = (e.currentTarget as HTMLInputElement).value;
                      if (v !== (row.slr.custom_fields?.[col.id] ?? '')) {
                        void patchCustomField(row.item, col.id, v);
                      }
                    }}
                    class="w-full rounded border border-transparent bg-transparent px-1.5 py-1 text-[11px] text-[var(--text-primary)] hover:border-[var(--border)] focus:border-[var(--accent)] focus:bg-[var(--bg-canvas)] focus:outline-none"
                  />
                </td>
              {/each}

              <td class="px-2 py-2 text-center">
                <button
                  type="button"
                  disabled={aiExtractingId === row.item.id}
                  onclick={() => void aiExtractRow(row.item)}
                  title="Auto-extract Method, Dataset, Findings & Gap with AI"
                  class="inline-flex h-[28px] items-center gap-1 rounded border border-[var(--accent)]/35 bg-[var(--accent-soft)] px-2 text-[10.5px] font-medium text-[var(--accent-text)] hover:bg-[var(--accent)] hover:text-white disabled:opacity-55"
                >
                  {#if aiExtractingId === row.item.id}
                    <Loader2 class="h-3 w-3 animate-spin" />
                  {:else}
                    <Sparkles class="h-3 w-3" />
                  {/if}
                  Fill
                </button>
              </td>
            </tr>

            {#if activeQaItemId === row.item.id}
              <tr class="bg-[var(--bg-canvas)]">
                <td colspan={12 + protocol.custom_columns.length} class="px-4 py-3">
                  <div class="mb-2 flex items-center justify-between text-[11px]">
                    <span class="font-semibold text-[var(--text-primary)]">
                      Quality Assessment Checklist — {row.item.title}
                    </span>
                    <span class="tabular-nums text-[var(--text-secondary)]">
                      Score: <strong>{row.qa.score} / {row.qa.max}</strong> ({row.qa.percent}%)
                    </span>
                  </div>
                  {#if protocol.qa_criteria.length === 0}
                    <p class="text-[11px] text-[var(--text-muted)]">Add QA questions under Protocol &amp; Columns.</p>
                  {:else}
                    <div class="grid gap-2 md:grid-cols-2">
                      {#each protocol.qa_criteria as qa (qa.id)}
                        <div class="flex items-center justify-between gap-2 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[11px]">
                          <span class="text-[var(--text-primary)]">{qa.label}</span>
                          <div class="flex shrink-0 gap-1">
                            {#each [
                              { v: 1 as const, label: 'Yes (1)' },
                              { v: 0.5 as const, label: 'Partial (0.5)' },
                              { v: 0 as const, label: 'No (0)' }
                            ] as opt (opt.v)}
                              <button
                                type="button"
                                onclick={() => void setQaCriterion(row.item, qa.id, opt.v)}
                                class="rounded border px-1.5 py-0.5 text-[10px] font-medium transition-colors {row.slr.qa_scores?.[qa.id] === opt.v
                                  ? 'border-[var(--accent)] bg-[var(--accent)] text-white'
                                  : 'border-[var(--border)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
                              >
                                {opt.label}
                              </button>
                            {/each}
                          </div>
                        </div>
                      {/each}
                    </div>
                  {/if}
                </td>
              </tr>
            {/if}
          {/each}
        </tbody>
      </table>
    {/if}
  </div>

  {#if rows.length > 0}
    <div class="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border)] bg-[var(--bg-surface)] px-4 py-2 text-[11px] text-[var(--text-secondary)]">
      <div class="tabular-nums">
        Showing <strong class="text-[var(--text-primary)]">{pageStart}–{pageEnd}</strong> of <strong class="text-[var(--text-primary)]">{rows.length}</strong> rows
      </div>
      <div class="flex items-center gap-2">
        <SearchableSelect
          ariaLabel="Rows per page"
          size="sm"
          value={String(pageSize)}
          options={PAGE_SIZE_OPTIONS}
          searchPlaceholder="Size…"
          class="w-[106px]"
          onchange={(v) => {
            pageSize = Number(v);
            currentPage = 1;
          }}
        />
        <button
          type="button"
          disabled={currentPage <= 1}
          onclick={() => (currentPage = Math.max(1, currentPage - 1))}
          class="inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-45"
        >
          <ChevronLeft class="h-3.5 w-3.5" />
          Prev
        </button>
        <span class="min-w-[64px] text-center tabular-nums">
          Page {currentPage} / {totalPages}
        </span>
        <button
          type="button"
          disabled={currentPage >= totalPages}
          onclick={() => (currentPage = Math.min(totalPages, currentPage + 1))}
          class="inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-45"
        >
          Next
          <ChevronRight class="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  {/if}

  {#if activeCellPicker}
    <button
      type="button"
      aria-label="Close cell picker"
      tabindex="-1"
      class="fixed inset-0 z-[65] cursor-default bg-transparent"
      onclick={closeCellPicker}
    ></button>
    <div
      data-slr-cell-picker
      style={activeCellPicker.style}
      role="dialog"
      aria-label={activeCellPicker.title}
      class="fixed z-[70] flex flex-col overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] shadow-xl"
    >
      <div class="relative shrink-0 border-b border-[var(--border)] p-1.5">
        <Search class="pointer-events-none absolute left-3 top-1/2 h-3 w-3 -translate-y-1/2 text-[var(--text-muted)]" />
        <input
          bind:this={cellPickerSearchEl}
          type="search"
          bind:value={cellPickerQuery}
          placeholder="Search…"
          autocomplete="off"
          class="box-border h-[28px] w-full rounded border border-[var(--border)] bg-[var(--bg-canvas)] pl-6 pr-2 text-[11px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        />
      </div>
      <div role="listbox" class="min-h-0 flex-1 overflow-y-auto p-1">
        {#if filteredCellPickerOptions.length === 0}
          <div class="px-2 py-3 text-center text-[11px] text-[var(--text-muted)]">
            No matching options
          </div>
        {:else}
          {#each filteredCellPickerOptions as opt, idx (opt.value || `empty-${idx}`)}
            <button
              type="button"
              role="option"
              aria-selected={opt.value === activeCellPicker.currentValue}
              onclick={() => selectCellPickerOption(opt.value)}
              class="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left text-xs hover:bg-[var(--bg-hover)] {opt.value === activeCellPicker.currentValue
                ? 'font-medium text-[var(--accent-text)]'
                : 'text-[var(--text-primary)]'}"
            >
              <span class="truncate">{opt.label}</span>
              {#if opt.value === activeCellPicker.currentValue}
                <Check class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
              {/if}
            </button>
          {/each}
        {/if}
      </div>
    </div>
  {/if}
</section>
