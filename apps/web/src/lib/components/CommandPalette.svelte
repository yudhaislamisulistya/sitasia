<script lang="ts">
  import { Copy, FileText, Moon, Network, Plus, Quote, Search, Settings, Sparkles, Sun, Table2, Upload } from 'lucide-svelte';
  import { app } from '$lib/stores/app.svelte';
  import { formatAuthorsShort } from '$lib/utils/format';

  interface ActionEntry {
    id: string;
    label: string;
    hint?: string;
    kind: 'action' | 'item';
    run: () => void | Promise<void>;
  }

  let query = $state('');
  let activeIndex = $state(0);
  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    if (app.commandPaletteOpen) {
      query = '';
      activeIndex = 0;
      setTimeout(() => inputEl?.focus(), 10);
    }
  });

  const baseActions: ActionEntry[] = [
    {
      id: 'add-identifier',
      label: 'Add reference by DOI, arXiv, ISBN, or PMID',
      kind: 'action',
      run: () => (app.addIdentifierOpen = true)
    },
    {
      id: 'new-manual',
      label: 'Create manual reference',
      kind: 'action',
      run: () => (app.newItemOpen = true)
    },
    {
      id: 'import-export',
      label: 'Import or export BibTeX / RIS / CSL-JSON',
      kind: 'action',
      run: () => (app.importExportOpen = true)
    },
    {
      id: 'format-citation',
      label: 'Open citation formatter & custom .csl uploader',
      kind: 'action',
      run: () => (app.citationModalOpen = true)
    },
    {
      id: 'copy-citation',
      label: 'Quick copy citation for selected paper',
      hint: '⌘⇧C',
      kind: 'action',
      run: () => app.quickCopyCitation()
    },
    {
      id: 'citation-graph',
      label: 'Open citation graph for selected paper',
      kind: 'action',
      run: () => app.openCitationGraph()
    },
    {
      id: 'slr-matrix',
      label: 'Open SLR / PRISMA comparison matrix',
      kind: 'action',
      run: () => (app.activeTabId = 'slr')
    },
    {
      id: 'duplicates',
      label: 'Inspect duplicate references',
      kind: 'action',
      run: () => app.setView('duplicates')
    },
    {
      id: 'settings',
      label: 'Open settings (Sync, Watch Folder, API Keys, Members)',
      kind: 'action',
      run: () => (app.settingsOpen = true)
    },
    {
      id: 'toggle-theme',
      label: 'Toggle light / dark theme',
      kind: 'action',
      run: () => app.toggleTheme()
    }
  ];

  const entries = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const matchedActions = q
      ? baseActions.filter((a) => a.label.toLowerCase().includes(q))
      : baseActions;
    const matchedItems: ActionEntry[] = app.items
      .filter(
        (i) =>
          !q ||
          i.title.toLowerCase().includes(q) ||
          formatAuthorsShort(i.authors).toLowerCase().includes(q) ||
          (i.doi?.toLowerCase().includes(q) ?? false) ||
          i.citation_key.toLowerCase().includes(q)
      )
      .slice(0, 8)
      .map((item) => ({
        id: `item-${item.id}`,
        label: item.title,
        hint: `${formatAuthorsShort(item.authors)} (${item.year ?? 'n.d.'})`,
        kind: 'item',
        run: () => {
          app.activeTabId = 'library';
          return app.selectItem(item.id, { openDrawer: true });
        }
      }));
    return [...matchedActions, ...matchedItems];
  });

  function close() {
    app.commandPaletteOpen = false;
  }

  async function execute(entry: ActionEntry) {
    close();
    await entry.run();
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      close();
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      activeIndex = Math.min(entries.length - 1, activeIndex + 1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      activeIndex = Math.max(0, activeIndex - 1);
    } else if (event.key === 'Enter' && entries[activeIndex]) {
      event.preventDefault();
      void execute(entries[activeIndex]);
    }
  }
</script>

{#if app.commandPaletteOpen}
  <div class="fixed inset-0 z-50 flex items-start justify-center bg-black/45 px-4 pt-[12vh] backdrop-blur-[1px]">
    <button type="button" aria-label="Close command palette" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Command palette"
      class="relative z-10 w-full max-w-xl overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] shadow-2xl"
    >
      <div class="flex items-center gap-2.5 border-b border-[var(--border)] px-3.5 py-2.5">
        <Search class="h-4 w-4 text-[var(--text-muted)]" />
        <label for="cmd-input" class="sr-only">Search commands or references</label>
        <input
          id="cmd-input"
          bind:this={inputEl}
          type="text"
          bind:value={query}
          oninput={() => (activeIndex = 0)}
          onkeydown={handleKeyDown}
          placeholder="Search references or run a command..."
          class="w-full bg-transparent text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
        />
        <kbd class="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-muted)]">ESC</kbd>
      </div>

      <div class="max-h-[360px] overflow-y-auto p-1.5">
        {#if entries.length === 0}
          <p class="p-6 text-center text-xs text-[var(--text-muted)]">No matching commands or references.</p>
        {:else}
          {#each entries as entry, idx (entry.id)}
            <button
              type="button"
              class="flex w-full items-center justify-between gap-3 rounded-lg px-3 py-2 text-left text-xs transition-colors {idx === activeIndex
                ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]'
                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'}"
              onmouseenter={() => (activeIndex = idx)}
              onclick={() => execute(entry)}
            >
              <span class="flex min-w-0 items-center gap-2.5">
                {#if entry.id === 'add-identifier'}
                  <Sparkles class="h-3.5 w-3.5 shrink-0" />
                {:else if entry.id === 'new-manual'}
                  <Plus class="h-3.5 w-3.5 shrink-0" />
                {:else if entry.id === 'import-export'}
                  <Upload class="h-3.5 w-3.5 shrink-0" />
                {:else if entry.id === 'format-citation'}
                  <Quote class="h-3.5 w-3.5 shrink-0" />
                {:else if entry.id === 'copy-citation'}
                  <Copy class="h-3.5 w-3.5 shrink-0" />
                {:else if entry.id === 'citation-graph'}
                  <Network class="h-3.5 w-3.5 shrink-0" />
                {:else if entry.id === 'slr-matrix'}
                  <Table2 class="h-3.5 w-3.5 shrink-0" />
                {:else if entry.id === 'settings'}
                  <Settings class="h-3.5 w-3.5 shrink-0" />
                {:else if entry.id === 'toggle-theme'}
                  {#if app.theme === 'dark'}
                    <Sun class="h-3.5 w-3.5 shrink-0" />
                  {:else}
                    <Moon class="h-3.5 w-3.5 shrink-0" />
                  {/if}
                {:else}
                  <FileText class="h-3.5 w-3.5 shrink-0" />
                {/if}
                <span class="truncate font-medium">{entry.label}</span>
              </span>
              {#if entry.hint}
                <span class="max-w-[180px] shrink-0 truncate text-[11px] text-[var(--text-muted)]">
                  {entry.hint}
                </span>
              {/if}
            </button>
          {/each}
        {/if}
      </div>
    </div>
  </div>
{/if}
