<script lang="ts">
  import {
    Award,
    Check,
    ExternalLink,
    Loader2,
    Plus,
    RefreshCw,
    Search,
    Trash2,
    Upload,
    UserCheck
  } from 'lucide-svelte';
  import type { AuthorProfileSummary, PaperSearchResult } from '$lib/api/types';
  import { app } from '$lib/stores/app.svelte';
  import { formatAuthorsShort } from '$lib/utils/format';

  let authorQuery = $state('');
  let searchingProfiles = $state(false);
  let profileCandidates = $state<AuthorProfileSummary[]>([]);

  let orcidInput = $state('');
  let sintaIdInput = $state('');
  let scholarUrlInput = $state('');

  let syncingWorks = $state(false);
  let remoteWorks = $state<PaperSearchResult[]>([]);
  let syncWarnings = $state<string[]>([]);
  let bibImporting = $state(false);
  let bibInputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    const p = app.claimedProfile;
    if (p) {
      if (!orcidInput && p.orcid) orcidInput = p.orcid;
      if (!sintaIdInput && p.sinta_id) sintaIdInput = p.sinta_id;
      if (!scholarUrlInput && p.scholar_url) scholarUrlInput = p.scholar_url;
    }
  });

  const existingDois = $derived(
    new Set(
      app.items
        .map((i) => i.doi?.trim().toLowerCase())
        .filter((d): d is string => Boolean(d))
    )
  );
  const existingTitles = $derived(
    new Set(app.items.map((i) => i.title.trim().toLowerCase()))
  );

  function findExistingItem(work: PaperSearchResult) {
    if (work.doi) {
      const d = work.doi.trim().toLowerCase();
      const byDoi = app.items.find((i) => i.doi?.trim().toLowerCase() === d);
      if (byDoi) return byDoi;
    }
    const t = work.title.trim().toLowerCase();
    return app.items.find((i) => i.title.trim().toLowerCase() === t) ?? null;
  }

  function isWorkAlreadyTracked(work: PaperSearchResult): boolean {
    if (work.doi && existingDois.has(work.doi.trim().toLowerCase())) return true;
    return existingTitles.has(work.title.trim().toLowerCase());
  }

  const publicationsByYear = $derived.by(() => {
    const counts = new Map<number, number>();
    const source = remoteWorks.length > 0 ? remoteWorks : app.myPublicationItems;
    for (const entry of source) {
      if (entry.year && entry.year >= 1980 && entry.year <= 2100) {
        counts.set(entry.year, (counts.get(entry.year) ?? 0) + 1);
      }
    }
    const sorted = Array.from(counts.entries()).sort((a, b) => a[0] - b[0]).slice(-10);
    const max = sorted.reduce((m, [, c]) => Math.max(m, c), 1);
    return { bars: sorted, max };
  });

  async function handleSearchAuthors(event: SubmitEvent) {
    event.preventDefault();
    if (!authorQuery.trim()) return;
    if (!app.requireOnline('author profile search')) return;
    searchingProfiles = true;
    try {
      profileCandidates = await app.api.searchAuthorProfiles(authorQuery.trim());
      if (profileCandidates.length === 0) {
        app.notify('No OpenAlex author profile found for that name', 'info');
      }
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Author search failed', 'error');
    } finally {
      searchingProfiles = false;
    }
  }

  async function claimOpenAlexProfile(profile: AuthorProfileSummary) {
    orcidInput = profile.orcid ?? orcidInput;
    app.setClaimedProfile({
      openalex_id: profile.id,
      display_name: profile.display_name,
      affiliation: profile.affiliation ?? null,
      orcid: (profile.orcid ?? orcidInput.trim()) || null,
      sinta_id: sintaIdInput.trim() || null,
      scholar_url: scholarUrlInput.trim() || null,
      cited_by_count: profile.cited_by_count,
      h_index: profile.h_index ?? null,
      i10_index: profile.i10_index ?? null
    });
    profileCandidates = [];
    app.notify(`Claimed profile: ${profile.display_name}`, 'success');
    await handleSyncWorks();
  }

  async function saveProfileIdentifiers() {
    const existing = app.claimedProfile;
    app.setClaimedProfile({
      openalex_id: existing?.openalex_id ?? null,
      display_name: existing?.display_name || authorQuery.trim() || 'My Profile',
      affiliation: existing?.affiliation ?? null,
      orcid: orcidInput.trim() || null,
      sinta_id: sintaIdInput.trim() || null,
      scholar_url: scholarUrlInput.trim() || null,
      cited_by_count: existing?.cited_by_count ?? 0,
      h_index: existing?.h_index ?? null,
      i10_index: existing?.i10_index ?? null,
      sinta_score_overall: existing?.sinta_score_overall ?? null,
      sinta_score_3yr: existing?.sinta_score_3yr ?? null,
      last_synced_at: existing?.last_synced_at ?? null
    });
    await handleSyncWorks();
  }

  async function handleSyncWorks() {
    if (!app.requireOnline('author profile sync')) return;
    const profile = app.claimedProfile;
    const hasAny =
      Boolean(profile?.openalex_id) || Boolean(orcidInput.trim()) || Boolean(sintaIdInput.trim());
    if (!hasAny) {
      app.notify('Claim an OpenAlex profile or enter an ORCID / SINTA Author ID first', 'info');
      return;
    }

    syncingWorks = true;
    syncWarnings = [];
    try {
      const resp = await app.api.fetchAuthorWorks({
        openalex_id: profile?.openalex_id ?? null,
        orcid: orcidInput.trim() || profile?.orcid || null,
        sinta_id: sintaIdInput.trim() || profile?.sinta_id || null
      });
      remoteWorks = resp.works;
      syncWarnings = resp.warnings;
      app.setClaimedProfile({
        openalex_id: resp.profile.source === 'openalex' ? resp.profile.id : profile?.openalex_id ?? null,
        display_name: resp.profile.display_name,
        affiliation: resp.profile.affiliation ?? profile?.affiliation ?? null,
        orcid: (resp.profile.orcid ?? orcidInput.trim()) || null,
        sinta_id: sintaIdInput.trim() || resp.sinta?.sinta_id || profile?.sinta_id || null,
        scholar_url: scholarUrlInput.trim() || profile?.scholar_url || null,
        cited_by_count: resp.profile.cited_by_count,
        h_index: resp.profile.h_index ?? null,
        i10_index: resp.profile.i10_index ?? null,
        sinta_score_overall: resp.sinta?.sinta_score_overall ?? profile?.sinta_score_overall ?? null,
        sinta_score_3yr: resp.sinta?.sinta_score_3yr ?? profile?.sinta_score_3yr ?? null,
        last_synced_at: new Date().toISOString()
      });
      app.notify(`Synced ${resp.works.length} publication(s) from claimed profile`, 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to sync publications', 'error');
    } finally {
      syncingWorks = false;
    }
  }

  async function claimSingleWork(work: PaperSearchResult) {
    const existing = findExistingItem(work);
    if (existing) {
      if (existing.extra_json?.my_publication !== true) {
        await app.updateItem(existing.id, {
          extra_json: { ...existing.extra_json, my_publication: true }
        });
        app.notify(`Claimed existing paper "${existing.title}"`, 'success');
      }
      return;
    }
    await app.createItem({
      item_type: work.item_type,
      title: work.title,
      authors: work.authors,
      year: work.year ?? undefined,
      venue: work.venue ?? undefined,
      publisher: work.publisher ?? undefined,
      doi: work.doi ?? undefined,
      arxiv_id: work.arxiv_id ?? undefined,
      url: work.url ?? undefined,
      abstract_text: work.abstract_text ?? undefined,
      extra_json: { my_publication: true }
    });
  }

  async function claimAllNewWorks() {
    let added = 0;
    for (const work of remoteWorks) {
      const existing = findExistingItem(work);
      if (existing) {
        if (existing.extra_json?.my_publication !== true) {
          await app.updateItem(existing.id, {
            extra_json: { ...existing.extra_json, my_publication: true }
          });
          added += 1;
        }
        continue;
      }
      try {
        await app.createItem({
          item_type: work.item_type,
          title: work.title,
          authors: work.authors,
          year: work.year ?? undefined,
          venue: work.venue ?? undefined,
          publisher: work.publisher ?? undefined,
          doi: work.doi ?? undefined,
          arxiv_id: work.arxiv_id ?? undefined,
          url: work.url ?? undefined,
          abstract_text: work.abstract_text ?? undefined,
          extra_json: { my_publication: true }
        });
        added += 1;
      } catch {
        // continue claiming remaining works
      }
    }
    app.notify(`Claimed ${added} publication(s) into My Publications`, 'success');
  }

  async function handleScholarBibFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    const wid = app.activeWorkspaceId;
    if (!file || !wid) return;

    bibImporting = true;
    try {
      const content = await file.text();
      const res = await app.api.importItems(wid, 'bibtex', content);
      for (const item of res.items) {
        await app.api.updateItem(wid, item.id, {
          extra_json: { ...item.extra_json, my_publication: true }
        });
      }
      await app.refreshWorkspaceData();
      app.notify(
        `Imported & claimed ${res.imported} publication(s) from Google Scholar .bib`,
        'success'
      );
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to import Google Scholar .bib', 'error');
    } finally {
      bibImporting = false;
    }
  }
