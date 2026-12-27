<script lang="ts">
  import {
    BookOpen,
    Check,
    ChevronDown,
    Command,
    Compass,
    ExternalLink,
    FileText,
    HelpCircle,
    Info,
    LogOut,
    Menu,
    Moon,
    PanelRightOpen,
    Plus,
    Puzzle,
    RefreshCw,
    Settings,
    Sun,
    Table2,
    Wifi,
    WifiOff,
    X
  } from 'lucide-svelte';
  import { app, LANGUAGE_OPTIONS } from '$lib/stores/app.svelte';

  let workspaceMenuOpen = $state(false);
  let helpMenuOpen = $state(false);
  let workspaceFilter = $state('');
  let creatingWorkspace = $state(false);
  let newWorkspaceName = $state('');

  const filteredPersonalWorkspaces = $derived.by(() => {
    const q = workspaceFilter.trim().toLowerCase();
    return app.personalWorkspaces.filter((w) => !q || w.name.toLowerCase().includes(q));
  });

  const filteredGroupWorkspaces = $derived.by(() => {
    const q = workspaceFilter.trim().toLowerCase();
    return app.groupWorkspaces.filter((w) => !q || w.name.toLowerCase().includes(q));
  });

  async function handleCreateWorkspace(event: SubmitEvent) {
    event.preventDefault();
    const name = newWorkspaceName.trim();
    if (!name) return;
    try {
      await app.createWorkspace(name);
      newWorkspaceName = '';
      creatingWorkspace = false;
      workspaceMenuOpen = false;
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to create workspace', 'error');
    }
  }
</script>

