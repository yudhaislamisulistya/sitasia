<script lang="ts">
  import {
    AlertTriangle,
    Check,
    Copy,
    Download,
    ExternalLink,
    FileText,
    Loader2,
    Network,
    Plus,
    RefreshCw,
    RotateCcw,
    Save,
    ShieldAlert,
    Sparkles,
    Star,
    Trash2,
    Upload,
    X
  } from 'lucide-svelte';
  import { app } from '$lib/stores/app.svelte';
  import SearchableSelect from './SearchableSelect.svelte';
  import type { AiAnswer, Author, ItemDraft, ItemType, StructuredPaperSummary } from '$lib/api/types';
  import {
    analyzeCitationCompleteness,
    copyToClipboard,
    downloadTextFile,
    formatAuthorsFull,
    formatFileSize,
    generateCitationKeyFromTemplate,
    getItemSlr,
    getItemTypeFieldSchema,
    ITEM_TYPE_OPTIONS
  } from '$lib/utils/format';
  import { extractWikilinks, renderMarkdownWithLatex } from '$lib/utils/markdown';

  let tab = $state<'info' | 'notes' | 'pdfs' | 'ai'>('info');

  // Editable form state synced with selected item
  let formTitle = $state('');
  let formType = $state<ItemType>('article-journal');
  let formYear = $state('');
  let formVenue = $state('');
  let formVolume = $state('');
  let formIssue = $state('');
  let formPages = $state('');
  let formPublisher = $state('');
  let formDoi = $state('');
  let formIssn = $state('');
  let formArxiv = $state('');
  let formIsbn = $state('');
  let formUrl = $state('');
  let formDateIssued = $state('');
  let formKey = $state('');
  let formAbstract = $state('');
  let formAuthors = $state<Author[]>([]);
  let newAuthorName = $state('');
  let saving = $state(false);
  let checkingPdfMeta = $state(false);
  let checkingPublisherMeta = $state(false);
  let showAllInfoFields = $state(false);

  const infoSchema = $derived(getItemTypeFieldSchema(formType).fields);

  // Notes editor state
  let activeNoteId = $state<string | null>(null);
  let noteTitle = $state('');
  let noteContent = $state('');
  let noteView = $state<'edit' | 'split' | 'preview'>('split');

  // Quick citation preview state
  let citeStyle = $state('apa');
  let citeInText = $state('');
  let citeBib = $state('');
  let citeLoading = $state(false);
  let fetchingOa = $state(false);
  let checkingRetraction = $state(false);
  let pdfInputEl = $state<HTMLInputElement | null>(null);

  // AI Research Assistant state
  let aiQuestion = $state('');
  let aiAsking = $state(false);
  let aiAnswer = $state<AiAnswer | null>(null);
  let aiSummarizing = $state(false);
  let aiSaveAsNote = $state(true);
  let aiSummary = $state<StructuredPaperSummary | null>(null);

  const item = $derived(app.selectedItem);
  const isRetracted = $derived(item?.extra_json?.retracted === true);
  const retractionReason = $derived(
    typeof item?.extra_json?.retraction_reason === 'string'
      ? item.extra_json.retraction_reason
      : null
  );
  const retractionNoticeDoi = $derived(
    typeof item?.extra_json?.retraction_notice_doi === 'string'
      ? item.extra_json.retraction_notice_doi
      : null
  );

  $effect(() => {
    const current = app.selectedItem;
    if (current) {
      formTitle = current.title;
      formType = current.item_type;
      formYear = current.year ? String(current.year) : '';
      formVenue = current.venue ?? '';
      formVolume = current.volume ?? '';
      formIssue = current.issue ?? '';
      formPages = current.pages ?? '';
      formPublisher = current.publisher ?? '';
      formDoi = current.doi ?? '';
      formIssn = current.issn ?? '';
      formArxiv = current.arxiv_id ?? '';
      formIsbn = current.isbn ?? '';
      formUrl = current.url ?? '';
      formDateIssued = current.date_issued ?? '';
      formKey = current.citation_key;
      formAbstract = current.abstract_text ?? '';
      formAuthors = current.authors.map((a) => ({ ...a }));
      citeStyle = app.defaultCitationStyle;
      aiAnswer = null;
      aiSummary = null;
    }
  });

  $effect(() => {
    const notes = app.selectedNotes;
    if (notes.length > 0 && (!activeNoteId || !notes.some((n) => n.id === activeNoteId))) {
      activeNoteId = notes[0].id;
      noteTitle = notes[0].title;
      noteContent = notes[0].content_md;
    } else if (notes.length === 0) {
      activeNoteId = null;
      noteTitle = '';
      noteContent = '';
    }
  });

  $effect(() => {
    const currentId = app.selectedItemId;
    const style = citeStyle;
    if (tab === 'pdfs' && currentId && app.activeWorkspaceId) {
      void refreshCitationPreview(currentId, style);
    }
  });

  const notePreviewHtml = $derived.by(() => {
    if (tab !== 'notes') return '';
    return renderMarkdownWithLatex(noteContent, {
      resolveWikilink: (key) => {
        const lower = key.toLowerCase();
        const found = app.items.find((i) => i.citation_key.toLowerCase() === lower);
        return found
          ? { label: found.citation_key, exists: true }
          : { label: key, exists: false };
      }
    });
  });

  const outgoingWikilinks = $derived(tab === 'notes' ? extractWikilinks(noteContent) : []);

  const backlinks = $derived.by(() => {
    const current = item;
    if (tab !== 'notes' || !current) return [];
    const targetKey = current.citation_key.toLowerCase();
    return app.workspaceNotes
      .filter((n) => n.item_id !== current.id)
      .filter((n) => extractWikilinks(n.content_md).some((k) => k.toLowerCase() === targetKey))
      .map((n) => ({
        note: n,
        sourceItem: n.item_id ? app.itemsById.get(n.item_id) ?? null : null
      }));
  });

  function handleNotePreviewClick(event: MouseEvent) {
    const target = event.target as HTMLElement | null;
    const btn = target?.closest('[data-wikilink]') as HTMLElement | null;
    const key = btn?.getAttribute('data-wikilink');
    if (key) {
      void app.selectItemByCitationKey(key);
    }
  }

  function exportCurrentItemMarkdown() {
    if (!item) return;
    const slr = getItemSlr(item);
    const lines = [
      '---',
      `citation_key: "${item.citation_key.replaceAll('"', '\\"')}"`,
      `title: "${item.title.replaceAll('"', '\\"')}"`,
      `authors: "${formatAuthorsFull(item.authors).replaceAll('"', '\\"')}"`,
      ...(item.year ? [`year: ${item.year}`] : []),
      ...(item.venue ? [`venue: "${item.venue.replaceAll('"', '\\"')}"`] : []),
      ...(item.doi ? [`doi: "${item.doi}"`] : []),
      ...(slr.sinta_quartile ? [`sinta_quartile: "${slr.sinta_quartile}"`] : []),
      `slr_decision: "${slr.decision}"`,
      '---',
      '',
      `# ${item.title}`,
      '',
      ...(item.abstract_text ? ['## Abstract', '', item.abstract_text, ''] : []),
      ...(app.selectedNotes.length > 0
        ? [
            '## Notes',
            '',
            ...app.selectedNotes.flatMap((n) => [`### ${n.title}`, '', n.content_md, ''])
          ]
        : [])
    ];
    downloadTextFile(`${item.citation_key || 'reference'}.md`, lines.join('\n'), 'text/markdown;charset=utf-8');
    app.notify(`Exported ${item.citation_key}.md`, 'success');
  }

  async function refreshCitationPreview(itemId: string, style: string) {
    citeLoading = true;
    try {
      const res = await app.api.formatCitations({
        workspace_id: app.activeWorkspaceId ?? undefined,
        item_ids: [itemId],
        style,
        format: 'plain'
      });
      citeInText = res.in_text[0] ?? '';
      citeBib = res.bibliography[0] ?? '';
    } catch {
      citeInText = '';
      citeBib = '';
    } finally {
      citeLoading = false;
    }
  }

  function addAuthor() {
    const raw = newAuthorName.trim();
    if (!raw) return;
    if (raw.includes(',')) {
      const [family, given] = raw.split(',').map((s) => s.trim());
      formAuthors = [...formAuthors, { family: family || undefined, given: given || undefined }];
    } else {
      const parts = raw.split(/\s+/);
      const family = parts[parts.length - 1];
      const given = parts.length > 1 ? parts.slice(0, -1).join(' ') : undefined;
      formAuthors = [...formAuthors, { family, given }];
    }
    newAuthorName = '';
  }

  function removeAuthor(index: number) {
    formAuthors = formAuthors.filter((_, i) => i !== index);
  }

  const completeness = $derived(
    analyzeCitationCompleteness({
      item_type: formType,
      title: formTitle,
      authors: formAuthors,
      year: formYear.trim() ? Number(formYear) : null,
      venue: formVenue || null,
      volume: formVolume || null,
      issue: formIssue || null,
      pages: formPages || null,
      publisher: formPublisher || null,
      doi: formDoi || null,
      isbn: formIsbn || null,
      issn: formIssn || null,
      arxiv_id: formArxiv || null,
      url: formUrl || null,
      abstract_text: formAbstract || null
    })
  );

  function focusInfoField(inputId: string) {
    const el = document.getElementById(inputId);
    if (el) {
      el.scrollIntoView({ behavior: 'smooth', block: 'center' });
      el.focus();
    }
  }

  function applyDraftToEmptyFormFields(draft: ItemDraft): number {
    let filled = 0;
    if (!formTitle.trim() && draft.title?.trim()) {
      formTitle = draft.title.trim();
      filled += 1;
    }
    if (formAuthors.length === 0 && draft.authors?.length > 0) {
      formAuthors = draft.authors.map((a) => ({ ...a }));
      filled += 1;
    }
    if (!formYear.trim() && draft.year) {
      formYear = String(draft.year);
      filled += 1;
    }
    if (!formDateIssued.trim() && draft.date_issued) {
      formDateIssued = draft.date_issued;
      filled += 1;
    }
    if (!formVenue.trim() && draft.venue) {
      formVenue = draft.venue;
      filled += 1;
    }
    if (!formVolume.trim() && draft.volume) {
      formVolume = draft.volume;
      filled += 1;
    }
    if (!formIssue.trim() && draft.issue) {
      formIssue = draft.issue;
      filled += 1;
    }
    if (!formPages.trim() && draft.pages) {
      formPages = draft.pages;
      filled += 1;
    }
    if (!formPublisher.trim() && draft.publisher) {
      formPublisher = draft.publisher;
      filled += 1;
    }
    if (!formDoi.trim() && draft.doi) {
      formDoi = draft.doi;
      filled += 1;
    }
    if (!formIssn.trim() && draft.issn) {
      formIssn = draft.issn;
      filled += 1;
    }
    if (!formIsbn.trim() && draft.isbn) {
      formIsbn = draft.isbn;
      filled += 1;
    }
    if (!formArxiv.trim() && draft.arxiv_id) {
      formArxiv = draft.arxiv_id;
      filled += 1;
    }
    if (!formUrl.trim() && draft.url) {
      formUrl = draft.url;
      filled += 1;
    }
    if (!formAbstract.trim() && draft.abstract_text) {
      formAbstract = draft.abstract_text;
      filled += 1;
    }
    return filled;
  }

  async function handleCheckPdfMetadata() {
    if (!item || checkingPdfMeta) return;
    checkingPdfMeta = true;
    try {
      const pdfTexts = app.selectedAttachments
        .map((a) => a.extracted_text ?? '')
        .filter((t) => t.trim().length > 0)
        .join('\n');
      if (!pdfTexts) {
        app.notify('No extracted PDF text available. Try Check Publisher instead.', 'info');
        return;
      }
      const doiMatch = pdfTexts.match(/\b(10\.\d{4,9}\/[^\s"'<>\]\}]+)/i);
      const arxivMatch = pdfTexts.match(/(?:arxiv\s*:\s*|arxiv\.org\/abs\/)(\d{4}\.\d{4,5}(?:v\d+)?)/i);
      const identifier = doiMatch?.[1] ?? (arxivMatch ? `arxiv:${arxivMatch[1]}` : null);
      if (!identifier) {
        app.notify('No DOI or arXiv ID found in PDF text. Try Check Publisher.', 'info');
        return;
      }
      const draft = await app.api.lookupIdentifier(identifier);
      const filled = applyDraftToEmptyFormFields(draft);
      if (filled > 0) {
        app.notify(`Auto-filled ${filled} empty field(s) from PDF (${identifier}) — review & save`, 'success');
      } else {
        app.notify(`Checked PDF (${identifier}); no additional empty fields to fill`, 'info');
      }
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'PDF metadata check failed', 'error');
    } finally {
      checkingPdfMeta = false;
    }
  }

  async function handleCheckPublisherMetadata() {
    if (!item || checkingPublisherMeta) return;
    if (!app.requireOnline('publisher metadata lookup')) return;
    checkingPublisherMeta = true;
    try {
      let draft: ItemDraft | null = null;
      let source = '';
      if (formDoi.trim()) {
        draft = await app.api.lookupIdentifier(formDoi.trim());
        source = 'DOI / Crossref';
      } else if (formArxiv.trim()) {
        draft = await app.api.lookupIdentifier(`arxiv:${formArxiv.trim()}`);
        source = 'arXiv';
      } else if (formIsbn.trim()) {
        draft = await app.api.lookupIdentifier(formIsbn.trim());
        source = 'OpenLibrary ISBN';
      } else if (formTitle.trim().length >= 6) {
        draft = await app.api.lookupByTitle(formTitle.trim());
        source = 'Crossref title search';
      }
      if (!draft) {
        app.notify('No matching record found at publisher / Crossref', 'info');
        return;
      }
      const filled = applyDraftToEmptyFormFields(draft);
      if (filled > 0) {
        app.notify(`Auto-filled ${filled} empty field(s) from ${source} — review & save`, 'success');
      } else {
        app.notify(`Checked ${source}; metadata is already populated`, 'info');
      }
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Publisher metadata check failed', 'error');
    } finally {
      checkingPublisherMeta = false;
    }
  }

  async function saveChanges(event: SubmitEvent) {
    event.preventDefault();
    if (!item) return;
    saving = true;
    try {
      await app.updateItem(item.id, {
        title: formTitle.trim() || item.title,
        item_type: formType,
        authors: formAuthors,
        year: formYear.trim() ? Number(formYear) : null,
        date_issued: formDateIssued.trim() || null,
        venue: formVenue.trim() || null,
        volume: formVolume.trim() || null,
        issue: formIssue.trim() || null,
        pages: formPages.trim() || null,
        publisher: formPublisher.trim() || null,
        doi: formDoi.trim() || null,
        issn: formIssn.trim() || null,
        arxiv_id: formArxiv.trim() || null,
        isbn: formIsbn.trim() || null,
        url: formUrl.trim() || null,
        citation_key: formKey.trim() || undefined,
        abstract_text: formAbstract.trim() || null
      });
      app.notify('Saved changes', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to save changes', 'error');
    } finally {
      saving = false;
    }
  }

  async function handleCreateNote() {
    if (!item || !app.activeWorkspaceId) return;
    try {
      const created = await app.api.createNote(app.activeWorkspaceId, {
        item_id: item.id,
        title: `Notes on ${item.title.slice(0, 40)}`,
        content_md: ''
      });
      app.selectedNotes = [created, ...app.selectedNotes];
      app.workspaceNotes = [created, ...app.workspaceNotes];
      activeNoteId = created.id;
      noteTitle = created.title;
      noteContent = created.content_md;
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to create note', 'error');
    }
  }

  async function handleSaveNote() {
    if (!app.activeWorkspaceId || !activeNoteId) return;
    try {
      const updated = await app.api.updateNote(app.activeWorkspaceId, activeNoteId, {
        title: noteTitle.trim() || 'Untitled note',
        content_md: noteContent
      });
      app.selectedNotes = app.selectedNotes.map((n) => (n.id === updated.id ? updated : n));
      app.workspaceNotes = app.workspaceNotes.map((n) => (n.id === updated.id ? updated : n));
      app.notify('Note saved', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to save note', 'error');
    }
  }

  async function handleDeleteNote(id: string) {
    if (!app.activeWorkspaceId) return;
    await app.api.deleteNote(app.activeWorkspaceId, id);
    app.selectedNotes = app.selectedNotes.filter((n) => n.id !== id);
    app.workspaceNotes = app.workspaceNotes.filter((n) => n.id !== id);
    app.notify('Note deleted', 'info');
  }

  async function handlePdfUpload(event: Event) {
    if (!item) return;
    const input = event.currentTarget as HTMLInputElement;
    const files = Array.from(input.files ?? []);
    if (files.length > 0) {
      await app.uploadPdfFiles(files, item.id);
    }
    input.value = '';
  }

  async function handleFetchOaPdf() {
    if (!item || !app.activeWorkspaceId || fetchingOa) return;
    if (!app.requireOnline('Open Access PDF download')) return;
    fetchingOa = true;
    try {
      const res = await app.api.fetchOpenAccessPdf(app.activeWorkspaceId, item.id);
      if (!app.selectedAttachments.some((a) => a.id === res.attachment.id)) {
        app.selectedAttachments = [res.attachment, ...app.selectedAttachments];
      }
      const nextPdfIds = new Set(app.pdfItemIds);
      nextPdfIds.add(item.id);
      app.pdfItemIds = nextPdfIds;
      app.notify(
        app.language === 'id'
          ? `PDF berhasil diunduh: ${res.attachment.file_name} (${res.oa_source ?? 'OA'})${res.deduplicated ? ' · duplikat dilewati' : ''}`
          : `PDF downloaded & saved: ${res.attachment.file_name} (${res.oa_source ?? 'OA'})${res.deduplicated ? ' · deduplicated' : ''}`,
        'success'
      );
    } catch (err) {
      app.notify(
        err instanceof Error ? err.message : 'No Open Access PDF found for this reference',
        'error'
      );
    } finally {
      fetchingOa = false;
    }
  }

  async function handleCheckRetraction() {
    if (!item || !app.activeWorkspaceId || !item.doi || checkingRetraction) return;
    if (!app.requireOnline('retraction check')) return;
    checkingRetraction = true;
    try {
      const res = await app.api.checkItemRetraction(app.activeWorkspaceId, item.id);
      if (res.item.is_trashed) {
        app.trashItems = app.trashItems.map((i) => (i.id === res.item.id ? res.item : i));
      } else {
        app.items = app.items.map((i) => (i.id === res.item.id ? res.item : i));
      }
      if (res.status.retracted) {
        app.notify(
          `Retraction alert: ${res.status.reason ?? 'marked as retracted'} (${res.status.source})`,
          'error'
        );
      } else {
        app.notify(`No retraction notice found (${res.status.source})`, 'success');
      }
    } catch (err) {
      app.notify(
        err instanceof Error ? err.message : 'Failed to check retraction status',
        'error'
      );
    } finally {
      checkingRetraction = false;
    }
  }

  async function handleAiAsk(event: SubmitEvent) {
    event.preventDefault();
    if (!item || !app.activeWorkspaceId || !aiQuestion.trim() || aiAsking) return;
    aiAsking = true;
    try {
      aiAnswer = await app.api.askPaperAi(
        app.activeWorkspaceId,
        item.id,
        aiQuestion.trim(),
        app.aiConfig
      );
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'AI request failed', 'error');
    } finally {
      aiAsking = false;
    }
  }

  async function handleAiSummarize() {
    if (!item || !app.activeWorkspaceId || aiSummarizing) return;
    aiSummarizing = true;
    try {
      const res = await app.api.summarizePaperAi(
        app.activeWorkspaceId,
        item.id,
        app.aiConfig,
        aiSaveAsNote
      );
      aiSummary = res;
      if (aiSaveAsNote) {
        const refreshed = await app.api.listNotes(app.activeWorkspaceId, item.id);
        app.selectedNotes = refreshed;
        app.workspaceNotes = await app.api.listNotes(app.activeWorkspaceId).catch(() => app.workspaceNotes);
        app.notify('Structured summary extracted & saved as note', 'success');
      } else {
        app.notify('Structured summary extracted', 'success');
      }
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'AI summary failed', 'error');
    } finally {
      aiSummarizing = false;
    }
  }

  async function copyAiSummaryToSlr() {
    if (!item || !aiSummary) return;
    const currentSlr = getItemSlr(item);
    try {
      await app.updateItem(item.id, {
        extra_json: {
          ...item.extra_json,
          slr: {
            ...currentSlr,
            method: aiSummary.method,
            dataset: aiSummary.dataset,
            findings: aiSummary.results,
            gap: aiSummary.limitations
          }
        }
      });
      app.notify('Copied summary fields to SLR Matrix', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to update SLR fields', 'error');
    }
  }

  async function assignCollection(cid: string) {
    if (!item || !app.activeWorkspaceId || !cid) return;
    try {
      await app.api.addItemToCollection(app.activeWorkspaceId, cid, item.id);
      app.notify('Added to collection', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to add to collection', 'error');
    }
  }

  async function assignTag(tid: string) {
    if (!item || !app.activeWorkspaceId || !tid) return;
    try {
      await app.api.addTagToItem(app.activeWorkspaceId, tid, item.id);
      app.notify('Tag applied', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to apply tag', 'error');
    }
  }
</script>

{#if app.mobileInspectorOpen}
  <button
    type="button"
    aria-label="Close inspector overlay"
    class="fixed inset-0 z-30 bg-black/40 lg:hidden"
    onclick={() => (app.mobileInspectorOpen = false)}
  ></button>
{/if}

<aside
  aria-label="Reference inspector"
  class="fixed inset-y-0 right-0 z-40 flex w-full max-w-[400px] shrink-0 flex-col border-l border-[var(--border)] bg-[var(--bg-canvas)] transition-transform duration-150 lg:static lg:z-auto lg:w-[370px] lg:translate-none lg:transform-none xl:w-[410px] {app.mobileInspectorOpen
    ? 'translate-x-0 shadow-xl'
    : 'max-lg:translate-x-full'} {app.inspectorOpen ? 'lg:flex' : 'lg:hidden'}"
>
  <div class="flex h-11 items-center justify-between border-b border-[var(--border)] px-3 lg:hidden">
    <span class="text-sm font-medium text-[var(--text-primary)]">Details</span>
    <button
      type="button"
      aria-label="Close inspector"
      class="rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
      onclick={() => (app.mobileInspectorOpen = false)}
    >
      <X class="h-4 w-4" />
    </button>
  </div>

  {#if !item}
    <div class="hidden items-center justify-between border-b border-[var(--border)] bg-[var(--bg-surface)] px-3 py-2 lg:flex">
      <span class="text-xs font-medium text-[var(--text-secondary)]">Details</span>
      <button
        type="button"
        aria-label="Hide details panel"
        title="Hide details panel"
        class="inline-flex h-7 w-7 items-center justify-center rounded-md text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        onclick={() => app.hideInspector()}
      >
        <X class="h-4 w-4" />
      </button>
    </div>
    <div class="flex flex-1 flex-col items-center justify-center px-6 text-center">
      <FileText class="mb-2.5 h-7 w-7 text-[var(--text-muted)]" />
      <p class="text-sm font-medium text-[var(--text-secondary)]">No reference selected</p>
      <p class="mt-1 text-xs text-[var(--text-muted)]">
        Pick a paper from the list to inspect metadata, take Markdown/LaTeX notes, or open attached PDFs.
      </p>
    </div>
  {:else}
    <!-- Header quick actions -->
    <div class="border-b border-[var(--border)] bg-[var(--bg-surface)] px-4 py-3">
      <div class="flex items-start justify-between gap-2">
        <h2 class="line-clamp-2 font-serif text-base font-semibold leading-snug text-[var(--text-primary)]">
          {item.title}
        </h2>
        <div class="flex shrink-0 items-center gap-1">
          {#if app.inspectorLoading}
            <Loader2 class="h-3.5 w-3.5 animate-spin text-[var(--accent)]" aria-label="Loading item details" />
          {/if}
          <button
            type="button"
            aria-label="Hide details panel"
            title="Hide details panel"
            class="hidden h-7 w-7 items-center justify-center rounded-md text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] lg:inline-flex"
            onclick={() => app.hideInspector()}
          >
            <X class="h-4 w-4" />
          </button>
        </div>
      </div>

      {#if isRetracted}
        <div
          role="alert"
          class="mt-2.5 flex items-start gap-2 rounded-lg border border-red-500/40 bg-red-500/10 p-2.5 text-[11px] text-red-800 dark:text-red-200"
        >
          <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-red-600 dark:text-red-400" />
          <div class="min-w-0 flex-1 space-y-0.5">
            <p class="font-semibold">Retracted publication</p>
            {#if retractionReason}
              <p class="leading-snug opacity-90">{retractionReason}</p>
            {/if}
            {#if retractionNoticeDoi}
              <a
                href={`https://doi.org/${retractionNoticeDoi}`}
                target="_blank"
                rel="noopener noreferrer"
                class="inline-flex items-center gap-1 font-mono underline hover:opacity-80"
              >
                doi:{retractionNoticeDoi}
                <ExternalLink class="h-2.5 w-2.5" />
              </a>
            {/if}
          </div>
        </div>
      {/if}

      <div class="mt-2.5 flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-[11px] font-medium transition-colors {item.is_favorite
            ? 'border-amber-400/60 bg-amber-500/10 text-amber-700 dark:text-amber-300'
            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
          onclick={() => app.updateItem(item.id, { is_favorite: !item.is_favorite })}
        >
          <Star class="h-3 w-3 {item.is_favorite ? 'fill-amber-400 text-amber-400' : ''}" />
          {item.is_favorite ? app.t('inspector.favorited') : app.t('inspector.favorite')}
        </button>

        <button
          type="button"
          class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-[11px] font-medium transition-colors {item.is_read
            ? 'border-emerald-400/60 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300'
            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
          onclick={() => app.updateItem(item.id, { is_read: !item.is_read })}
        >
          <Check class="h-3 w-3" />
          {item.is_read ? app.t('inspector.read') : app.t('inspector.markRead')}
        </button>

        <button
          type="button"
          class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          onclick={() => app.quickCopyCitation([item.id])}
          title="Quick Copy Citation (Ctrl/Cmd+Shift+C)"
        >
          <Copy class="h-3 w-3" />
          {app.t('inspector.copyCite')}
        </button>

        <button
          type="button"
          disabled={!app.isOnline}
          class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--accent)] disabled:opacity-50"
          onclick={() => {
            if (!app.requireOnline('citation graph')) return;
            app.openCitationGraph();
          }}
          title={app.isOnline ? 'Explore OpenAlex citation graph & journal metrics' : 'Offline — citation graph requires internet'}
        >
          <Network class="h-3 w-3" />
          {app.t('inspector.graph')}
        </button>

        {#if item.doi}
          <button
            type="button"
            disabled={checkingRetraction || !app.isOnline}
            class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-60"
            onclick={handleCheckRetraction}
            title="Check Crossref and OpenAlex for retraction notices"
          >
            {#if checkingRetraction}
              <Loader2 class="h-3 w-3 animate-spin" />
            {:else}
              <ShieldAlert class="h-3 w-3" />
            {/if}
            Check retraction
          </button>
        {/if}

        {#if item.is_trashed}
          <button
            type="button"
            class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-[11px] font-medium text-emerald-700 hover:bg-emerald-500/10 dark:text-emerald-300"
            onclick={() => app.updateItem(item.id, { is_trashed: false })}
          >
            <RotateCcw class="h-3 w-3" />
            Restore
          </button>
          <button
            type="button"
            class="flex items-center gap-1 rounded-md border border-red-300 px-2 py-1 text-[11px] font-medium text-[var(--danger)] hover:bg-red-500/10 dark:border-red-900"
            onclick={() => app.deleteItemPermanently(item.id)}
          >
            <Trash2 class="h-3 w-3" />
            Delete forever
          </button>
        {:else}
          <button
            type="button"
            aria-label="Move to trash"
            class="ml-auto rounded-md p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
            onclick={() => app.updateItem(item.id, { is_trashed: true })}
          >
            <Trash2 class="h-3.5 w-3.5" />
          </button>
        {/if}
      </div>

      <!-- Tabs -->
      <div class="mt-3 grid grid-cols-4 rounded-lg bg-[var(--bg-subtle)] p-0.5 text-xs font-medium">
        <button
          type="button"
          class="rounded-md py-1 transition-colors {tab === 'info'
            ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (tab = 'info')}
        >
          {app.t('inspector.info')}
        </button>
        <button
          type="button"
          class="rounded-md py-1 transition-colors {tab === 'notes'
            ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (tab = 'notes')}
        >
          {app.t('inspector.notes')} ({app.selectedNotes.length})
        </button>
        <button
          type="button"
          class="rounded-md py-1 transition-colors {tab === 'pdfs'
            ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (tab = 'pdfs')}
        >
          {app.t('inspector.pdfs')} ({app.selectedAttachments.length})
        </button>
        <button
          type="button"
          class="flex items-center justify-center gap-1 rounded-md py-1 transition-colors {tab === 'ai'
            ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (tab = 'ai')}
        >
          <Sparkles class="h-3 w-3 text-[var(--accent)]" />
          {app.t('inspector.ai')}
        </button>
      </div>
    </div>

    <!-- Tab Body -->
    <div class="min-h-0 flex-1 overflow-y-auto p-4">
      {#if tab === 'info'}
        <form onsubmit={saveChanges} class="space-y-3 text-xs">
          <!-- Citation Completeness Advisor -->
          <div class="rounded-lg border p-3 {completeness.complete
            ? 'border-emerald-500/35 bg-emerald-500/8'
            : 'border-amber-500/35 bg-amber-500/8'}">
            <div class="flex items-center justify-between gap-2">
              <span class="font-semibold {completeness.complete ? 'text-emerald-700 dark:text-emerald-300' : 'text-amber-800 dark:text-amber-200'}">
                {completeness.complete ? app.t('inspector.metadataComplete') : app.t('inspector.metadataIncomplete')}
              </span>
              <span class="tabular-nums text-[11px] font-semibold {completeness.complete ? 'text-emerald-700 dark:text-emerald-300' : 'text-amber-700 dark:text-amber-300'}">
                {completeness.score}%
              </span>
            </div>
            <div class="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-black/10 dark:bg-white/10">
              <div
                class="h-full rounded-full transition-all {completeness.complete ? 'bg-emerald-500' : 'bg-amber-500'}"
                style={`width: ${completeness.score}%;`}
              ></div>
            </div>

            {#if !completeness.complete}
              <div class="mt-2 flex flex-wrap gap-1">
                {#each completeness.missingRequired as field (field.key)}
                  <button
                    type="button"
                    title={field.hint}
                    onclick={() => focusInfoField(field.inputId)}
                    class="rounded border border-amber-500/45 bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10px] font-medium text-amber-800 hover:border-amber-600 dark:text-amber-200"
                  >
                    + {field.label} (required)
                  </button>
                {/each}
                {#each completeness.missingRecommended as field (field.key)}
                  <button
                    type="button"
                    title={field.hint}
                    onclick={() => focusInfoField(field.inputId)}
                    class="rounded border border-[var(--border)] bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
                  >
                    + {field.label}
                  </button>
                {/each}
              </div>

              <div class="mt-2.5 flex flex-wrap gap-1.5">
                {#if app.selectedAttachments.length > 0}
                  <button
                    type="button"
                    disabled={checkingPdfMeta}
                    onclick={handleCheckPdfMetadata}
                    class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 text-[10.5px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-60"
                  >
                    {#if checkingPdfMeta}
                      <Loader2 class="h-3 w-3 animate-spin" />
                    {:else}
                      <FileText class="h-3 w-3 text-[var(--accent)]" />
                    {/if}
                    Check PDF
                  </button>
                {/if}
                <button
                  type="button"
                  disabled={checkingPublisherMeta || !app.isOnline}
                  title={app.isOnline ? 'Check Crossref publisher metadata' : 'Offline — publisher lookup unavailable'}
                  onclick={handleCheckPublisherMetadata}
                  class="inline-flex items-center gap-1 rounded-md border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-2 py-1 text-[10.5px] font-medium text-[var(--accent-text)] hover:bg-[var(--accent)] hover:text-white disabled:opacity-60"
                >
                  {#if checkingPublisherMeta}
                    <Loader2 class="h-3 w-3 animate-spin" />
                  {:else}
                    <Sparkles class="h-3 w-3" />
                  {/if}
                  Check Publisher (Crossref)
                </button>
              </div>
            {/if}
          </div>

          <div class="grid grid-cols-2 gap-2.5">
            <div>
              <label for="ins-type" class="mb-1 block font-medium text-[var(--text-secondary)]">{app.t('inspector.type')}</label>
              <SearchableSelect
                id="ins-type"
                ariaLabel="Reference type"
                bind:value={formType}
                options={ITEM_TYPE_OPTIONS}
                searchPlaceholder="Search reference type…"
                onchange={(v) => (formType = v as ItemType)}
              />
            </div>
            <div>
              <label for="ins-year" class="mb-1 block font-medium text-[var(--text-secondary)]">{app.t('inspector.year')}</label>
              <input
                id="ins-year"
                type="number"
                bind:value={formYear}
                placeholder="2025"
                class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 tabular-nums text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>
          </div>

          <div>
            <label for="ins-title" class="mb-1 block font-medium text-[var(--text-secondary)]">{app.t('inspector.title')}</label>
            <textarea
              id="ins-title"
              rows="2"
              bind:value={formTitle}
              class="w-full resize-none rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            ></textarea>
          </div>

          <div>
            <label for="ins-new-author" class="mb-1 block font-medium text-[var(--text-secondary)]">{app.t('inspector.authors')}</label>
            <div class="mb-1.5 flex flex-wrap gap-1">
              {#each formAuthors as author, idx (`${author.family}-${idx}`)}
                <span class="inline-flex items-center gap-1 rounded bg-[var(--bg-subtle)] px-2 py-0.5 text-[11px] text-[var(--text-primary)]">
                  {author.literal || [author.given, author.family].filter(Boolean).join(' ')}
                  <button
                    type="button"
                    aria-label="Remove author"
                    class="text-[var(--text-muted)] hover:text-[var(--danger)]"
                    onclick={() => removeAuthor(idx)}
                  >
                    <X class="h-3 w-3" />
                  </button>
                </span>
              {/each}
            </div>
            <div class="flex gap-1">
              <input
                id="ins-new-author"
                type="text"
                bind:value={newAuthorName}
                placeholder="Family, Given or Given Family"
                onkeydown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    addAuthor();
                  }
                }}
                class="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="button"
                onclick={addAuthor}
                class="rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              >
                Add
              </button>
            </div>
          </div>

          {#if showAllInfoFields || infoSchema.venue || formVenue.trim()}
            <div>
              <label for="ins-venue" class="mb-1 block font-medium text-[var(--text-secondary)]">{infoSchema.venue?.label ?? 'Journal / Conference'}</label>
              <input
                id="ins-venue"
                type="text"
                bind:value={formVenue}
                placeholder={infoSchema.venue?.placeholder ?? ''}
                class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>
          {/if}

          {#if showAllInfoFields || infoSchema.volume || infoSchema.issue || infoSchema.pages || formVolume.trim() || formIssue.trim() || formPages.trim()}
            <div class="grid grid-cols-3 gap-2">
              {#if showAllInfoFields || infoSchema.volume || formVolume.trim()}
                <div>
                  <label for="ins-vol" class="mb-1 block font-medium text-[var(--text-secondary)]">{infoSchema.volume?.label ?? 'Volume'}</label>
                  <input id="ins-vol" type="text" bind:value={formVolume} class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
                </div>
              {/if}
              {#if showAllInfoFields || infoSchema.issue || formIssue.trim()}
                <div>
                  <label for="ins-iss" class="mb-1 block font-medium text-[var(--text-secondary)]">{infoSchema.issue?.label ?? 'Issue'}</label>
                  <input id="ins-iss" type="text" bind:value={formIssue} class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
                </div>
              {/if}
              {#if showAllInfoFields || infoSchema.pages || formPages.trim()}
                <div>
                  <label for="ins-pages" class="mb-1 block font-medium text-[var(--text-secondary)]">{infoSchema.pages?.label ?? 'Pages'}</label>
                  <input id="ins-pages" type="text" bind:value={formPages} class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
                </div>
              {/if}
            </div>
          {/if}

          <div class="grid grid-cols-2 gap-2">
            <div>
              <label for="ins-doi" class="mb-1 block font-medium text-[var(--text-secondary)]">DOI</label>
              <input id="ins-doi" type="text" bind:value={formDoi} class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
            </div>
            <div>
              <label for="ins-key" class="mb-1 block font-medium text-[var(--text-secondary)]">Citation key</label>
              <div class="flex gap-1">
                <input id="ins-key" type="text" bind:value={formKey} class="box-border h-[34px] min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
                <button
                  type="button"
                  title="Regenerate citation key from template"
                  aria-label="Regenerate citation key from template"
                  class="box-border flex h-[34px] shrink-0 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--accent)]"
                  onclick={() => {
                    const parsedYear = formYear.trim() ? Number(formYear) : null;
                    formKey = generateCitationKeyFromTemplate(app.citationKeyTemplate, {
                      authors: formAuthors,
                      year: Number.isFinite(parsedYear) ? parsedYear : null,
                      title: formTitle,
                      venue: formVenue || null
                    });
                  }}
                >
                  <RefreshCw class="h-3 w-3" />
                </button>
              </div>
            </div>
          </div>

          {#if showAllInfoFields || infoSchema.publisher || infoSchema.issn || formPublisher.trim() || formIssn.trim()}
            <div class="grid grid-cols-2 gap-2">
              {#if showAllInfoFields || infoSchema.publisher || formPublisher.trim()}
                <div>
                  <label for="ins-publisher" class="mb-1 block font-medium text-[var(--text-secondary)]">{infoSchema.publisher?.label ?? 'Publisher'}</label>
                  <input id="ins-publisher" type="text" bind:value={formPublisher} placeholder="IEEE, ACM, Springer…" class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
                </div>
              {/if}
              {#if showAllInfoFields || infoSchema.issn || formIssn.trim()}
                <div>
                  <label for="ins-issn" class="mb-1 block font-medium text-[var(--text-secondary)]">ISSN</label>
                  <input id="ins-issn" type="text" bind:value={formIssn} placeholder="1234-5678" class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
                </div>
              {/if}
            </div>
          {/if}

          {#if showAllInfoFields || infoSchema.arxiv_id || infoSchema.isbn || formArxiv.trim() || formIsbn.trim()}
            <div class="grid grid-cols-2 gap-2">
              {#if showAllInfoFields || infoSchema.arxiv_id || formArxiv.trim()}
                <div>
                  <label for="ins-arxiv" class="mb-1 block font-medium text-[var(--text-secondary)]">arXiv ID</label>
                  <input id="ins-arxiv" type="text" bind:value={formArxiv} class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
                </div>
              {/if}
              {#if showAllInfoFields || infoSchema.isbn || formIsbn.trim()}
                <div>
                  <label for="ins-isbn" class="mb-1 block font-medium text-[var(--text-secondary)]">ISBN</label>
                  <input id="ins-isbn" type="text" bind:value={formIsbn} class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
                </div>
              {/if}
            </div>
          {/if}

          <div class="flex justify-end">
            <button
              type="button"
              onclick={() => (showAllInfoFields = !showAllInfoFields)}
              class="text-[11px] font-medium text-[var(--accent)] hover:underline"
            >
              {showAllInfoFields ? 'Hide extra fields for this type' : 'Show all fields'}
            </button>
          </div>

          <div>
            <label for="ins-url" class="mb-1 block font-medium text-[var(--text-secondary)]">URL</label>
            <div class="flex gap-1">
              <input id="ins-url" type="url" bind:value={formUrl} class="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none" />
              {#if formUrl}
                <a href={formUrl} target="_blank" rel="noopener noreferrer" aria-label="Open external URL" class="flex items-center justify-center rounded-md border border-[var(--border)] px-2 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--accent)]">
                  <ExternalLink class="h-3.5 w-3.5" />
                </a>
              {/if}
            </div>
          </div>

          <div>
            <label for="ins-abstract" class="mb-1 block font-medium text-[var(--text-secondary)]">Abstract</label>
            <textarea
              id="ins-abstract"
              rows="4"
              bind:value={formAbstract}
              class="w-full resize-y rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 leading-relaxed text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
            ></textarea>
          </div>

          <!-- Quick collection & tag assignment -->
          <div class="grid grid-cols-2 gap-2 pt-1">
            <div>
              <label for="ins-add-col" class="mb-1 block font-medium text-[var(--text-secondary)]">Add to collection</label>
              <SearchableSelect
                id="ins-add-col"
                ariaLabel="Add to collection"
                value=""
                placeholder="Choose…"
                options={app.collections.map((col) => ({
                  value: col.id,
                  label: col.name
                }))}
                searchPlaceholder="Search collection…"
                onchange={(v) => {
                  if (v) void assignCollection(v);
                }}
              />
            </div>
            <div>
              <label for="ins-add-tag" class="mb-1 block font-medium text-[var(--text-secondary)]">Assign tag</label>
              <SearchableSelect
                id="ins-add-tag"
                ariaLabel="Assign tag"
                value=""
                placeholder="Choose…"
                options={app.tags.map((tag) => ({
                  value: tag.id,
                  label: tag.name,
                  color: tag.color_hex
                }))}
                searchPlaceholder="Search tag…"
                onchange={(v) => {
                  if (v) void assignTag(v);
                }}
              />
            </div>
          </div>

          <button
            type="submit"
            disabled={saving}
            class="flex w-full items-center justify-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-2 text-xs font-medium text-white transition-colors hover:bg-[var(--accent-hover)] disabled:opacity-60"
          >
            <Save class="h-3.5 w-3.5" />
            {saving ? 'Saving...' : 'Save changes'}
          </button>
        </form>
      {:else if tab === 'notes'}
        <div class="flex h-full flex-col space-y-3">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                class="flex items-center gap-1 rounded-md bg-[var(--accent)] px-2.5 py-1 text-xs font-medium text-white hover:bg-[var(--accent-hover)]"
                onclick={handleCreateNote}
              >
                <Plus class="h-3.5 w-3.5" />
                New note
              </button>
              <button
                type="button"
                class="flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                onclick={exportCurrentItemMarkdown}
                title="Download Obsidian-compatible Markdown note"
              >
                <Download class="h-3 w-3" />
                Export .md
              </button>
            </div>
            {#if activeNoteId}
              <div class="flex rounded-md bg-[var(--bg-subtle)] p-0.5 text-[11px]">
                {#each ['edit', 'split', 'preview'] as mode (mode)}
                  <button
                    type="button"
                    class="rounded px-2 py-0.5 capitalize {noteView === mode
                      ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                      : 'text-[var(--text-secondary)]'}"
                    onclick={() => (noteView = mode as 'edit' | 'split' | 'preview')}
                  >
                    {mode}
                  </button>
                {/each}
              </div>
            {/if}
          </div>

          {#if app.inspectorLoading && app.selectedNotes.length === 0}
            <div class="space-y-2" role="status" aria-label="Loading notes">
              <div class="sitasia-shimmer h-8 w-full rounded-md"></div>
              <div class="sitasia-shimmer h-28 w-full rounded-lg"></div>
            </div>
          {:else if app.selectedNotes.length === 0}
            <p class="rounded-lg border border-dashed border-[var(--border)] p-4 text-center text-xs text-[var(--text-muted)]">
              No notes yet. Supports Markdown, code blocks, and LaTeX math ($E = mc^2$).
            </p>
          {:else}
            <div class="flex gap-1 overflow-x-auto pb-1">
              {#each app.selectedNotes as n (n.id)}
                <div class="flex shrink-0 items-center gap-1 rounded-md border px-2 py-1 text-xs {activeNoteId === n.id
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]'
                  : 'border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)]'}">
                  <button
                    type="button"
                    class="max-w-[120px] truncate"
                    onclick={() => {
                      activeNoteId = n.id;
                      noteTitle = n.title;
                      noteContent = n.content_md;
                    }}
                  >
                    {n.title}
                  </button>
                  <button
                    type="button"
                    aria-label={`Delete note ${n.title}`}
                    class="hover:text-[var(--danger)]"
                    onclick={() => handleDeleteNote(n.id)}
                  >
                    <X class="h-3 w-3" />
                  </button>
                </div>
              {/each}
            </div>

            {#if activeNoteId}
              <label for="note-title" class="sr-only">Note title</label>
              <input
                id="note-title"
                type="text"
                bind:value={noteTitle}
                class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs font-medium text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />

              <div class="grid min-h-[260px] flex-1 gap-2 {noteView === 'split' ? 'grid-rows-2' : 'grid-rows-1'}">
                {#if noteView === 'edit' || noteView === 'split'}
                  <label for="note-body" class="sr-only">Markdown note editor</label>
                  <textarea
                    id="note-body"
                    bind:value={noteContent}
                    placeholder="Write Markdown notes or LaTeX equations like $$a^2 + b^2 = c^2$$..."
                    class="h-full w-full resize-none rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-2.5 font-mono text-xs leading-relaxed text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  ></textarea>
                {/if}
                {#if noteView === 'preview' || noteView === 'split'}
                  <!-- svelte-ignore a11y_click_events_have_key_events -->
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    class="sitasia-prose overflow-y-auto rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-3"
                    onclick={handleNotePreviewClick}
                  >
                    {#if notePreviewHtml}
                      {@html notePreviewHtml}
                    {:else}
                      <p class="text-xs text-[var(--text-muted)]">Preview appears here. Use [[citation_key]] to link papers.</p>
                    {/if}
                  </div>
                {/if}
              </div>

              <button
                type="button"
                class="flex items-center justify-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-xs font-medium text-white hover:bg-[var(--accent-hover)]"
                onclick={handleSaveNote}
              >
                <Save class="h-3.5 w-3.5" />
                Save note
              </button>

              {#if outgoingWikilinks.length > 0 || backlinks.length > 0}
                <div class="space-y-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-2.5 text-[11px]">
                  {#if outgoingWikilinks.length > 0}
                    <div>
                      <span class="font-semibold text-[var(--text-secondary)]">Linked papers</span>
                      <div class="mt-1 flex flex-wrap gap-1">
                        {#each outgoingWikilinks as key (key)}
                          <button
                            type="button"
                            class="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--accent-text)] hover:underline"
                            onclick={() => app.selectItemByCitationKey(key)}
                          >
                            [[{key}]]
                          </button>
                        {/each}
                      </div>
                    </div>
                  {/if}
                  {#if backlinks.length > 0}
                    <div>
                      <span class="font-semibold text-[var(--text-secondary)]">Backlinks ({backlinks.length})</span>
                      <ul class="mt-1 space-y-1">
                        {#each backlinks as bl (bl.note.id)}
                          <li>
                            {#if bl.sourceItem}
                              <button
                                type="button"
                                class="text-left text-[var(--accent)] hover:underline"
                                onclick={() => app.selectItem(bl.sourceItem!.id, { openDrawer: true })}
                              >
                                {bl.sourceItem.title}
                              </button>
                              <span class="text-[var(--text-muted)]"> · {bl.note.title}</span>
                            {:else}
                              <span class="text-[var(--text-secondary)]">{bl.note.title}</span>
                            {/if}
                          </li>
                        {/each}
                      </ul>
                    </div>
                  {/if}
                </div>
              {/if}
            {/if}
          {/if}
        </div>
      {:else if tab === 'pdfs'}
        <!-- PDFs & Quick Citation -->
        <div class="space-y-4">
          <div>
            <div class="mb-2 flex items-center justify-between gap-2">
              <h3 class="text-xs font-semibold text-[var(--text-primary)]">Attachments</h3>
              <input
                bind:this={pdfInputEl}
                type="file"
                accept="application/pdf,.pdf"
                multiple
                class="hidden"
                onchange={handlePdfUpload}
              />
              <div class="flex items-center gap-1.5">
                {#if item.doi || item.arxiv_id}
                  <button
                    type="button"
                    disabled={fetchingOa || !app.isOnline}
                    class="flex items-center gap-1 rounded-md border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-2 py-1 text-[11px] font-medium text-[var(--accent-text)] hover:bg-[var(--accent)]/15 disabled:opacity-60"
                    onclick={handleFetchOaPdf}
                    title={app.isOnline ? 'Find and download a legal Open Access PDF via arXiv, OpenAlex, or Unpaywall' : 'Offline — OA PDF download unavailable'}
                  >
                    {#if fetchingOa}
                      <Loader2 class="h-3 w-3 animate-spin" />
                      Fetching...
                    {:else}
                      <Download class="h-3 w-3" />
                      Fetch OA PDF
                    {/if}
                  </button>
                {/if}
                <button
                  type="button"
                  class="flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                  onclick={() => pdfInputEl?.click()}
                >
                  <Upload class="h-3 w-3" />
                  Attach PDF
                </button>
              </div>
            </div>

            {#if app.inspectorLoading && app.selectedAttachments.length === 0}
              <div class="space-y-2" role="status" aria-label="Loading attachments">
                <div class="sitasia-shimmer h-14 w-full rounded-lg"></div>
                <div class="sitasia-shimmer h-14 w-full rounded-lg"></div>
              </div>
            {:else if app.selectedAttachments.length === 0}
              <p class="rounded-lg border border-dashed border-[var(--border)] p-4 text-center text-xs text-[var(--text-muted)]">
                No PDFs attached to this reference yet.
              </p>
            {:else}
              <div class="space-y-2">
                {#each app.selectedAttachments as att (att.id)}
                  <div class="flex items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-2.5">
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-xs font-medium text-[var(--text-primary)]">
                        {att.file_name}
                      </div>
                      <div class="mt-0.5 flex items-center gap-2 text-[11px] text-[var(--text-muted)] tabular-nums">
                        <span>{formatFileSize(att.file_size)}</span>
                        {#if att.page_count}
                          <span>{att.page_count} pp.</span>
                        {/if}
                      </div>
                    </div>
                    <div class="flex shrink-0 items-center gap-1">
                      <button
                        type="button"
                        class="rounded-md bg-[var(--accent)] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)]"
                        onclick={() => app.openPdfTab(att, item.title)}
                      >
                        Read
                      </button>
                      <button
                        type="button"
                        aria-label={`Save ${att.file_name} to Downloads`}
                        title="Save PDF to Downloads"
                        class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--accent)]"
                        onclick={async () => {
                          if (!app.activeWorkspaceId || !app.api.saveAttachmentToDownloads) return;
                          try {
                            const saved = await app.api.saveAttachmentToDownloads(app.activeWorkspaceId, att.id, att.file_name);
                            app.notify(
                              app.language === 'id'
                                ? `PDF berhasil diunduh ke ${saved}`
                                : `PDF downloaded to ${saved}`,
                              'success'
                            );
                          } catch (err) {
                            app.notify(err instanceof Error ? err.message : 'Failed to save PDF', 'error');
                          }
                        }}
                      >
                        <Download class="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        aria-label={`Delete ${att.file_name}`}
                        class="rounded p-1 text-[var(--text-muted)] hover:text-[var(--danger)]"
                        onclick={async () => {
                          if (!app.activeWorkspaceId) return;
                          await app.api.deleteAttachment(app.activeWorkspaceId, att.id);
                          const remaining = app.selectedAttachments.filter((a) => a.id !== att.id);
                          app.selectedAttachments = remaining;
                          if (item && !remaining.some((a) => a.mime_type === 'application/pdf' || a.file_name.toLowerCase().endsWith('.pdf'))) {
                            const nextPdfIds = new Set(app.pdfItemIds);
                            nextPdfIds.delete(item.id);
                            app.pdfItemIds = nextPdfIds;
                          }
                          app.notify('Attachment removed', 'info');
                        }}
                      >
                        <Trash2 class="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </div>

          <div class="border-t border-[var(--border)] pt-4">
            <div class="mb-2 flex items-center justify-between gap-2">
              <h3 class="text-xs font-semibold text-[var(--text-primary)]">Quick citation</h3>
              <label for="quick-cite-style" class="sr-only">Citation style</label>
              <SearchableSelect
                id="quick-cite-style"
                ariaLabel="Citation style"
                size="sm"
                bind:value={citeStyle}
                options={app.citationStyles.map((s) => ({
                  value: s.id,
                  label: s.name
                }))}
                searchPlaceholder="Search style…"
                class="w-48"
                onchange={(v) => app.setDefaultCitationStyle(v)}
              />
            </div>

            {#if citeLoading}
              <div class="space-y-2.5" role="status" aria-label="Formatting citation">
                <div class="sitasia-shimmer h-16 w-full rounded-lg"></div>
                <div class="sitasia-shimmer h-20 w-full rounded-lg"></div>
              </div>
            {:else}
              <div class="space-y-2.5">
                <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-2.5">
                  <div class="mb-1 flex items-center justify-between">
                    <span class="text-[11px] font-medium text-[var(--text-muted)]">In-text</span>
                    <button
                      type="button"
                      class="flex items-center gap-1 text-[11px] text-[var(--accent)] hover:underline"
                      onclick={async () => {
                        if (await copyToClipboard(citeInText)) app.notify('Copied in-text citation', 'success');
                      }}
                    >
                      <Copy class="h-3 w-3" />
                      Copy
                    </button>
                  </div>
                  <p class="font-mono text-xs text-[var(--text-primary)]">{citeInText || '—'}</p>
                </div>

                <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-2.5">
                  <div class="mb-1 flex items-center justify-between">
                    <span class="text-[11px] font-medium text-[var(--text-muted)]">Bibliography</span>
                    <button
                      type="button"
                      class="flex items-center gap-1 text-[11px] text-[var(--accent)] hover:underline"
                      onclick={async () => {
                        if (await copyToClipboard(citeBib)) app.notify('Copied bibliography entry', 'success');
                      }}
                    >
                      <Copy class="h-3 w-3" />
                      Copy
                    </button>
                  </div>
                  <p class="text-xs leading-relaxed text-[var(--text-primary)]">{citeBib || '—'}</p>
                </div>

                <button
                  type="button"
                  class="flex w-full items-center justify-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                  onclick={async () => {
                    if (await copyToClipboard(`\\cite{${item.citation_key}}`)) {
                      app.notify(`Copied \\cite{${item.citation_key}}`, 'success');
                    }
                  }}
                >
                  <Copy class="h-3.5 w-3.5" />
                  Copy LaTeX key
                </button>
              </div>
            {/if}
          </div>
        </div>
      {:else}
        <!-- AI Research Assistant (Local Ollama / BYOK) -->
        <div class="space-y-4 text-xs">
          <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3 space-y-2.5">
            <div class="flex items-center justify-between gap-2">
              <div class="min-w-0">
                <h3 class="font-semibold text-[var(--text-primary)]">Structured Summary</h3>
                <p class="truncate text-[10px] text-[var(--text-muted)]">
                  Provider: {app.aiConfig.provider} · {app.aiConfig.model}
                </p>
              </div>
              <button
                type="button"
                class="shrink-0 text-[11px] font-medium text-[var(--accent)] hover:underline"
                onclick={() => (app.settingsOpen = true)}
              >
                Configure
              </button>
            </div>

            <label class="flex items-center gap-2 text-[11px] text-[var(--text-secondary)]">
              <input
                type="checkbox"
                bind:checked={aiSaveAsNote}
                class="h-3.5 w-3.5 accent-[var(--accent)]"
              />
              Save extracted summary as a Markdown note
            </label>

            <button
              type="button"
              disabled={aiSummarizing}
              class="flex w-full items-center justify-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
              onclick={handleAiSummarize}
            >
              {#if aiSummarizing}
                <Loader2 class="h-3.5 w-3.5 animate-spin" />
                Extracting summary...
              {:else}
                <Sparkles class="h-3.5 w-3.5" />
                Auto-extract summary
              {/if}
            </button>

            {#if aiSummary}
              <div class="space-y-1.5 border-t border-[var(--border)] pt-2.5 text-[11px] leading-relaxed">
                <p><strong class="text-[var(--text-primary)]">Problem:</strong> {aiSummary.problem}</p>
                <p><strong class="text-[var(--text-primary)]">Method:</strong> {aiSummary.method}</p>
                <p><strong class="text-[var(--text-primary)]">Dataset:</strong> {aiSummary.dataset}</p>
                <p><strong class="text-[var(--text-primary)]">Results:</strong> {aiSummary.results}</p>
                <p><strong class="text-[var(--text-primary)]">Limitations:</strong> {aiSummary.limitations}</p>
                <button
                  type="button"
                  class="mt-1 flex w-full items-center justify-center gap-1 rounded-md border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-2.5 py-1.5 font-medium text-[var(--accent-text)] hover:bg-[var(--accent)]/15"
                  onclick={copyAiSummaryToSlr}
                >
                  Copy to SLR Matrix
                </button>
              </div>
            {/if}
          </div>

          <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-3 space-y-2.5">
            <div>
              <h3 class="font-semibold text-[var(--text-primary)]">Ask this Paper (Grounded PDF Q&amp;A)</h3>
              <p class="mt-0.5 text-[10px] text-[var(--text-muted)]">
                Retrieves relevant passages from the attached PDF, abstract, and notes using BM25 scoring.
              </p>
            </div>

            <form onsubmit={handleAiAsk} class="space-y-2">
              <label for="ai-question" class="sr-only">Question about this paper</label>
              <textarea
                id="ai-question"
                rows="3"
                required
                bind:value={aiQuestion}
                placeholder="e.g. What dataset and evaluation metric were used?"
                class="w-full resize-none rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] p-2 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              ></textarea>
              <button
                type="submit"
                disabled={aiAsking}
                class="flex w-full items-center justify-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
              >
                {#if aiAsking}
                  <Loader2 class="h-3.5 w-3.5 animate-spin" />
                  Thinking...
                {:else}
                  Ask with page citations
                {/if}
              </button>
            </form>

            {#if aiAnswer}
              <div class="space-y-2 border-t border-[var(--border)] pt-2.5">
                <div class="sitasia-prose text-xs">
                  {@html renderMarkdownWithLatex(aiAnswer.answer)}
                </div>
                {#if aiAnswer.citations.length > 0}
                  <div class="space-y-1">
                    <span class="text-[10px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                      Grounded Sources
                    </span>
                    <div class="flex flex-wrap gap-1">
                      {#each aiAnswer.citations as c, idx (`${c.source}-${idx}`)}
                        {#if c.page_number && app.selectedAttachments.length > 0}
                          <button
                            type="button"
                            class="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 font-mono text-[10px] font-medium text-[var(--accent-text)] hover:underline"
                            onclick={() => app.openPdfTab(app.selectedAttachments[0], item.title, c.page_number)}
                            title={c.text.slice(0, 180)}
                          >
                            p. {c.page_number}
                          </button>
                        {:else}
                          <span
                            class="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]"
                            title={c.text.slice(0, 180)}
                          >
                            {c.source}
                          </span>
                        {/if}
                      {/each}
                    </div>
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  {/if}
</aside>