</script>

<section class="flex min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg-surface)]" aria-label="My Publications">
  <div class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] px-4 py-2.5">
    <div class="flex items-center gap-2">
      <Award class="h-4 w-4 text-[var(--accent)]" />
      <h1 class="text-sm font-semibold text-[var(--text-primary)]">My Publications</h1>
      <span class="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 tabular-nums text-[11px] font-medium text-[var(--text-muted)]">
        {app.myPublicationItems.length} claimed
      </span>
    </div>

    <div class="flex flex-wrap items-center gap-1.5 text-xs">
      <input
        bind:this={bibInputEl}
        type="file"
        accept=".bib,text/plain"
        class="hidden"
        onchange={handleScholarBibFile}
      />
      <button
        type="button"
        disabled={bibImporting}
        onclick={() => bibInputEl?.click()}
        class="box-border inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-55"
      >
        {#if bibImporting}
          <Loader2 class="h-3 w-3 animate-spin" />
        {:else}
          <Upload class="h-3 w-3" />
        {/if}
        Import Google Scholar .bib
      </button>

      {#if app.claimedProfile}
        <button
          type="button"
          disabled={syncingWorks || !app.isOnline}
          title={app.isOnline ? 'Sync remote publications' : 'Offline — remote sync unavailable'}
          onclick={() => void handleSyncWorks()}
          class="box-border inline-flex h-[30px] items-center gap-1 rounded-md bg-[var(--accent)] px-2.5 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-55"
        >
          <RefreshCw class="h-3 w-3 {syncingWorks ? 'animate-spin' : ''}" />
          Sync Profile
        </button>
      {/if}
    </div>
  </div>

  <div class="min-h-0 flex-1 overflow-y-auto p-4 space-y-4 text-xs">
    <!-- Profile Claim Card -->
    <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4 space-y-3">
      <div class="flex flex-wrap items-start justify-between gap-2">
        <div>
          <h2 class="font-semibold text-[var(--text-primary)]">
            {app.claimedProfile ? app.claimedProfile.display_name : 'Claim Your Researcher Profile'}
          </h2>
          <p class="mt-0.5 text-[11px] text-[var(--text-muted)]">
            {app.claimedProfile?.affiliation ??
              'Search OpenAlex by name or link your ORCID, SINTA Author ID, and Google Scholar profile.'}
          </p>
        </div>
        {#if app.claimedProfile}
          <button
            type="button"
            onclick={() => {
              app.setClaimedProfile(null);
              remoteWorks = [];
            }}
            class="inline-flex items-center gap-1 rounded px-2 py-1 text-[11px] text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
          >
            <Trash2 class="h-3 w-3" />
            Unlink
          </button>
        {/if}
      </div>

      <form onsubmit={handleSearchAuthors} class="flex flex-wrap gap-2">
        <input
          type="search"
          bind:value={authorQuery}
          placeholder="Search OpenAlex author name (e.g. Yudha Islami Sulistya)…"
          class="box-border h-[34px] min-w-[200px] flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
        />
        <button
          type="submit"
          disabled={searchingProfiles || !authorQuery.trim() || !app.isOnline}
          title={app.isOnline ? 'Search OpenAlex author profiles' : 'Offline — author search unavailable'}
          class="box-border inline-flex h-[34px] items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-55"
        >
          {#if searchingProfiles}
            <Loader2 class="h-3.5 w-3.5 animate-spin" />
          {:else}
            <Search class="h-3.5 w-3.5" />
          {/if}
          Find Profile
        </button>
      </form>

      {#if !app.isOnline}
        <p role="status" class="rounded-md border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-[11px] text-amber-800 dark:text-amber-200">
          Offline mode — OpenAlex and SINTA profile lookups are paused. You can still import a local Google Scholar .bib file.
        </p>
      {/if}

      {#if profileCandidates.length > 0}
        <div class="divide-y divide-[var(--border)] rounded-md border border-[var(--border)] bg-[var(--bg-surface)]">
          {#each profileCandidates as cand (cand.id)}
            <div class="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
              <div class="min-w-0">
                <div class="font-medium text-[var(--text-primary)]">{cand.display_name}</div>
                <div class="text-[11px] text-[var(--text-muted)]">
                  {cand.affiliation ?? 'Unknown affiliation'} · {cand.works_count} works · {cand.cited_by_count} citations
                  {#if cand.h_index != null}· h-index {cand.h_index}{/if}
                </div>
              </div>
              <button
                type="button"
                onclick={() => void claimOpenAlexProfile(cand)}
                class="inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-2.5 text-[11px] font-medium text-[var(--accent-text)] hover:bg-[var(--accent)] hover:text-white"
              >
                <UserCheck class="h-3 w-3" />
                Claim Profile
              </button>
            </div>
          {/each}
        </div>
      {/if}

      <div class="grid gap-2 sm:grid-cols-3">
        <div>
          <label for="pub-orcid" class="mb-1 block text-[11px] font-medium text-[var(--text-secondary)]">ORCID iD</label>
          <input
            id="pub-orcid"
            type="text"
            bind:value={orcidInput}
            placeholder="0000-0002-..."
            class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
        </div>
        <div>
          <label for="pub-sinta" class="mb-1 block text-[11px] font-medium text-[var(--text-secondary)]">SINTA Author ID</label>
          <input
            id="pub-sinta"
            type="text"
            bind:value={sintaIdInput}
            placeholder="6123456"
            class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
        </div>
        <div>
          <label for="pub-gs" class="mb-1 block text-[11px] font-medium text-[var(--text-secondary)]">Google Scholar Profile URL</label>
          <input
            id="pub-gs"
            type="url"
            bind:value={scholarUrlInput}
            placeholder="https://scholar.google.com/citations?user=..."
            class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
          />
        </div>
      </div>

      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap items-center gap-3 text-[11px]">
          {#if app.claimedProfile?.sinta_id}
            <a
              href={`https://sinta.kemdikbud.go.id/authors/profile/${app.claimedProfile.sinta_id}`}
              target="_blank"
              rel="noopener noreferrer"
              class="inline-flex items-center gap-1 text-[var(--accent)] hover:underline"
            >
              SINTA Profile <ExternalLink class="h-3 w-3" />
            </a>
          {/if}
          {#if app.claimedProfile?.scholar_url}
            <a
              href={app.claimedProfile.scholar_url}
              target="_blank"
              rel="noopener noreferrer"
              class="inline-flex items-center gap-1 text-[var(--accent)] hover:underline"
            >
              Google Scholar <ExternalLink class="h-3 w-3" />
            </a>
          {/if}
          {#if app.claimedProfile?.orcid}
            <a
              href={`https://orcid.org/${app.claimedProfile.orcid}`}
              target="_blank"
              rel="noopener noreferrer"
              class="inline-flex items-center gap-1 text-[var(--accent)] hover:underline"
            >
              ORCID <ExternalLink class="h-3 w-3" />
            </a>
          {/if}
        </div>
        <button
          type="button"
          disabled={syncingWorks}
          onclick={() => void saveProfileIdentifiers()}
          class="box-border h-[30px] rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-3 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-55"
        >
          Save IDs &amp; Fetch
        </button>
      </div>
    </div>

    {#if syncWarnings.length > 0}
      <div class="rounded-md border border-amber-500/35 bg-amber-500/10 px-3 py-2 text-[11px] text-amber-800 dark:text-amber-200">
        {syncWarnings.join(' · ')}
      </div>
    {/if}

    <!-- Metrics Dashboard + Year Chart -->
    {#if app.claimedProfile || app.myPublicationItems.length > 0}
      <div class="grid gap-2.5 sm:grid-cols-2 xl:grid-cols-5">
        <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
          <div class="text-[10.5px] text-[var(--text-muted)]">Claimed in Library</div>
          <div class="mt-1 text-lg font-bold tabular-nums text-[var(--text-primary)]">
            {app.myPublicationItems.length}
          </div>
        </div>
        <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
          <div class="text-[10.5px] text-[var(--text-muted)]">Total Citations</div>
          <div class="mt-1 text-lg font-bold tabular-nums text-[var(--accent)]">
            {(app.claimedProfile?.cited_by_count ?? 0).toLocaleString()}
          </div>
        </div>
        <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
          <div class="text-[10.5px] text-[var(--text-muted)]">h-index</div>
          <div class="mt-1 text-lg font-bold tabular-nums text-[var(--text-primary)]">
            {app.claimedProfile?.h_index ?? '—'}
          </div>
        </div>
        <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
          <div class="text-[10.5px] text-[var(--text-muted)]">i10-index</div>
          <div class="mt-1 text-lg font-bold tabular-nums text-[var(--text-primary)]">
            {app.claimedProfile?.i10_index ?? '—'}
          </div>
        </div>
        <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3">
          <div class="text-[10.5px] text-[var(--text-muted)]">SINTA Score</div>
          <div class="mt-1 text-lg font-bold tabular-nums text-[var(--text-primary)]">
            {app.claimedProfile?.sinta_score_overall ?? '—'}
          </div>
          {#if app.claimedProfile?.sinta_score_3yr}
            <div class="text-[10px] text-[var(--text-muted)]">3Yr: {app.claimedProfile.sinta_score_3yr}</div>
          {/if}
        </div>
      </div>

      {#if publicationsByYear.bars.length > 0}
        <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-3.5">
          <div class="mb-2 text-[11px] font-semibold text-[var(--text-secondary)]">Publications per Year</div>
          <div class="flex h-24 items-end gap-2">
            {#each publicationsByYear.bars as [yr, count] (yr)}
              <div class="flex flex-1 flex-col items-center gap-1">
                <span class="tabular-nums text-[10px] text-[var(--text-muted)]">{count}</span>
                <div
                  class="w-full max-w-[36px] rounded-t bg-[var(--accent)]"
                  style={`height: ${Math.max(8, Math.round((count / publicationsByYear.max) * 60))}px;`}
                ></div>
                <span class="tabular-nums text-[10px] text-[var(--text-secondary)]">{yr}</span>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    {/if}

    <!-- Synced Remote Works -->
    {#if remoteWorks.length > 0}
      <div class="space-y-2">
        <div class="flex items-center justify-between">
          <h2 class="font-semibold text-[var(--text-primary)]">Synced Works ({remoteWorks.length})</h2>
          <button
            type="button"
            onclick={() => void claimAllNewWorks()}
            class="inline-flex h-[30px] items-center gap-1 rounded-md border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-2.5 text-[11px] font-medium text-[var(--accent-text)] hover:bg-[var(--accent)] hover:text-white"
          >
            <Plus class="h-3 w-3" />
            Sync All to My Publications
          </button>
        </div>

        <div class="divide-y divide-[var(--border)] rounded-lg border border-[var(--border)] bg-[var(--bg-surface)]">
          {#each remoteWorks as work (work.id)}
            <div class="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5">
              <div class="min-w-0 flex-1">
                <div class="font-serif text-[13px] font-medium text-[var(--text-primary)]">{work.title}</div>
                <div class="mt-0.5 text-[11px] text-[var(--text-muted)]">
                  {formatAuthorsShort(work.authors)}
                  {#if work.year}({work.year}){/if}
                  {#if work.venue}· {work.venue}{/if}
                  {#if work.citation_count != null}· {work.citation_count} citations{/if}
                </div>
              </div>
              {#if isWorkAlreadyTracked(work)}
                <button
                  type="button"
                  onclick={() => void claimSingleWork(work)}
                  class="inline-flex h-[28px] items-center gap-1 rounded border border-emerald-500/35 bg-emerald-500/10 px-2 text-[10.5px] font-medium text-emerald-700 dark:text-emerald-300"
                >
                  <Check class="h-3 w-3" />
                  In Library
                </button>
              {:else}
                <button
                  type="button"
                  onclick={() => void claimSingleWork(work)}
                  class="inline-flex h-[28px] items-center gap-1 rounded border border-[var(--border)] px-2 text-[10.5px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                >
                  <Plus class="h-3 w-3" />
                  Claim
                </button>
              {/if}
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <!-- Claimed Library List -->
    <div class="space-y-2">
      <h2 class="font-semibold text-[var(--text-primary)]">My Claimed Library ({app.myPublicationItems.length})</h2>
      {#if app.myPublicationItems.length === 0}
        <p class="rounded-lg border border-dashed border-[var(--border)] py-8 text-center text-[var(--text-muted)]">
          No papers claimed yet. Search OpenAlex above, sync ORCID/SINTA, or import a Google Scholar <code>.bib</code> export.
        </p>
      {:else}
        <div class="divide-y divide-[var(--border)] rounded-lg border border-[var(--border)] bg-[var(--bg-surface)]">
          {#each app.myPublicationItems as item (item.id)}
            <div class="flex items-center justify-between gap-2 px-3.5 py-2.5">
              <button
                type="button"
                class="min-w-0 flex-1 text-left"
                onclick={() => void app.selectItem(item.id, { openDrawer: true })}
              >
                <div class="truncate font-serif text-[13px] font-medium text-[var(--text-primary)] hover:text-[var(--accent)]">
                  {item.title}
                </div>
                <div class="text-[11px] text-[var(--text-muted)]">
                  {formatAuthorsShort(item.authors)}
                  {#if item.year}({item.year}){/if}
                  {#if item.venue}· {item.venue}{/if}
                </div>
              </button>
              <button
                type="button"
                onclick={() => void app.toggleMyPublication(item.id)}
                class="rounded px-2 py-1 text-[10.5px] text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
              >
                Remove claim
              </button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</section>
