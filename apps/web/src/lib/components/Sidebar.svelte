<script lang="ts">
  import {
    ArrowLeft,
    Award,
    BookMarked,
    CircleDot,
    Copy,
    Filter,
    FolderPlus,
    Loader2,
    Pencil,
    Plus,
    Star,
    Tag as TagIcon,
    Trash2,
    Users,
    X
  } from 'lucide-svelte';
  import CollectionNode from './CollectionNode.svelte';
  import { app } from '$lib/stores/app.svelte';
  import { buildCollectionTree } from '$lib/utils/format';

  const TAG_COLORS = [
    '#0e5a5f',
    '#1d4ed8',
    '#059669',
    '#d97706',
    '#d94e28',
    '#dc2626',
    '#7c3aed',
    '#db2777',
    '#0891b2',
    '#64748b'
  ];

  let addingCollection = $state(false);
  let newCollectionName = $state('');
  let addingTag = $state(false);
  let newTagName = $state('');
  let newTagColor = $state(TAG_COLORS[0]);
  let editingTagId = $state<string | null>(null);
  let editTagName = $state('');
  let editTagColor = $state(TAG_COLORS[0]);
  let addingGroup = $state(false);
  let newGroupName = $state('');
  let confirmDeleteGroupId = $state<string | null>(null);
  let deletingGroupId = $state<string | null>(null);

  const collectionTree = $derived(buildCollectionTree(app.collections));
  const favoriteCount = $derived(app.items.filter((i) => i.is_favorite).length);
  const unreadCount = $derived(app.items.filter((i) => !i.is_read).length);

  async function handleAddCollection(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = newCollectionName.trim();
    if (!trimmed) return;
    try {
      await app.createCollection(trimmed, null);
      newCollectionName = '';
      addingCollection = false;
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to create collection', 'error');
    }
  }

  async function handleAddTag(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = newTagName.trim();
    if (!trimmed) return;
    try {
      await app.createTag(trimmed, newTagColor);
      newTagName = '';
      addingTag = false;
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to create tag', 'error');
    }
  }

  function startEditTag(tag: { id: string; name: string; color_hex: string }) {
    if (editingTagId === tag.id) {
      editingTagId = null;
      return;
    }
    editingTagId = tag.id;
    editTagName = tag.name;
    editTagColor = /^#[0-9a-fA-F]{6}$/.test(tag.color_hex) ? tag.color_hex : TAG_COLORS[0];
  }

  async function handleSaveEditTag(event: SubmitEvent) {
    event.preventDefault();
    if (!editingTagId) return;
    const trimmed = editTagName.trim();
    if (!trimmed) return;
    try {
      await app.updateTag(editingTagId, {
        name: trimmed,
        color_hex: editTagColor
      });
      editingTagId = null;
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to update tag', 'error');
    }
  }

  async function handleAddGroup(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = newGroupName.trim();
    if (!trimmed) return;
    try {
      await app.createWorkspace(trimmed);
      newGroupName = '';
      addingGroup = false;
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to create group', 'error');
    }
  }

  async function handleDeleteGroup(groupId: string) {
    deletingGroupId = groupId;
    try {
      await app.deleteWorkspace(groupId);
      confirmDeleteGroupId = null;
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to delete group', 'error');
    } finally {
      deletingGroupId = null;
    }
  }
</script>

{#if app.mobileSidebarOpen}
  <button
    type="button"
    aria-label="Close sidebar overlay"
    class="fixed inset-0 z-30 bg-black/40 lg:hidden"
    onclick={() => (app.mobileSidebarOpen = false)}
  ></button>
{/if}

<aside
  aria-label="Library navigation"
  class="fixed inset-y-0 left-0 z-40 flex w-[256px] shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg-canvas)] transition-transform duration-150 lg:static lg:z-auto lg:translate-none lg:transform-none {app.mobileSidebarOpen
    ? 'translate-x-0 shadow-xl'
    : 'max-lg:-translate-x-full'}"
