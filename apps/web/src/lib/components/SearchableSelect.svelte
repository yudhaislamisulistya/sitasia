<script lang="ts">
  import { Check, ChevronDown, Search } from 'lucide-svelte';

  export interface SelectOption {
    value: string;
    label: string;
    description?: string;
    color?: string;
  }

  let {
    id = undefined,
    ariaLabel = undefined,
    options = [],
    value = $bindable(''),
    placeholder = 'Select…',
    searchPlaceholder = 'Search…',
    size = 'md',
    disabled = false,
    class: className = '',
    onchange
  }: {
    id?: string;
    ariaLabel?: string;
    options: SelectOption[];
    value?: string;
    placeholder?: string;
    searchPlaceholder?: string;
    size?: 'sm' | 'md';
    disabled?: boolean;
    class?: string;
    onchange?: (value: string) => void;
  } = $props();

  let open = $state(false);
  let query = $state('');
  let highlightedIndex = $state(0);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let searchEl = $state<HTMLInputElement | null>(null);
  let menuStyle = $state('');
  let openedAt = 0;

  function portal(node: HTMLElement) {
    if (typeof document === 'undefined') return {};
    document.body.appendChild(node);
    return {
      destroy() {
        node.remove();
      }
    };
  }

  const selectedOption = $derived(options.find((opt) => opt.value === value) ?? null);

  const filteredOptions = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter(
      (opt) =>
        opt.label.toLowerCase().includes(q) ||
        (opt.description?.toLowerCase().includes(q) ?? false) ||
        opt.value.toLowerCase().includes(q)
    );
  });

  $effect(() => {
    if (highlightedIndex >= filteredOptions.length) {
      highlightedIndex = Math.max(0, filteredOptions.length - 1);
    }
  });

  function updatePosition() {
    if (!triggerEl || typeof window === 'undefined') return;
    const rect = triggerEl.getBoundingClientRect();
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

    if (openUpward) {
      menuStyle = `left:${Math.round(left)}px;bottom:${Math.round(window.innerHeight - rect.top + 4)}px;width:${Math.round(minWidth)}px;max-height:${Math.round(available)}px;`;
    } else {
      menuStyle = `left:${Math.round(left)}px;top:${Math.round(rect.bottom + 4)}px;width:${Math.round(minWidth)}px;max-height:${Math.round(available)}px;`;
    }
  }

  function openMenu() {
    if (disabled) return;
    query = '';
    const idx = options.findIndex((o) => o.value === value);
    highlightedIndex = idx >= 0 ? idx : 0;
    openedAt = typeof performance !== 'undefined' ? performance.now() : Date.now();
    updatePosition();
    open = true;
    queueMicrotask(() => {
      updatePosition();
      searchEl?.focus({ preventScroll: true });
    });
  }

  function closeMenu(returnFocus = false) {
    open = false;
    query = '';
    if (returnFocus) {
      triggerEl?.focus();
    }
  }

  function selectOption(opt: SelectOption) {
    value = opt.value;
    onchange?.(opt.value);
    closeMenu(true);
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (!open) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp' || event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        openMenu();
      }
      return;
    }

    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      closeMenu(true);
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      if (filteredOptions.length > 0) {
        highlightedIndex = (highlightedIndex + 1) % filteredOptions.length;
      }
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      if (filteredOptions.length > 0) {
        highlightedIndex = (highlightedIndex - 1 + filteredOptions.length) % filteredOptions.length;
      }
    } else if (event.key === 'Enter') {
      event.preventDefault();
      const target = filteredOptions[highlightedIndex];
      if (target) selectOption(target);
    }
  }

  $effect(() => {
    if (!open || typeof window === 'undefined') return;
    const onResize = () => updatePosition();
    const onScroll = (event: Event) => {
      const target = event.target as HTMLElement | null;
      if (target?.closest('[data-searchable-select-menu]')) return;
      const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
      if (now - openedAt < 150) {
        updatePosition();
        return;
      }
      if (triggerEl) {
        const rect = triggerEl.getBoundingClientRect();
        if (rect.bottom < 0 || rect.top > window.innerHeight) {
          closeMenu(false);
          return;
        }
      }
      updatePosition();
    };
    window.addEventListener('resize', onResize);
    window.addEventListener('scroll', onScroll, true);
    return () => {
      window.removeEventListener('resize', onResize);
      window.removeEventListener('scroll', onScroll, true);
    };
  });

  const heightClass = $derived(size === 'sm' ? 'h-[30px] px-2 text-[11px]' : 'h-[34px] px-2.5 text-xs');
