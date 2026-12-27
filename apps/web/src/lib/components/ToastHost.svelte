<script lang="ts">
  import { CheckCircle2, Info, X, XCircle } from 'lucide-svelte';
  import { app } from '$lib/stores/app.svelte';
</script>

<div
  aria-live="polite"
  aria-atomic="true"
  class="pointer-events-none fixed bottom-4 right-4 z-50 flex w-full max-w-sm flex-col gap-2 px-4 sm:px-0"
>
  {#each app.toasts as toast (toast.id)}
    <div
      role="status"
      class="pointer-events-auto flex items-center gap-2.5 rounded-lg border px-3 py-2.5 text-xs font-medium shadow-lg backdrop-blur-xs {toast.kind === 'success'
        ? 'border-emerald-300 bg-emerald-50 text-emerald-900 dark:border-emerald-900/70 dark:bg-emerald-950/90 dark:text-emerald-200'
        : toast.kind === 'error'
          ? 'border-red-300 bg-red-50 text-red-900 dark:border-red-900/70 dark:bg-red-950/90 dark:text-red-200'
          : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-primary)]'}"
    >
      {#if toast.kind === 'success'}
        <CheckCircle2 class="h-4 w-4 shrink-0 text-emerald-600 dark:text-emerald-400" />
      {:else if toast.kind === 'error'}
        <XCircle class="h-4 w-4 shrink-0 text-red-600 dark:text-red-400" />
      {:else}
        <Info class="h-4 w-4 shrink-0 text-[var(--accent)]" />
      {/if}
      <span class="min-w-0 flex-1">{toast.message}</span>
      <button
        type="button"
        aria-label="Dismiss notification"
        class="rounded p-0.5 opacity-70 hover:opacity-100"
        onclick={() => app.dismissToast(toast.id)}
      >
        <X class="h-3.5 w-3.5" />
      </button>
    </div>
  {/each}
</div>