<header class="flex h-11 shrink-0 items-center justify-between border-b border-[var(--border)] bg-[var(--bg-surface)] px-2.5">
  <div class="flex min-w-0 flex-1 items-center gap-1.5">
    <button
      type="button"
      aria-label="Toggle library sidebar"
      class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] lg:hidden"
      onclick={() => (app.mobileSidebarOpen = !app.mobileSidebarOpen)}
    >
      <Menu class="h-4 w-4" />
    </button>

    <!-- Brand & Workspace switcher -->
    <div class="relative shrink-0">
      <button
        type="button"
        class="flex items-center gap-1.5 rounded-md px-2 py-1 text-sm font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
        onclick={() => (workspaceMenuOpen = !workspaceMenuOpen)}
        aria-expanded={workspaceMenuOpen}
        aria-label="Switch workspace"
      >
        <img
          src={app.theme === 'dark' ? '/brand/symbol-dark.svg' : '/brand/symbol-light.svg'}
          alt="Sitasia"
          class="h-6 w-6 shrink-0 object-contain"
        />
        <span class="max-w-[140px] truncate">{app.activeWorkspace?.name ?? 'Sitasia'}</span>
        {#if app.activeWorkspace?.type === 'group'}
          <span class="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 text-[9.5px] font-semibold uppercase text-[var(--accent-text)]">
            Group
          </span>
        {/if}
        <ChevronDown class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
      </button>

      {#if workspaceMenuOpen}
        <button
          type="button"
          aria-label="Close workspace menu"
          class="fixed inset-0 z-30 cursor-default"
          onclick={() => {
            workspaceMenuOpen = false;
            creatingWorkspace = false;
          }}
        ></button>
        <div class="absolute left-0 top-9 z-40 w-64 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-1.5 shadow-lg">
          {#if app.workspaces.length > 3}
            <div class="px-1 pb-1.5">
              <input
                type="search"
                bind:value={workspaceFilter}
                placeholder="Search libraries or groups…"
                class="box-border h-[30px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>
          {/if}

          <div class="px-2 py-1 text-[11px] font-medium text-[var(--text-muted)]">Personal</div>
          {#each filteredPersonalWorkspaces as ws (ws.id)}
            <button
              type="button"
              class="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors {ws.id === app.activeWorkspaceId
                ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'}"
              onclick={async () => {
                workspaceMenuOpen = false;
                workspaceFilter = '';
                await app.selectWorkspace(ws.id);
              }}
            >
              <span class="truncate">{ws.name}</span>
              {#if ws.id === app.activeWorkspaceId}
                <Check class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
              {:else}
                <span class="text-[10px] text-[var(--text-muted)]">personal</span>
              {/if}
            </button>
          {/each}

          <div class="mt-1 px-2 py-1 text-[11px] font-medium text-[var(--text-muted)]">Groups</div>
          {#if filteredGroupWorkspaces.length === 0}
            <p class="px-2 py-1 text-[11px] text-[var(--text-muted)]">No groups found.</p>
          {:else}
            {#each filteredGroupWorkspaces as ws (ws.id)}
              <button
                type="button"
                class="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors {ws.id === app.activeWorkspaceId
                  ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
                  : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'}"
                onclick={async () => {
                  workspaceMenuOpen = false;
                  workspaceFilter = '';
                  await app.selectWorkspace(ws.id);
                }}
              >
                <span class="truncate">{ws.name}</span>
                {#if ws.id === app.activeWorkspaceId}
                  <Check class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                {:else}
                  <span class="text-[10px] text-[var(--text-muted)]">group</span>
                {/if}
              </button>
            {/each}
          {/if}

          <div class="my-1 border-t border-[var(--border)]"></div>
          {#if creatingWorkspace}
            <form onsubmit={handleCreateWorkspace} class="space-y-1.5 p-1">
              <label for="new-ws-name" class="sr-only">Workspace name</label>
              <input
                id="new-ws-name"
                type="text"
                required
                bind:value={newWorkspaceName}
                placeholder="Lab or project name"
                class="w-full rounded border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-1 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <div class="flex justify-end gap-1">
                <button
                  type="button"
                  class="rounded px-2 py-1 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                  onclick={() => (creatingWorkspace = false)}
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  class="rounded bg-[var(--accent)] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)]"
                >
                  Create
                </button>
              </div>
            </form>
          {:else}
            <button
              type="button"
              class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              onclick={() => (creatingWorkspace = true)}
            >
              <Plus class="h-3.5 w-3.5" />
              New group workspace
            </button>
          {/if}
        </div>
      {/if}
    </div>

    <div class="mx-1 h-4 w-px bg-[var(--border)]"></div>

    <!-- Multi-tab bar (Library + Open PDFs) -->
    <nav aria-label="Open tabs" class="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto">
      <button
        type="button"
        class="flex shrink-0 items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors {app.activeTabId === 'library'
          ? 'bg-[var(--bg-subtle)] text-[var(--text-primary)]'
          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        onclick={() => (app.activeTabId = 'library')}
      >
        <BookOpen class="h-3.5 w-3.5" />
        {app.t('nav.library')}
      </button>

      <button
        type="button"
        class="flex shrink-0 items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors {app.activeTabId === 'discover'
          ? 'bg-[var(--bg-subtle)] text-[var(--text-primary)]'
          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        onclick={() => (app.activeTabId = 'discover')}
      >
        <Compass class="h-3.5 w-3.5" />
        {app.t('nav.discover')}
      </button>

      <button
        type="button"
        class="flex shrink-0 items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors {app.activeTabId === 'slr'
          ? 'bg-[var(--bg-subtle)] text-[var(--text-primary)]'
          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        onclick={() => (app.activeTabId = 'slr')}
      >
        <Table2 class="h-3.5 w-3.5" />
        {app.t('nav.slr')}
      </button>

      {#each app.openTabs as tab (tab.id)}
        <div
          class="flex max-w-[210px] shrink-0 items-center gap-1 rounded-md px-2 py-1 text-xs transition-colors {app.activeTabId === tab.id
            ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        >
          <button
            type="button"
            class="flex min-w-0 flex-1 items-center gap-1.5 text-left"
            onclick={() => (app.activeTabId = tab.id)}
            title={tab.attachment.file_name}
          >
            <FileText class="h-3.5 w-3.5 shrink-0" />
            <span class="truncate">{tab.itemTitle || tab.attachment.file_name}</span>
          </button>
          <button
            type="button"
            aria-label={`Close ${tab.itemTitle}`}
            class="rounded p-0.5 hover:bg-black/10 dark:hover:bg-white/10"
            onclick={() => app.closePdfTab(tab.id)}
          >
            <X class="h-3 w-3" />
          </button>
        </div>
      {/each}
    </nav>
  </div>

  <!-- Right Controls -->
  <div class="flex shrink-0 items-center gap-1">
    <button
      type="button"
      class="hidden items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-1 text-[11px] text-[var(--text-muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--text-primary)] sm:flex"
      onclick={() => (app.commandPaletteOpen = true)}
      aria-label="Open command palette"
    >
      <Command class="h-3 w-3" />
      <span>{app.t('nav.commands')}</span>
      <kbd class="ml-1 rounded bg-[var(--bg-subtle)] px-1 font-mono text-[10px]">⌘K</kbd>
    </button>

    <span
      role="status"
      aria-live="polite"
      title={app.isOnline
        ? 'Online — Crossref, OpenAlex, OA PDF, updates, and sync are available'
        : 'Offline — local library, search, and PDF reading remain available; online API lookups are paused'}
      class="flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] font-semibold transition-colors {app.isOnline
        ? 'border-emerald-500/35 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300'
        : 'border-amber-500/40 bg-amber-500/15 text-amber-700 dark:text-amber-300'}"
    >
      {#if app.isOnline}
        <Wifi class="h-3 w-3 shrink-0" />
        <span class="hidden sm:inline">{app.t('status.online')}</span>
      {:else}
        <WifiOff class="h-3 w-3 shrink-0" />
        <span class="hidden sm:inline">{app.t('status.offline')}</span>
      {/if}
    </span>

    <button
      type="button"
      aria-label={app.theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'}
      class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
      onclick={() => app.toggleTheme()}
    >
      {#if app.theme === 'dark'}
        <Sun class="h-4 w-4" />
      {:else}
        <Moon class="h-4 w-4" />
      {/if}
    </button>

    {#if app.activeTabId === 'library' && app.view === 'my-publications' && !app.inspectorOpen}
      <button
        type="button"
        aria-label="Show details panel"
        title="Show details panel"
        class="hidden items-center gap-1 rounded-md border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-2 py-1 text-xs font-medium text-[var(--accent-text)] hover:bg-[var(--accent)]/20 lg:inline-flex"
        onclick={() => app.showInspector()}
      >
        <PanelRightOpen class="h-3.5 w-3.5" />
        <span>Details</span>
      </button>
    {/if}

    {#if app.availableUpdate?.update_available}
      <button
        type="button"
        class="hidden items-center gap-1 rounded-full border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--accent-text)] hover:bg-[var(--accent)]/15 sm:flex"
        onclick={() => app.openSettings('general')}
        title="A new Sitasia release is available"
      >
        Update v{app.availableUpdate.latest_version}
      </button>
    {/if}

    {#if app.isTauri}
      <button
        type="button"
        aria-label="Sync with server"
        title={app.isOnline ? 'Sync with self-hosted server' : 'Offline — sync paused'}
        disabled={app.syncing || !app.isOnline}
        class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-50"
        onclick={() => app.triggerSync()}
      >
        <RefreshCw class="h-4 w-4 {app.syncing ? 'animate-spin' : ''}" />
      </button>
    {/if}

    <div class="relative">
      <button
        type="button"
        aria-label="Help menu"
        aria-expanded={helpMenuOpen}
        title="Help & About"
        class="flex h-8 items-center gap-1 rounded-md px-2 text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        onclick={() => (helpMenuOpen = !helpMenuOpen)}
      >
        <HelpCircle class="h-4 w-4" />
        <span class="hidden sm:inline">{app.t('nav.help')}</span>
      </button>

      {#if helpMenuOpen}
        <button
          type="button"
          aria-label="Close help menu"
          class="fixed inset-0 z-30 cursor-default"
          onclick={() => (helpMenuOpen = false)}
        ></button>
        <div class="absolute right-0 top-9 z-40 w-56 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-1.5 shadow-lg text-xs">
          <div class="flex items-center justify-between gap-2 px-2.5 py-1.5">
            <span class="text-[var(--text-secondary)]">{app.t('nav.language')}</span>
            <div class="flex items-center gap-0.5 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] p-0.5">
              {#each LANGUAGE_OPTIONS as opt (opt.value)}
                <button
                  type="button"
                  onclick={() => app.setLanguage(opt.value)}
                  class="rounded px-1.5 py-0.5 text-[10px] font-semibold transition-colors {app.language === opt.value
                    ? 'bg-[var(--accent)] text-white'
                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
                >
                  {opt.short}
                </button>
              {/each}
            </div>
          </div>
          <div class="my-1 border-t border-[var(--border)]"></div>
          <button
            type="button"
            class="flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            onclick={() => {
              helpMenuOpen = false;
              app.aboutOpen = true;
            }}
          >
            <Info class="h-3.5 w-3.5 text-[var(--accent)]" />
            {app.t('nav.about')}
          </button>
          <button
            type="button"
            disabled={app.checkingUpdates}
            class="flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-60"
            onclick={() => {
              helpMenuOpen = false;
              void app.checkForUpdates(false);
            }}
          >
            <RefreshCw class="h-3.5 w-3.5 text-[var(--text-secondary)] {app.checkingUpdates ? 'animate-spin' : ''}" />
            {app.checkingUpdates ? app.t('settings.checkingUpdates') : app.t('nav.checkUpdates')}
          </button>
          <button
            type="button"
            class="flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            onclick={() => {
              helpMenuOpen = false;
              app.openSettings('plugins');
            }}
          >
            <Puzzle class="h-3.5 w-3.5 text-[var(--text-secondary)]" />
            {app.t('nav.plugins')}
          </button>
          <div class="my-1 border-t border-[var(--border)]"></div>
          <a
            href="https://github.com/yudhaislamisulistya/sitasia"
            target="_blank"
            rel="noopener noreferrer"
            onclick={() => (helpMenuOpen = false)}
            class="flex w-full items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          >
            <span>{app.t('nav.github')}</span>
            <ExternalLink class="h-3 w-3" />
          </a>
          <a
            href="https://github.com/yudhaislamisulistya/sitasia/issues"
            target="_blank"
            rel="noopener noreferrer"
            onclick={() => (helpMenuOpen = false)}
            class="flex w-full items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          >
            <span>{app.t('nav.reportIssue')}</span>
            <ExternalLink class="h-3 w-3" />
          </a>
        </div>
      {/if}
    </div>

    <button
      type="button"
      aria-label="Open settings"
      title="Settings"
      class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
      onclick={() => app.openSettings('general')}
    >
      <Settings class="h-4 w-4" />
    </button>

    {#if app.user && !app.isTauri}
      <button
        type="button"
        aria-label="Sign out"
        title={`Sign out (${app.user.email})`}
        class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
        onclick={() => app.logout()}
      >
        <LogOut class="h-4 w-4" />
      </button>
    {/if}
  </div>
</header>
