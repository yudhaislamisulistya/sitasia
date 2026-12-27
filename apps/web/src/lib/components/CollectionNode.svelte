<script lang="ts">
  import { ChevronDown, ChevronRight, Folder, FolderPlus, Trash2 } from 'lucide-svelte';
  import CollectionNode from './CollectionNode.svelte';
  import { app } from '$lib/stores/app.svelte';
  import type { CollectionTreeNode } from '$lib/utils/format';

  let {
    node,
    depth = 0
  }: {
    node: CollectionTreeNode;
    depth?: number;
  } = $props();

  let expanded = $state(true);
  let addingChild = $state(false);
  let childName = $state('');

  const isActive = $derived(
    app.view === 'collection' && app.activeCollectionId === node.collection.id
  );

  async function submitChild(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = childName.trim();
    if (!trimmed) return;
    try {
      await app.createCollection(trimmed, node.collection.id);
      childName = '';
      addingChild = false;
      expanded = true;
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to create sub-collection', 'error');
    }
  }
</script>

<div>
  <div
    class="group flex items-center gap-0.5 rounded-md pr-1 text-[13px] transition-colors {isActive
      ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
      : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
    style={`padding-left: ${depth * 14 + 4}px;`}
  >
    <button
      type="button"
      aria-label={expanded ? 'Collapse collection' : 'Expand collection'}
      class="flex h-6 w-5 shrink-0 items-center justify-center rounded text-[var(--text-muted)] hover:text-[var(--text-primary)] {node.children.length === 0
        ? 'invisible'
        : ''}"
      onclick={() => (expanded = !expanded)}
    >
      {#if expanded}
        <ChevronDown class="h-3.5 w-3.5" />
      {:else}
        <ChevronRight class="h-3.5 w-3.5" />
      {/if}
    </button>

    <button
      type="button"
      class="flex min-w-0 flex-1 items-center gap-1.5 py-1.5 text-left"
      onclick={() => app.setView('collection', node.collection.id)}
    >
      <Folder class="h-3.5 w-3.5 shrink-0" />
      <span class="truncate">{node.collection.name}</span>
    </button>

    <div class="hidden shrink-0 items-center gap-0.5 group-hover:flex">
      <button
        type="button"
        aria-label={`Add sub-collection inside ${node.collection.name}`}
        class="rounded p-1 text-[var(--text-muted)] hover:bg-black/5 hover:text-[var(--text-primary)] dark:hover:bg-white/10"
        onclick={() => (addingChild = !addingChild)}
      >
        <FolderPlus class="h-3 w-3" />
      </button>
      <button
        type="button"
        aria-label={`Delete ${node.collection.name}`}
        class="rounded p-1 text-[var(--text-muted)] hover:bg-black/5 hover:text-[var(--danger)] dark:hover:bg-white/10"
        onclick={() => app.deleteCollection(node.collection.id)}
      >
        <Trash2 class="h-3 w-3" />
      </button>
    </div>
  </div>

  {#if addingChild}
    <form
      onsubmit={submitChild}
      class="my-1 flex items-center gap-1 pr-1"
      style={`padding-left: ${(depth + 1) * 14 + 20}px;`}
    >
      <label for={`subcol-${node.collection.id}`} class="sr-only">Sub-collection name</label>
      <input
        id={`subcol-${node.collection.id}`}
        type="text"
        required
        bind:value={childName}
        placeholder="Sub-collection name"
        class="min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-1 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
      />
      <button
        type="submit"
        class="rounded bg-[var(--accent)] px-2 py-1 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)]"
      >
        Add
      </button>
    </form>
  {/if}

  {#if expanded && node.children.length > 0}
    {#each node.children as child (child.collection.id)}
      <CollectionNode node={child} depth={depth + 1} />
    {/each}
  {/if}
</div>