</script>

<div class="relative {className}">
  <button
    bind:this={triggerEl}
    {id}
    type="button"
    role="combobox"
    aria-label={ariaLabel}
    aria-expanded={open}
    aria-haspopup="listbox"
    aria-controls={id ? `${id}-listbox` : undefined}
    {disabled}
    onclick={() => (open ? closeMenu(false) : openMenu())}
    onkeydown={handleKeyDown}
    class="box-border inline-flex w-full items-center justify-between gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] text-left leading-none text-[var(--text-primary)] transition-colors hover:border-[var(--border-strong)] focus:border-[var(--accent)] focus:outline-none disabled:cursor-not-allowed disabled:opacity-55 {heightClass}"
  >
    <span class="flex min-w-0 flex-1 items-center gap-1.5 truncate">
      {#if selectedOption?.color}
        <span
          class="h-2 w-2 shrink-0 rounded-full"
          style={`background-color: ${selectedOption.color};`}
          aria-hidden="true"
        ></span>
      {/if}
      <span class="truncate {selectedOption ? 'text-[var(--text-primary)]' : 'text-[var(--text-muted)]'}">
        {selectedOption ? selectedOption.label : placeholder}
      </span>
    </span>
    <ChevronDown class="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)] transition-transform {open ? 'rotate-180' : ''}" />
  </button>

  {#if open}
    <div use:portal>
      <button
        type="button"
        aria-label="Close dropdown"
        tabindex="-1"
        class="fixed inset-0 z-[115] cursor-default bg-transparent"
        onclick={() => closeMenu(false)}
      ></button>
      <div
        data-searchable-select-menu
        style={menuStyle}
        class="fixed z-[120] flex flex-col overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] shadow-xl"
      >
      <div class="relative shrink-0 border-b border-[var(--border)] p-1.5">
        <Search class="pointer-events-none absolute left-3 top-1/2 h-3 w-3 -translate-y-1/2 text-[var(--text-muted)]" />
        <input
          bind:this={searchEl}
          type="search"
          bind:value={query}
          onkeydown={handleKeyDown}
          placeholder={searchPlaceholder}
          autocomplete="off"
          class="box-border h-[28px] w-full rounded border border-[var(--border)] bg-[var(--bg-canvas)] pl-6 pr-2 text-[11px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        />
      </div>

      <div
        id={id ? `${id}-listbox` : undefined}
        role="listbox"
        class="min-h-0 flex-1 overflow-y-auto p-1"
      >
        {#if filteredOptions.length === 0}
          <div class="px-2 py-3 text-center text-[11px] text-[var(--text-muted)]">
            No matching options
          </div>
        {:else}
          {#each filteredOptions as opt, idx (opt.value || `empty-${idx}`)}
            <button
              type="button"
              role="option"
              aria-selected={opt.value === value}
              onmouseenter={() => (highlightedIndex = idx)}
              onclick={() => selectOption(opt)}
              class="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors {idx === highlightedIndex
                ? 'bg-[var(--bg-hover)]'
                : ''} {opt.value === value
                ? 'font-medium text-[var(--accent-text)]'
                : 'text-[var(--text-primary)]'}"
            >
              <span class="flex min-w-0 flex-1 items-center gap-2">
                {#if opt.color}
                  <span
                    class="h-2.5 w-2.5 shrink-0 rounded-full"
                    style={`background-color: ${opt.color};`}
                    aria-hidden="true"
                  ></span>
                {/if}
                <span class="min-w-0 flex-1">
                  <span class="block truncate">{opt.label}</span>
                  {#if opt.description}
                    <span class="block truncate text-[10px] font-normal text-[var(--text-muted)]">
                      {opt.description}
                    </span>
                  {/if}
                </span>
              </span>
              {#if opt.value === value}
                <Check class="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
              {/if}
            </button>
          {/each}
        {/if}
      </div>
    </div>
    </div>
  {/if}
</div>
