<script lang="ts">
  import { BookOpen, Loader2 } from 'lucide-svelte';
  import { app } from '$lib/stores/app.svelte';

  let mode = $state<'login' | 'register'>('login');
  let email = $state('');
  let username = $state('');
  let displayName = $state('');
  let password = $state('');
  let errorMessage = $state('');

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    errorMessage = '';
    try {
      if (mode === 'login') {
        await app.login(email.trim(), password);
      } else {
        await app.register({
          email: email.trim(),
          username: username.trim(),
          password,
          display_name: displayName.trim() || undefined
        });
      }
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : 'Authentication failed';
    }
  }
</script>

<div class="flex h-full w-full items-center justify-center bg-[var(--bg-canvas)] px-4">
  <div class="w-full max-w-[400px] rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-7 shadow-sm">
    <div class="mb-6 flex items-center gap-3">
      <div class="flex h-9 w-9 items-center justify-center rounded-lg bg-[var(--accent)] text-white">
        <BookOpen class="h-5 w-5" />
      </div>
      <div>
        <h1 class="font-serif text-xl font-semibold leading-tight text-[var(--text-primary)]">Sitasia</h1>
        <p class="text-xs text-[var(--text-muted)]">Self-hosted research library</p>
      </div>
    </div>

    <div class="mb-5 grid grid-cols-2 rounded-lg bg-[var(--bg-subtle)] p-1 text-xs font-medium">
      <button
        type="button"
        class="rounded-md py-1.5 transition-colors {mode === 'login'
          ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
          : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
        onclick={() => {
          mode = 'login';
          errorMessage = '';
        }}
      >
        Sign in
      </button>
      <button
        type="button"
        class="rounded-md py-1.5 transition-colors {mode === 'register'
          ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
          : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
        onclick={() => {
          mode = 'register';
          errorMessage = '';
        }}
      >
        Create account
      </button>
    </div>

    <form onsubmit={handleSubmit} class="space-y-4">
      <div>
        <label for="auth-email" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
          {mode === 'login' ? 'Email or username' : 'Email address'}
        </label>
        <input
          id="auth-email"
          type={mode === 'login' ? 'text' : 'email'}
          required
          autocomplete={mode === 'login' ? 'username' : 'email'}
          bind:value={email}
          placeholder={mode === 'login' ? 'researcher@university.edu' : 'you@university.edu'}
          class="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] px-3 py-2 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        />
      </div>

      {#if mode === 'register'}
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label for="auth-username" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
              Username
            </label>
            <input
              id="auth-username"
              type="text"
              required
              minlength="3"
              bind:value={username}
              placeholder="ada_lovelace"
              class="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] px-3 py-2 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>
          <div>
            <label for="auth-display" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
              Display name
            </label>
            <input
              id="auth-display"
              type="text"
              bind:value={displayName}
              placeholder="Ada Lovelace"
              class="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] px-3 py-2 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>
        </div>
      {/if}

      <div>
        <label for="auth-password" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
          Password
        </label>
        <input
          id="auth-password"
          type="password"
          required
          minlength={mode === 'register' ? 8 : 1}
          autocomplete={mode === 'login' ? 'current-password' : 'new-password'}
          bind:value={password}
          placeholder="••••••••"
          class="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] px-3 py-2 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none"
        />
      </div>

      {#if errorMessage}
        <p role="alert" class="rounded-lg border border-red-300 bg-red-50 px-3 py-2 text-xs text-red-700 dark:border-red-900/60 dark:bg-red-950/40 dark:text-red-300">
          {errorMessage}
        </p>
      {/if}

      <button
        type="submit"
        disabled={app.authLoading}
        class="flex w-full items-center justify-center gap-2 rounded-lg bg-[var(--accent)] px-4 py-2 text-sm font-medium text-white transition-colors hover:bg-[var(--accent-hover)] disabled:opacity-60"
      >
        {#if app.authLoading}
          <Loader2 class="h-4 w-4 animate-spin" />
        {/if}
        {mode === 'login' ? 'Sign in' : 'Create account'}
      </button>
    </form>
  </div>
</div>
