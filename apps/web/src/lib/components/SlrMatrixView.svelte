<script lang="ts">
  import { Download, FileSpreadsheet, GitBranch, Search } from 'lucide-svelte';
  import type { Item, SlrDecision, SlrRecord } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';
  import {
    downloadTextFile,
    exportSlrMatrixCsv,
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

  let decisionFilter = $state<'all' | SlrDecision>('all');
  let query = $state('');
  let showPrisma = $state(false);
  let savingId = $state<string | null>(null);

  const prismaCounts = $derived.by(() => {
    let screened = 0;
    let include = 0;
    let maybe = 0;
    let exclude = 0;
    const reasons = new Map<string, number>();

    for (const item of app.items) {
      const slr = getItemSlr(item);
      if (slr.decision !== 'unscreened') screened += 1;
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
      include,
      maybe,
      exclude,
      topReasons: Array.from(reasons.entries()).sort((a, b) => b[1] - a[1]).slice(0, 4)
    };
  });

  const rows = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return app.items
      .map((item) => ({ item, slr: getItemSlr(item) }))
      .filter(({ item, slr }) => {
        if (decisionFilter !== 'all' && slr.decision !== decisionFilter) return false;
        if (!q) return true;
        const hay = `${item.title} ${formatAuthorsShort(item.authors)} ${item.venue ?? ''} ${slr.method ?? ''} ${slr.dataset ?? ''} ${slr.metric ?? ''} ${slr.gap ?? ''} ${slr.sinta_quartile ?? ''}`.toLowerCase();
        return hay.includes(q);
      });
  });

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

  function decisionSelectClass(decision: SlrDecision): string {
    switch (decision) {
      case 'include':
        return 'border-emerald-500/40 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300';
      case 'exclude':
        return 'border-red-500/40 bg-red-500/10 text-red-700 dark:text-red-300';
      case 'maybe':
        return 'border-amber-500/40 bg-amber-500/10 text-amber-700 dark:text-amber-300';
      default:
        return 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)]';
    }
  }

  function exportCsv() {
    const csv = exportSlrMatrixCsv(rows.map((r) => r.item));
    downloadTextFile('sitasia-slr-matrix.csv', csv, 'text/csv;charset=utf-8');
    app.notify('Exported sitasia-slr-matrix.csv', 'success');
  }

  function exportMd() {
    const md = exportSlrMatrixMarkdown(rows.map((r) => r.item));
    downloadTextFile('sitasia-slr-matrix.md', md, 'text/markdown;charset=utf-8');
    app.notify('Exported sitasia-slr-matrix.md', 'success');
  }
</script>

