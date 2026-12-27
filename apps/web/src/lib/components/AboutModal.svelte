<script lang="ts">
  import { ExternalLink, Info, Puzzle, X } from 'lucide-svelte';
  import { app } from '$lib/stores/app.svelte';

  function close() {
    app.aboutOpen = false;
  }
</script>

{#if app.aboutOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/45 px-4 backdrop-blur-[1px]">
    <button type="button" aria-label="Close about dialog" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label="About Sitasia"
      class="relative z-10 w-full max-w-md overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] shadow-2xl"
    >
      <div class="flex items-center justify-between border-b border-[var(--border)] px-5 py-3.5">
        <div class="flex items-center gap-2">
          <Info class="h-4 w-4 text-[var(--accent)]" />
          <h2 class="text-sm font-semibold text-[var(--text-primary)]">About Sitasia</h2>
        </div>
        <button type="button" aria-label="Close" class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]" onclick={close}>
          <X class="h-4 w-4" />
        </button>
      </div>

      <div class="space-y-4 p-5 text-xs">
        <div class="flex items-center gap-3.5">
          <img
            src={app.theme === 'dark' ? '/brand/symbol-dark.svg' : '/brand/symbol-light.svg'}
            alt="Sitasia logo"
            class="h-12 w-12 shrink-0 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-1.5 object-contain"
          />
          <div>
            <div class="flex items-center gap-2">
              <h3 class="text-base font-semibold text-[var(--text-primary)]">Sitasia</h3>
              <span class="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 font-mono text-[10px] font-semibold text-[var(--accent-text)]">
                v0.2.0
              </span>
            </div>
            <p class="mt-0.5 text-[11px] text-[var(--text-muted)]">
              Fast, offline-first scientific reference &amp; citation manager ({app.isTauri ? 'Desktop App' : 'Self-Hosted Server'}).
            </p>
          </div>
        </div>

        <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3.5 space-y-1.5">
          <div class="text-[11px] font-semibold text-[var(--text-muted)]">Developer / Pengembang</div>
          <div class="text-sm font-semibold text-[var(--text-primary)]">Yudha Islami Sulistya</div>
          <a
            href="https://github.com/yudhaislamisulistya/sitasia"
            target="_blank"
            rel="noopener noreferrer"
            class="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--accent)] hover:underline"
          >
            github.com/yudhaislamisulistya/sitasia
            <ExternalLink class="h-3 w-3" />
          </a>
          <div class="pt-1 text-[11px] text-[var(--text-secondary)]">
            License: <strong class="text-[var(--text-primary)]">AGPL-3.0 (Open Source)</strong>
          </div>
          <div class="text-[11px] leading-relaxed text-[var(--text-muted)]">
            Built with Rust, Axum, Tauri v2, Svelte 5, Hayagriva CSL 1.0.2, SQLite FTS5 &amp; PostgreSQL.
          </div>
        </div>

        <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3 space-y-1.5">
          <div class="text-[11px] font-semibold text-[var(--text-muted)]">Keyboard shortcuts</div>
          <div class="flex items-center justify-between text-[11px]">
            <span class="text-[var(--text-secondary)]">Command palette</span>
            <kbd class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-1.5 py-0.5 font-mono text-[10px]">⌘ / Ctrl + K</kbd>
          </div>
          <div class="flex items-center justify-between text-[11px]">
            <span class="text-[var(--text-secondary)]">Quick copy citation</span>
            <kbd class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-1.5 py-0.5 font-mono text-[10px]">⌘ / Ctrl + Shift + C</kbd>
          </div>
          <div class="flex items-center justify-between text-[11px]">
            <span class="text-[var(--text-secondary)]">Close active drawer or menu</span>
            <kbd class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-1.5 py-0.5 font-mono text-[10px]">Esc</kbd>
          </div>
        </div>

        <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
          <button
            type="button"
            class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            onclick={() => {
              close();
              app.openSettings('plugins');
            }}
          >
            <Puzzle class="h-3.5 w-3.5 text-[var(--accent)]" />
            Office Plugins
          </button>
          <div class="flex items-center gap-2">
            <a
              href="https://github.com/yudhaislamisulistya/sitasia/issues"
              target="_blank"
              rel="noopener noreferrer"
              class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] px-2.5 py-1.5 font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            >
              Report issue
              <ExternalLink class="h-3 w-3" />
            </a>
            <button
              type="button"
              class="rounded-md bg-[var(--accent)] px-3.5 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
              onclick={close}
            >
              Close
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
{/if}