>
  <div class="flex h-11 items-center justify-between border-b border-[var(--border)] px-3 lg:hidden">
    <span class="text-sm font-medium text-[var(--text-primary)]">Library</span>
    <button
      type="button"
      aria-label="Close sidebar"
      class="rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
      onclick={() => (app.mobileSidebarOpen = false)}
    >
      <X class="h-4 w-4" />
    </button>
  </div>

  <div class="flex-1 overflow-y-auto px-2.5 py-3">
    {#if app.activeWorkspace?.type === 'group' && app.personalWorkspaces.length > 0}
      <button
        type="button"
        class="mb-2.5 flex w-full items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1.5 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        onclick={() => app.selectWorkspace(app.personalWorkspaces[0].id)}
      >
        <ArrowLeft class="h-3 w-3" />
        <span class="truncate">Back to {app.personalWorkspaces[0].name}</span>
      </button>
    {/if}

    <!-- Smart Views -->
    <div class="space-y-0.5">
      <button
        type="button"
        class="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-[13px] transition-colors {app.view === 'all'
          ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        onclick={() => app.setView('all')}
      >
        <span class="flex items-center gap-2">
          <BookMarked class="h-3.5 w-3.5" />
          {app.t('sidebar.allPapers')}
        </span>
        <span class="tabular-nums text-[11px] text-[var(--text-muted)]">{app.items.length}</span>
      </button>

      <button
        type="button"
        class="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-[13px] transition-colors {app.view === 'favorites'
          ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        onclick={() => app.setView('favorites')}
      >
        <span class="flex items-center gap-2">
          <Star class="h-3.5 w-3.5" />
          {app.t('sidebar.favorites')}
        </span>
        <span class="tabular-nums text-[11px] text-[var(--text-muted)]">{favoriteCount}</span>
      </button>

      <button
        type="button"
        class="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-[13px] transition-colors {app.view === 'unread'
          ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        onclick={() => app.setView('unread')}
      >
        <span class="flex items-center gap-2">
          <CircleDot class="h-3.5 w-3.5" />
          {app.t('sidebar.unread')}
        </span>
        <span class="tabular-nums text-[11px] text-[var(--text-muted)]">{unreadCount}</span>
      </button>

      <button
        type="button"
        class="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-[13px] transition-colors {app.view === 'my-publications'
          ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        onclick={() => app.setView('my-publications')}
      >
        <span class="flex items-center gap-2">
          <Award class="h-3.5 w-3.5 text-[var(--accent)]" />
          {app.t('sidebar.myPublications')}
        </span>
        <span class="tabular-nums text-[11px] text-[var(--text-muted)]">{app.myPublicationItems.length}</span>
      </button>

      <button
        type="button"
        class="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-[13px] transition-colors {app.view === 'duplicates'
          ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        onclick={() => app.setView('duplicates')}
      >
        <span class="flex items-center gap-2">
          <Copy class="h-3.5 w-3.5" />
          {app.t('sidebar.duplicates')}
        </span>
        {#if app.duplicateCandidates.length > 0}
          <span class="rounded-full bg-amber-500/15 px-1.5 py-0.5 tabular-nums text-[10px] font-medium text-amber-700 dark:text-amber-300">
            {app.duplicateCandidates.length}
          </span>
        {/if}
      </button>

      <button
        type="button"
        class="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-[13px] transition-colors {app.view === 'trash'
          ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        onclick={() => app.setView('trash')}
      >
        <span class="flex items-center gap-2">
          <Trash2 class="h-3.5 w-3.5" />
          {app.t('sidebar.trash')}
        </span>
        {#if app.trashItems.length > 0}
          <span class="tabular-nums text-[11px] text-[var(--text-muted)]">{app.trashItems.length}</span>
        {/if}
      </button>
    </div>

    <!-- Smart Collections (Dynamic Saved Searches) -->
    <div class="mt-5">
      <div class="mb-1 flex items-center justify-between px-2">
        <span class="text-[11px] font-semibold text-[var(--text-muted)]">{app.t('sidebar.smartCollections')}</span>
        <button
          type="button"
          aria-label="Create smart collection"
          class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          onclick={() => app.openCreateSmartCollection()}
        >
          <Plus class="h-3.5 w-3.5" />
        </button>
      </div>

      {#if app.smartCollections.length === 0}
        <p class="px-2 py-1.5 text-xs text-[var(--text-muted)]">{app.t('sidebar.noSavedFilters')}</p>
      {:else}
        <div class="space-y-0.5">
          {#each app.smartCollections as sc (sc.id)}
            <div
              class="group flex items-center justify-between rounded-md px-2 py-1 text-[13px] transition-colors {app.view === 'smart' && app.activeSmartId === sc.id
                ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
            >
              <button
                type="button"
                class="flex min-w-0 flex-1 items-center gap-2 text-left"
                onclick={() => app.setView('smart', sc.id)}
              >
                <Filter class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                <span class="truncate">{sc.name}</span>
              </button>
              <div class="flex shrink-0 items-center gap-0.5">
                <span class="tabular-nums text-[11px] text-[var(--text-muted)] group-hover:hidden">
                  {app.smartCollectionCounts[sc.id] ?? 0}
                </span>
                <button
                  type="button"
                  aria-label={`Edit ${sc.name}`}
                  class="hidden rounded p-1 text-[var(--text-muted)] hover:text-[var(--text-primary)] group-hover:block"
                  onclick={() => app.openEditSmartCollection(sc)}
                >
                  <Pencil class="h-3 w-3" />
                </button>
                <button
                  type="button"
                  aria-label={`Delete ${sc.name}`}
                  class="hidden rounded p-1 text-[var(--text-muted)] hover:text-[var(--danger)] group-hover:block"
                  onclick={() => app.deleteSmartCollection(sc.id)}
                >
                  <Trash2 class="h-3 w-3" />
                </button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>

    <!-- Nested Collections -->
    <div class="mt-5">
      <div class="mb-1 flex items-center justify-between px-2">
        <span class="text-[11px] font-semibold text-[var(--text-muted)]">{app.t('sidebar.collections')}</span>
        <button
          type="button"
          aria-label="Create collection"
          class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          onclick={() => (addingCollection = !addingCollection)}
        >
          <FolderPlus class="h-3.5 w-3.5" />
        </button>
      </div>

      {#if addingCollection}
        <form onsubmit={handleAddCollection} class="mb-2 flex items-center gap-1 px-1">
          <label for="new-col-root" class="sr-only">Collection name</label>
          <input
            id="new-col-root"
            type="text"
            required
            bind:value={newCollectionName}
            placeholder="Collection name"
            class="min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
          <button
            type="submit"
            class="rounded bg-[var(--accent)] px-2 py-1 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)]"
          >
            Add
          </button>
        </form>
      {/if}

      {#if collectionTree.length === 0}
        <p class="px-2 py-1.5 text-xs text-[var(--text-muted)]">{app.t('sidebar.noCollections')}</p>
      {:else}
        <div class="space-y-0.5">
          {#each collectionTree as node (node.collection.id)}
            <CollectionNode {node} depth={0} />
          {/each}
        </div>
      {/if}
    </div>

    <!-- Colored Tags -->
    <div class="mt-5">
      <div class="mb-1 flex items-center justify-between px-2">
        <span class="text-[11px] font-semibold text-[var(--text-muted)]">{app.t('sidebar.tags')}</span>
        <button
          type="button"
          aria-label="Create tag"
          class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          onclick={() => (addingTag = !addingTag)}
        >
          <Plus class="h-3.5 w-3.5" />
        </button>
      </div>

      {#if addingTag}
        <form onsubmit={handleAddTag} class="mb-2 space-y-2 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-2">
          <label for="new-tag-name" class="sr-only">Tag name</label>
          <input
            id="new-tag-name"
            type="text"
            required
            bind:value={newTagName}
            placeholder="Tag name"
            class="w-full rounded border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-1 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
          <div class="flex flex-wrap items-center gap-1">
            {#each TAG_COLORS as color (color)}
              <button
                type="button"
                aria-label={`Select color ${color}`}
                class="h-4 w-4 rounded-full border-2 transition-transform {newTagColor.toLowerCase() === color.toLowerCase()
                  ? 'scale-110 border-[var(--text-primary)]'
                  : 'border-transparent hover:scale-105'}"
                style={`background-color: ${color};`}
                onclick={() => (newTagColor = color)}
              ></button>
            {/each}
            <label
              class="flex h-4 w-4 cursor-pointer items-center justify-center overflow-hidden rounded-full border border-[var(--border-strong)]"
              title="Custom tag color"
            >
              <input
                type="color"
                aria-label="Custom new tag color"
                bind:value={newTagColor}
                class="h-6 w-6 cursor-pointer border-0 bg-transparent p-0"
              />
            </label>
          </div>
          <div class="flex items-center justify-between gap-2">
            <span class="font-mono text-[10px] text-[var(--text-muted)] uppercase">{newTagColor}</span>
            <button
              type="submit"
              class="rounded bg-[var(--accent)] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)]"
            >
              Add
            </button>
          </div>
        </form>
      {/if}

      {#if app.tags.length === 0}
        <p class="px-2 py-1.5 text-xs text-[var(--text-muted)]">No tags yet.</p>
      {:else}
        <div class="space-y-0.5">
          {#each app.tags as tag (tag.id)}
            {#if editingTagId === tag.id}
              <form
                onsubmit={handleSaveEditTag}
                class="my-1 space-y-2 rounded-md border border-[var(--accent)]/50 bg-[var(--bg-surface)] p-2"
              >
                <label for={`edit-tag-name-${tag.id}`} class="sr-only">Edit tag name</label>
                <input
                  id={`edit-tag-name-${tag.id}`}
                  type="text"
                  required
                  bind:value={editTagName}
                  placeholder="Tag name"
                  class="w-full rounded border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-1 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <div class="flex flex-wrap items-center gap-1">
                  {#each TAG_COLORS as color (color)}
                    <button
                      type="button"
                      aria-label={`Change tag color to ${color}`}
                      class="h-4 w-4 rounded-full border-2 transition-transform {editTagColor.toLowerCase() === color.toLowerCase()
                        ? 'scale-110 border-[var(--text-primary)]'
                        : 'border-transparent hover:scale-105'}"
                      style={`background-color: ${color};`}
                      onclick={() => (editTagColor = color)}
                    ></button>
                  {/each}
                  <label
                    class="flex h-4 w-4 cursor-pointer items-center justify-center overflow-hidden rounded-full border border-[var(--border-strong)]"
                    title="Pick custom color"
                  >
                    <input
                      type="color"
                      aria-label={`Custom color for tag ${tag.name}`}
                      bind:value={editTagColor}
                      class="h-6 w-6 cursor-pointer border-0 bg-transparent p-0"
                    />
                  </label>
                </div>
                <div class="flex items-center justify-between gap-2">
                  <span class="font-mono text-[10px] text-[var(--text-muted)] uppercase">{editTagColor}</span>
                  <div class="flex items-center gap-1">
                    <button
                      type="button"
                      class="rounded px-2 py-0.5 text-[11px] text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                      onclick={() => (editingTagId = null)}
                    >
                      Cancel
                    </button>
                    <button
                      type="submit"
                      class="rounded bg-[var(--accent)] px-2 py-0.5 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)]"
                    >
                      Save
                    </button>
                  </div>
                </div>
              </form>
            {:else}
              <div
                class="group flex items-center justify-between rounded-md px-2 py-1 text-[13px] transition-colors {app.view === 'tag' && app.activeTagId === tag.id
                  ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
                  : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
              >
                <div class="flex min-w-0 flex-1 items-center gap-2">
                  <button
                    type="button"
                    aria-label={`Edit color of tag ${tag.name}`}
                    title="Edit tag color & name"
                    class="h-3 w-3 shrink-0 rounded-full ring-1 ring-black/10 transition-transform hover:scale-125 dark:ring-white/20"
                    style={`background-color: ${tag.color_hex};`}
                    onclick={() => startEditTag(tag)}
                  ></button>
                  <button
                    type="button"
                    class="min-w-0 flex-1 truncate text-left"
                    onclick={() => app.setView('tag', tag.id)}
                  >
                    {tag.name}
                  </button>
                </div>
                <div class="flex shrink-0 items-center gap-0.5">
                  <button
                    type="button"
                    aria-label={`Edit tag ${tag.name}`}
                    title="Edit tag color & name"
                    class="hidden rounded p-1 text-[var(--text-muted)] hover:text-[var(--text-primary)] group-hover:block"
                    onclick={() => startEditTag(tag)}
                  >
                    <Pencil class="h-3 w-3" />
                  </button>
                  <button
                    type="button"
                    aria-label={`Delete tag ${tag.name}`}
                    class="hidden rounded p-1 text-[var(--text-muted)] hover:text-[var(--danger)] group-hover:block"
                    onclick={() => app.deleteTag(tag.id)}
                  >
                    <Trash2 class="h-3 w-3" />
                  </button>
                </div>
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    </div>

    <!-- Group Libraries -->
    <div class="mt-5">
      <div class="mb-1 flex items-center justify-between px-2">
        <span class="text-[11px] font-semibold text-[var(--text-muted)]">Groups</span>
        <button
          type="button"
          aria-label="Create group library"
          class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          onclick={() => (addingGroup = !addingGroup)}
        >
          <Plus class="h-3.5 w-3.5" />
        </button>
      </div>

      {#if addingGroup}
        <form onsubmit={handleAddGroup} class="mb-2 flex items-center gap-1 px-1">
          <label for="new-group-name" class="sr-only">Group name</label>
          <input
            id="new-group-name"
            type="text"
            required
            bind:value={newGroupName}
            placeholder="Lab or research group"
            class="min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
          <button
            type="submit"
            class="rounded bg-[var(--accent)] px-2 py-1 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)]"
          >
            Add
          </button>
        </form>
      {/if}

      {#if app.groupWorkspaces.length === 0}
        <p class="px-2 py-1.5 text-xs text-[var(--text-muted)]">No groups yet. Create one to share papers with collaborators.</p>
      {:else}
        <div class="space-y-0.5">
          {#each app.personalWorkspaces as ws (ws.id)}
            <button
              type="button"
              class="flex w-full items-center justify-between rounded-md px-2 py-1 text-left text-[13px] transition-colors {app.activeWorkspaceId === ws.id
                ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
              onclick={() => app.selectWorkspace(ws.id)}
            >
              <span class="flex min-w-0 items-center gap-2">
                <BookMarked class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                <span class="truncate">{ws.name}</span>
              </span>
              <span class="shrink-0 text-[10px] text-[var(--text-muted)]">personal</span>
            </button>
          {/each}
          {#each app.groupWorkspaces as group (group.id)}
            {#if confirmDeleteGroupId === group.id}
              <div class="flex items-center justify-between gap-1.5 rounded-md border border-red-500/35 bg-red-500/10 px-2 py-1.5 text-[11px]">
                <span class="min-w-0 truncate text-[var(--text-primary)]">Delete "{group.name}"?</span>
                <div class="flex shrink-0 items-center gap-1">
                  <button
                    type="button"
                    disabled={deletingGroupId === group.id}
                    class="inline-flex items-center gap-1 rounded bg-[var(--danger)] px-1.5 py-0.5 text-[10px] font-medium text-white hover:opacity-90 disabled:opacity-60"
                    onclick={() => handleDeleteGroup(group.id)}
                  >
                    {#if deletingGroupId === group.id}
                      <Loader2 class="h-2.5 w-2.5 animate-spin" />
                    {/if}
                    Delete
                  </button>
                  <button
                    type="button"
                    disabled={deletingGroupId === group.id}
                    class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                    onclick={() => (confirmDeleteGroupId = null)}
                  >
                    Cancel
                  </button>
                </div>
              </div>
            {:else}
              <div
                class="group flex items-center justify-between gap-1 rounded-md px-2 py-1 text-[13px] transition-colors {app.activeWorkspaceId === group.id
                  ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
                  : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
              >
                <button
                  type="button"
                  class="flex min-w-0 flex-1 items-center gap-2 text-left"
                  onclick={() => app.selectWorkspace(group.id)}
                >
                  <Users class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                  <span class="truncate">{group.name}</span>
                </button>
                <div class="flex shrink-0 items-center gap-0.5">
                  {#if app.activeWorkspaceId === group.id}
                    <span class="shrink-0 rounded bg-[var(--accent)]/15 px-1.5 py-0.5 text-[9.5px] font-semibold text-[var(--accent-text)] group-hover:hidden">
                      Active
                    </span>
                  {:else if !app.isTauri}
                    <button
                      type="button"
                      aria-label={`Manage members of ${group.name}`}
                      title="Manage members"
                      class="hidden rounded px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-muted)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] group-hover:block"
                      onclick={async () => {
                        if (app.activeWorkspaceId !== group.id) {
                          await app.selectWorkspace(group.id);
                        }
                        app.openSettings('members');
                      }}
                    >
                      Members
                    </button>
                  {/if}
                  <button
                    type="button"
                    aria-label={`Delete group ${group.name}`}
                    title="Delete group"
                    class="rounded p-1 text-[var(--text-muted)] opacity-0 transition-opacity hover:text-[var(--danger)] focus:opacity-100 group-hover:opacity-100"
                    onclick={(e) => {
                      e.stopPropagation();
                      confirmDeleteGroupId = group.id;
                    }}
                  >
                    <Trash2 class="h-3 w-3" />
                  </button>
                </div>
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <!-- Footer runtime indicator -->
  <div class="flex items-center justify-between border-t border-[var(--border)] px-3 py-2 text-[11px] text-[var(--text-muted)]">
    <span class="flex items-center gap-1.5">
      <TagIcon class="h-3 w-3" />
      {app.isTauri ? 'Desktop offline-first' : 'Self-hosted web'}
    </span>
    <span class="font-mono uppercase">{app.defaultCitationStyle}</span>
  </div>
</aside>