<section class="flex min-h-0 flex-1 flex-col bg-[var(--bg-canvas)]" aria-label="SLR Comparison Matrix">
  <!-- PRISMA Summary Header -->
  <div class="border-b border-[var(--border)] bg-[var(--bg-surface)] px-4 py-3">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex flex-wrap items-center gap-2 text-xs">
        <h1 class="mr-2 font-serif text-base font-semibold text-[var(--text-primary)]">
          SLR &amp; PRISMA Matrix
        </h1>
        <span class="rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-1 tabular-nums text-[var(--text-secondary)]">
          Identified: <strong class="text-[var(--text-primary)]">{prismaCounts.identified}</strong>
        </span>
        <span class="rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-1 tabular-nums text-[var(--text-secondary)]">
          Screened: <strong class="text-[var(--text-primary)]">{prismaCounts.screened}</strong>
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
          class="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 font-medium transition-colors {showPrisma
            ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'}"
          onclick={() => (showPrisma = !showPrisma)}
        >
          <GitBranch class="h-3.5 w-3.5" />
          PRISMA Diagram
        </button>
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          onclick={exportCsv}
        >
          <FileSpreadsheet class="h-3.5 w-3.5" />
          Export CSV
        </button>
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-2.5 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
          onclick={exportMd}
        >
          <Download class="h-3.5 w-3.5" />
          Export Markdown
        </button>
      </div>
    </div>

    {#if showPrisma}
      <div class="mt-3 overflow-x-auto rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
        <svg viewBox="0 0 760 220" class="mx-auto h-[210px] w-full max-w-[760px]" role="img" aria-label="PRISMA 2020 flow diagram">
          <defs>
            <marker id="prisma-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
              <path d="M 0 0 L 10 5 L 0 10 z" fill="var(--text-muted)" />
            </marker>
          </defs>

          <!-- Identification -->
          <rect x="20" y="18" width="210" height="52" rx="8" fill="var(--bg-surface)" stroke="var(--accent)" stroke-width="1.5" />
          <text x="125" y="39" text-anchor="middle" class="fill-[var(--text-primary)] text-[12px] font-semibold">Records Identified</text>
          <text x="125" y="57" text-anchor="middle" class="fill-[var(--accent)] text-[13px] font-bold">n = {prismaCounts.identified}</text>

          <line x1="125" y1="70" x2="125" y2="96" stroke="var(--text-muted)" stroke-width="1.5" marker-end="url(#prisma-arrow)" />

          <!-- Screening -->
          <rect x="20" y="98" width="210" height="52" rx="8" fill="var(--bg-surface)" stroke="var(--border-strong)" stroke-width="1.5" />
          <text x="125" y="119" text-anchor="middle" class="fill-[var(--text-primary)] text-[12px] font-semibold">Records Screened</text>
          <text x="125" y="137" text-anchor="middle" class="fill-[var(--text-secondary)] text-[12px]">n = {prismaCounts.screened} (pending: {prismaCounts.unscreened})</text>

          <!-- Branch to Excluded -->
          <line x1="230" y1="124" x2="430" y2="124" stroke="var(--text-muted)" stroke-width="1.5" marker-end="url(#prisma-arrow)" />
          <rect x="434" y="88" width="300" height="72" rx="8" fill="var(--bg-surface)" stroke="#dc2626" stroke-width="1.5" />
          <text x="584" y="110" text-anchor="middle" class="fill-red-700 dark:fill-red-300 text-[12px] font-semibold">Excluded (n = {prismaCounts.exclude})</text>
          {#if prismaCounts.topReasons.length === 0}
            <text x="584" y="131" text-anchor="middle" class="fill-[var(--text-muted)] text-[11px]">No exclusion reasons recorded</text>
          {:else}
            <text x="584" y="131" text-anchor="middle" class="fill-[var(--text-secondary)] text-[10px]">
              {prismaCounts.topReasons.slice(0, 2).map(([r, c]) => `${r} (${c})`).join(' · ')}
            </text>
            {#if prismaCounts.topReasons.length > 2}
              <text x="584" y="147" text-anchor="middle" class="fill-[var(--text-secondary)] text-[10px]">
                {prismaCounts.topReasons.slice(2, 4).map(([r, c]) => `${r} (${c})`).join(' · ')}
              </text>
            {/if}
          {/if}

          <!-- Branch down to Included & Maybe -->
          <line x1="125" y1="150" x2="125" y2="164" stroke="var(--text-muted)" stroke-width="1.5" />
          <line x1="125" y1="164" x2="290" y2="164" stroke="var(--text-muted)" stroke-width="1.5" marker-end="url(#prisma-arrow)" />

          <rect x="20" y="164" width="210" height="44" rx="8" fill="var(--bg-surface)" stroke="#059669" stroke-width="1.5" />
          <text x="125" y="191" text-anchor="middle" class="fill-emerald-700 dark:fill-emerald-300 text-[12px] font-semibold">Included Studies: n = {prismaCounts.include}</text>

          <rect x="294" y="164" width="190" height="44" rx="8" fill="var(--bg-surface)" stroke="#d97706" stroke-width="1.5" />
          <text x="389" y="191" text-anchor="middle" class="fill-amber-700 dark:fill-amber-300 text-[12px] font-semibold">Maybe / Full-text: n = {prismaCounts.maybe}</text>
        </svg>
      </div>
    {/if}

    <!-- Filters -->
    <div class="mt-3 flex flex-wrap items-center justify-between gap-2 text-xs">
      <div class="flex flex-wrap items-center gap-1">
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
      </div>

      <div class="relative w-full max-w-xs">
        <Search class="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-[var(--text-muted)]" />
        <input
          type="search"
          bind:value={query}
          placeholder="Filter by title, method, dataset, tier..."
          aria-label="Filter SLR matrix"
          class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] py-1.5 pl-8 pr-2.5 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
        />
      </div>
    </div>
  </div>

  <!-- Matrix Table -->
  <div class="min-h-0 flex-1 overflow-auto">
    {#if rows.length === 0}
      <div class="flex h-48 flex-col items-center justify-center px-6 text-center text-xs text-[var(--text-muted)]">
        No references match the current SLR filter.
      </div>
    {:else}
      <table class="w-full min-w-[1120px] border-collapse text-left text-xs">
        <thead class="sticky top-0 z-10 border-b border-[var(--border)] bg-[var(--bg-subtle)] text-[11px] font-semibold text-[var(--text-secondary)]">
          <tr>
            <th class="w-[260px] px-3 py-2">Paper</th>
            <th class="w-[118px] px-2 py-2">Decision</th>
            <th class="w-[96px] px-2 py-2">Tier / SINTA</th>
            <th class="w-[160px] px-2 py-2">Method</th>
            <th class="w-[140px] px-2 py-2">Dataset</th>
            <th class="w-[120px] px-2 py-2">Metric</th>
            <th class="w-[180px] px-2 py-2">Gap / Findings</th>
            <th class="w-[150px] px-2 py-2">Exclusion Reason</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-[var(--border)] bg-[var(--bg-surface)]">
          {#each rows as row (row.item.id)}
            <tr class="align-top transition-colors hover:bg-[var(--bg-hover)]/45 {savingId === row.item.id ? 'opacity-75' : ''}">
              <td class="px-3 py-2">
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
                <select
                  aria-label={`SLR decision for ${row.item.title}`}
                  value={row.slr.decision}
                  onchange={(e) => patchSlr(row.item, { decision: (e.currentTarget as HTMLSelectElement).value as SlrDecision })}
                  class="w-full rounded-md border px-1.5 py-1 text-[11px] font-medium focus:outline-none {decisionSelectClass(row.slr.decision)}"
                >
                  <option value="unscreened">Unscreened</option>
                  <option value="include">Include</option>
                  <option value="maybe">Maybe</option>
                  <option value="exclude">Exclude</option>
                </select>
              </td>

              <td class="px-2 py-2">
                <select
                  aria-label={`Tier for ${row.item.title}`}
                  value={row.slr.sinta_quartile ?? ''}
                  onchange={(e) => patchSlr(row.item, { sinta_quartile: (e.currentTarget as HTMLSelectElement).value })}
                  class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-1.5 py-1 text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                >
                  {#each TIER_OPTIONS as opt (opt)}
                    <option value={opt}>{opt || '—'}</option>
                  {/each}
                </select>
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
                  placeholder="e.g. BLEU 28.4"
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
                  placeholder="Research gap / key finding"
                  onblur={(e) => {
                    const v = (e.currentTarget as HTMLInputElement).value;
                    if (v !== (row.slr.gap ?? '')) void patchSlr(row.item, { gap: v });
                  }}
                  class="w-full rounded border border-transparent bg-transparent px-1.5 py-1 text-[11px] text-[var(--text-primary)] hover:border-[var(--border)] focus:border-[var(--accent)] focus:bg-[var(--bg-canvas)] focus:outline-none"
                />
              </td>

              <td class="px-2 py-2">
                <input
                  type="text"
                  value={row.slr.exclusion_reason ?? ''}
                  placeholder={row.slr.decision === 'exclude' ? 'Why excluded?' : '—'}
                  onblur={(e) => {
                    const v = (e.currentTarget as HTMLInputElement).value;
                    if (v !== (row.slr.exclusion_reason ?? '')) {
                      void patchSlr(row.item, { exclusion_reason: v });
                    }
                  }}
                  class="w-full rounded border border-transparent bg-transparent px-1.5 py-1 text-[11px] text-[var(--text-primary)] hover:border-[var(--border)] focus:border-[var(--accent)] focus:bg-[var(--bg-canvas)] focus:outline-none"
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</section>
