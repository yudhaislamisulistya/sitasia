<script lang="ts">
  import * as pdfjsLib from 'pdfjs-dist';
  import pdfWorkerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
  import {
    BookOpen,
    ChevronLeft,
    ChevronRight,
    Copy,
    Download,
    FilePlus2,
    Highlighter,
    Loader2,
    MessageSquare,
    MousePointer2,
    PanelRight,
    Plus,
    Save,
    Send,
    Settings,
    Sparkles,
    Square,
    Trash2,
    ZoomIn,
    ZoomOut
  } from 'lucide-svelte';
  import type {
    AiAnswer,
    Annotation,
    AnnotationRect,
    AnnotationType,
    Note
  } from '$lib/api/types';
  import { app, type PdfTab } from '$lib/stores/app.svelte';
  import { copyToClipboard } from '$lib/utils/format';
  import { renderMarkdownWithLatex } from '$lib/utils/markdown';

  pdfjsLib.GlobalWorkerOptions.workerSrc = pdfWorkerUrl;

  const HIGHLIGHT_COLORS = [
    { hex: '#facc15', label: 'Yellow' },
    { hex: '#4ade80', label: 'Green' },
    { hex: '#38bdf8', label: 'Blue' },
    { hex: '#fb7185', label: 'Red' },
    { hex: '#c084fc', label: 'Purple' }
  ];

  let { tab }: { tab: PdfTab } = $props();

  let pdfDoc = $state<pdfjsLib.PDFDocumentProxy | null>(null);
  let loadError = $state('');
  let loadingPdf = $state(true);
  let numPages = $state(0);
  let currentPage = $state(1);
  let scale = $state(1.25);

  let tool = $state<'select' | 'highlight' | 'note' | 'area'>('highlight');
  let activeColor = $state(HIGHLIGHT_COLORS[0].hex);
  let colorFilter = $state<string | null>(null);

  let annotations = $state<Annotation[]>([]);
  let liveConnected = $state(false);
  let selectedAnnotationId = $state<string | null>(null);
  let editingCommentId = $state<string | null>(null);
  let editingCommentText = $state('');

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let pageWrapEl = $state<HTMLDivElement | null>(null);
  let textLayerEl = $state<HTMLDivElement | null>(null);
  let renderWidth = $state(0);
  let renderHeight = $state(0);

  // Area selection drag state (normalized 0..1)
  let dragStart = $state<{ x: number; y: number } | null>(null);
  let dragRect = $state<AnnotationRect | null>(null);

  // Sticky note creation popover state
  let pendingNote = $state<{ x: number; y: number; text: string } | null>(null);

  // Right sidebar tabs: Highlights | Notebook | Ask AI
  let sidebarOpen = $state(true);
  let sidebarTab = $state<'highlights' | 'notebook' | 'ai'>('highlights');

  // Notebook state (paper-linked & standalone Markdown/LaTeX notes)
  let noteScope = $state<'paper' | 'standalone'>('paper');
  let paperNotes = $state<Note[]>([]);
  let standaloneNotes = $state<Note[]>([]);
  let loadingNotes = $state(false);
  let activeNoteId = $state<string | null>(null);
  let noteTitle = $state('');
  let noteContent = $state('');
  let notePreview = $state(false);
  let savingNote = $state(false);

  // Ask AI state
  let aiQuestion = $state('');
  let aiMessages = $state<{ question: string; response: AiAnswer }[]>([]);
  let aiAsking = $state(false);
  let aiSummarizing = $state(false);
  let aiError = $state('');

  const aiEnabled = $derived.by(() => {
    const cfg = app.aiConfig;
    if (!cfg.model?.trim()) return false;
    if (cfg.provider === 'ollama' || cfg.provider === 'custom') {
      return Boolean(cfg.base_url?.trim());
    }
    return Boolean(cfg.api_key?.trim());
  });

  const aiIsLocal = $derived(
    app.aiConfig.provider === 'ollama' ||
      /127\.0\.0\.1|localhost/i.test(app.aiConfig.base_url ?? '')
  );

  const visibleNotes = $derived(noteScope === 'paper' ? paperNotes : standaloneNotes);
  const notePageRefs = $derived.by(() => {
    const out: number[] = [];
    const seen = new Set<number>();
    const matches = noteContent.matchAll(/\[\[\s*Page\s+(\d+)\s*\]\]/gi);
    for (const m of matches) {
      const p = Number.parseInt(m[1], 10);
      if (!Number.isNaN(p) && p >= 1 && !seen.has(p)) {
        seen.add(p);
        out.push(p);
      }
    }
    return out;
  });

  const pageAnnotations = $derived(
    annotations.filter((a) => a.page_number === currentPage)
  );

  const filteredSidebarAnnotations = $derived(
    annotations
      .filter((a) => !colorFilter || a.color_hex.toLowerCase() === colorFilter.toLowerCase())
      .sort((a, b) => a.page_number - b.page_number || a.created_at.localeCompare(b.created_at))
  );

  let renderToken = 0;

  $effect(() => {
    const attId = tab.attachment.id;
    const initPage = tab.initialPage ?? 1;
    void loadDocumentAndAnnotations(attId, initPage);
  });

  $effect(() => {
    const wid = app.activeWorkspaceId;
    const attId = tab.attachment.id;
    if (!wid || !app.api.subscribeAnnotations) {
      liveConnected = false;
      return;
    }
    const unsub = app.api.subscribeAnnotations(
      wid,
      attId,
      (ev) => {
        if (ev.event_type === 'created' && ev.annotation) {
          const incoming = ev.annotation;
          if (!annotations.some((a) => a.id === incoming.id)) {
            annotations = [...annotations, incoming];
          }
        } else if (ev.event_type === 'updated' && ev.annotation) {
          const incoming = ev.annotation;
          annotations = annotations.map((a) => (a.id === incoming.id ? incoming : a));
        } else if (ev.event_type === 'deleted' && ev.deleted_id) {
          annotations = annotations.filter((a) => a.id !== ev.deleted_id);
        }
      },
      (connected) => {
        liveConnected = connected;
      }
    );
    return () => {
      unsub();
      liveConnected = false;
    };
  });

  $effect(() => {
    const doc = pdfDoc;
    const pageNum = currentPage;
    const zoom = scale;
    if (doc && canvasEl) {
      void renderPage(doc, pageNum, zoom);
    }
  });

  async function loadDocumentAndAnnotations(attachmentId: string, initPage: number) {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    loadingPdf = true;
    loadError = '';
    aiMessages = [];
    aiError = '';
    try {
      const [bytes, anns] = await Promise.all([
        app.api.fetchAttachmentBytes(wid, attachmentId),
        app.api.listAnnotations(wid, attachmentId)
      ]);
      const task = pdfjsLib.getDocument({ data: bytes });
      const doc = await task.promise;
      pdfDoc = doc;
      numPages = doc.numPages;
      currentPage = Math.max(1, Math.min(initPage, doc.numPages));
      annotations = anns;
      void loadNotebookNotes();
    } catch (err) {
      loadError = err instanceof Error ? err.message : 'Unable to load PDF document';
    } finally {
      loadingPdf = false;
    }
  }

  async function loadNotebookNotes() {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    loadingNotes = true;
    try {
      const [linked, allNotes] = await Promise.all([
        app.api.listNotes(wid, tab.itemId),
        app.api.listNotes(wid)
      ]);
      paperNotes = linked;
      standaloneNotes = allNotes.filter((n) => n.item_id === null);
      const list = noteScope === 'paper' ? paperNotes : standaloneNotes;
      if (list.length > 0 && (!activeNoteId || !list.some((n) => n.id === activeNoteId))) {
        selectNote(list[0]);
      } else if (list.length === 0) {
        activeNoteId = null;
        noteTitle = '';
        noteContent = '';
      }
    } catch {
      // non-fatal note list error
    } finally {
      loadingNotes = false;
    }
  }

  function selectNote(note: Note) {
    activeNoteId = note.id;
    noteTitle = note.title;
    noteContent = note.content_md;
    notePreview = false;
  }

  function switchNoteScope(next: 'paper' | 'standalone') {
    noteScope = next;
    const list = next === 'paper' ? paperNotes : standaloneNotes;
    if (list.length > 0) {
      selectNote(list[0]);
    } else {
      activeNoteId = null;
      noteTitle = '';
      noteContent = '';
      notePreview = false;
    }
  }

  async function handleCreateNotebookNote() {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    try {
      const created = await app.api.createNote(wid, {
        item_id: noteScope === 'paper' ? tab.itemId : null,
        title:
          noteScope === 'paper'
            ? `Notes — ${tab.itemTitle.slice(0, 36)}`
            : `Standalone Note`,
        content_md: `[[Page ${currentPage}]]\n\n`
      });
      if (noteScope === 'paper') {
        paperNotes = [created, ...paperNotes];
        if (app.selectedItemId === tab.itemId) {
          app.selectedNotes = [created, ...app.selectedNotes];
        }
      } else {
        standaloneNotes = [created, ...standaloneNotes];
      }
      app.workspaceNotes = [created, ...app.workspaceNotes];
      selectNote(created);
      app.notify('Created new note', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to create note', 'error');
    }
  }

  async function handleSaveNotebookNote() {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    savingNote = true;
    try {
      if (!activeNoteId) {
        const created = await app.api.createNote(wid, {
          item_id: noteScope === 'paper' ? tab.itemId : null,
          title: noteTitle.trim() || `Notes — ${tab.itemTitle.slice(0, 36)}`,
          content_md: noteContent
        });
        if (noteScope === 'paper') {
          paperNotes = [created, ...paperNotes];
          if (app.selectedItemId === tab.itemId) {
            app.selectedNotes = [created, ...app.selectedNotes];
          }
        } else {
          standaloneNotes = [created, ...standaloneNotes];
        }
        app.workspaceNotes = [created, ...app.workspaceNotes];
        activeNoteId = created.id;
      } else {
        const updated = await app.api.updateNote(wid, activeNoteId, {
          title: noteTitle.trim() || 'Untitled note',
          content_md: noteContent
        });
        if (noteScope === 'paper') {
          paperNotes = paperNotes.map((n) => (n.id === updated.id ? updated : n));
          if (app.selectedItemId === tab.itemId) {
            app.selectedNotes = app.selectedNotes.map((n) => (n.id === updated.id ? updated : n));
          }
        } else {
          standaloneNotes = standaloneNotes.map((n) => (n.id === updated.id ? updated : n));
        }
        app.workspaceNotes = app.workspaceNotes.map((n) => (n.id === updated.id ? updated : n));
      }
      app.notify('Note saved', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to save note', 'error');
    } finally {
      savingNote = false;
    }
  }

  async function handleDeleteNotebookNote(id: string) {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    try {
      await app.api.deleteNote(wid, id);
      paperNotes = paperNotes.filter((n) => n.id !== id);
      standaloneNotes = standaloneNotes.filter((n) => n.id !== id);
      app.selectedNotes = app.selectedNotes.filter((n) => n.id !== id);
      app.workspaceNotes = app.workspaceNotes.filter((n) => n.id !== id);
      const list = noteScope === 'paper' ? paperNotes : standaloneNotes;
      if (list.length > 0) {
        selectNote(list[0]);
      } else {
        activeNoteId = null;
        noteTitle = '';
        noteContent = '';
      }
      app.notify('Note deleted', 'info');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to delete note', 'error');
    }
  }

  function insertPageLinkIntoNote() {
    const marker = `[[Page ${currentPage}]] `;
    noteContent = noteContent ? `${noteContent}${noteContent.endsWith('\n') ? '' : '\n'}${marker}` : marker;
    notePreview = false;
  }

  function jumpToPage(page: number) {
    if (numPages > 0) {
      currentPage = Math.max(1, Math.min(numPages, page));
    }
  }

  async function savePdfToDownloads() {
    const wid = app.activeWorkspaceId;
    if (!wid || !app.api.saveAttachmentToDownloads) return;
    try {
      const saved = await app.api.saveAttachmentToDownloads(
        wid,
        tab.attachment.id,
        tab.attachment.file_name
      );
      app.notify(
        app.language === 'id'
          ? `PDF berhasil diunduh ke ${saved}`
          : `PDF downloaded to ${saved}`,
        'success'
      );
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to save PDF', 'error');
    }
  }

  async function handleAskAi(presetQuestion?: string) {
    const wid = app.activeWorkspaceId;
    const q = (presetQuestion ?? aiQuestion).trim();
    if (!wid || !q || aiAsking || !aiEnabled) return;
    if (!aiIsLocal && !app.requireOnline('Ask AI')) return;
    aiAsking = true;
    aiError = '';
    try {
      const res = await app.api.askPaperAi(wid, tab.itemId, q, app.aiConfig);
      aiMessages = [...aiMessages, { question: q, response: res }];
      if (!presetQuestion) aiQuestion = '';
    } catch (err) {
      aiError = err instanceof Error ? err.message : 'AI request failed';
    } finally {
      aiAsking = false;
    }
  }

  async function handleAiStructuredSummary() {
    const wid = app.activeWorkspaceId;
    if (!wid || aiSummarizing || !aiEnabled) return;
    if (!aiIsLocal && !app.requireOnline('AI structured summary')) return;
    aiSummarizing = true;
    aiError = '';
    try {
      const res = await app.api.summarizePaperAi(wid, tab.itemId, app.aiConfig, true);
      await loadNotebookNotes();
      aiMessages = [
        ...aiMessages,
        {
          question: 'Structured Summary (saved to Notebook)',
          response: {
            answer: res.markdown,
            citations: [],
            model: app.aiConfig.model,
            provider: app.aiConfig.provider
          }
        }
      ];
      app.notify('Structured summary saved to Notebook', 'success');
    } catch (err) {
      aiError = err instanceof Error ? err.message : 'AI summary failed';
    } finally {
      aiSummarizing = false;
    }
  }

  async function saveAiAnswerToNotebook(question: string, answer: string) {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    try {
      const created = await app.api.createNote(wid, {
        item_id: tab.itemId,
        title: `AI Q&A: ${question.slice(0, 38)}`,
        content_md: `**Question**: ${question}\n\n${answer}`
      });
      paperNotes = [created, ...paperNotes];
      if (app.selectedItemId === tab.itemId) {
        app.selectedNotes = [created, ...app.selectedNotes];
      }
      app.workspaceNotes = [created, ...app.workspaceNotes];
      noteScope = 'paper';
      selectNote(created);
      app.notify('Saved AI answer to Notebook', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to save AI answer', 'error');
    }
  }

  async function renderPage(doc: pdfjsLib.PDFDocumentProxy, pageNum: number, zoom: number) {
    const token = ++renderToken;
    const page = await doc.getPage(pageNum);
    if (token !== renderToken || !canvasEl) return;

    const viewport = page.getViewport({ scale: zoom });
    const dpr = Math.min(window.devicePixelRatio || 1, 2);

    canvasEl.width = Math.floor(viewport.width * dpr);
    canvasEl.height = Math.floor(viewport.height * dpr);
    canvasEl.style.width = `${viewport.width}px`;
    canvasEl.style.height = `${viewport.height}px`;
    renderWidth = viewport.width;
    renderHeight = viewport.height;

    const ctx = canvasEl.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    await page.render({ canvasContext: ctx, viewport }).promise;

    if (token !== renderToken || !textLayerEl) return;
    const textContent = await page.getTextContent();
    if (token !== renderToken || !textLayerEl) return;

    textLayerEl.innerHTML = '';
    for (const rawItem of textContent.items) {
      if (!('str' in rawItem) || !rawItem.str) continue;
      const tx = pdfjsLib.Util.transform(viewport.transform, rawItem.transform);
      const fontHeight = Math.hypot(tx[2], tx[3]);
      if (fontHeight <= 0) continue;

      const span = document.createElement('span');
      span.textContent = rawItem.str;
      span.style.left = `${tx[4]}px`;
      span.style.top = `${tx[5] - fontHeight}px`;
      span.style.fontSize = `${fontHeight}px`;
      span.style.fontFamily = 'sans-serif';
      if (rawItem.width > 0) {
        const targetWidth = rawItem.width * viewport.scale;
        span.style.width = `${targetWidth}px`;
        span.style.height = `${fontHeight * 1.15}px`;
        span.style.overflow = 'hidden';
      }
      textLayerEl.appendChild(span);
    }
  }

  function normCoords(event: MouseEvent): { x: number; y: number } | null {
    if (!pageWrapEl || renderWidth === 0 || renderHeight === 0) return null;
    const rect = pageWrapEl.getBoundingClientRect();
    const x = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
    const y = Math.max(0, Math.min(1, (event.clientY - rect.top) / rect.height));
    return { x, y };
  }

  async function saveAnnotation(input: {
    annotation_type: AnnotationType;
    rects?: AnnotationRect[];
    x?: number;
    y?: number;
    selected_text?: string | null;
    comment?: string | null;
  }) {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    try {
      const created = await app.api.createAnnotation(wid, tab.attachment.id, {
        annotation_type: input.annotation_type,
        page_number: currentPage,
        color_hex: activeColor,
        position_json: {
          rects: input.rects,
          x: input.x,
          y: input.y
        },
        selected_text: input.selected_text ?? null,
        comment: input.comment ?? null
      });
      annotations = [...annotations, created];
      selectedAnnotationId = created.id;
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to save annotation', 'error');
    }
  }

  async function handleTextMouseUp() {
    if (tool !== 'highlight' || !pageWrapEl) return;
    const selection = window.getSelection();
    if (!selection || selection.isCollapsed) return;
    const text = selection.toString().trim();
    if (!text) return;

    const range = selection.getRangeAt(0);
    const wrapRect = pageWrapEl.getBoundingClientRect();
    const rawRects = Array.from(range.getClientRects()).filter((r) => r.width > 1 && r.height > 1);
    const rects: AnnotationRect[] = rawRects.map((r) => ({
      x: Math.max(0, Math.min(1, (r.left - wrapRect.left) / wrapRect.width)),
      y: Math.max(0, Math.min(1, (r.top - wrapRect.top) / wrapRect.height)),
      w: Math.max(0.005, Math.min(1, r.width / wrapRect.width)),
      h: Math.max(0.005, Math.min(1, r.height / wrapRect.height))
    }));
    selection.removeAllRanges();
    if (rects.length === 0) return;

    await saveAnnotation({
      annotation_type: 'highlight',
      rects,
      selected_text: text
    });
    app.notify('Highlight saved', 'success');
  }

  function handleOverlayMouseDown(event: MouseEvent) {
    if (tool !== 'area') return;
    const pt = normCoords(event);
    if (!pt) return;
    dragStart = pt;
    dragRect = { x: pt.x, y: pt.y, w: 0, h: 0 };
  }

  function handleOverlayMouseMove(event: MouseEvent) {
    if (tool !== 'area' || !dragStart) return;
    const pt = normCoords(event);
    if (!pt) return;
    dragRect = {
      x: Math.min(dragStart.x, pt.x),
      y: Math.min(dragStart.y, pt.y),
      w: Math.abs(pt.x - dragStart.x),
      h: Math.abs(pt.y - dragStart.y)
    };
  }

  async function handleOverlayMouseUp() {
    if (tool !== 'area' || !dragRect) {
      dragStart = null;
      dragRect = null;
      return;
    }
    const finalRect = dragRect;
    dragStart = null;
    dragRect = null;
    if (finalRect.w < 0.015 || finalRect.h < 0.015) return;

    await saveAnnotation({
      annotation_type: 'area',
      rects: [finalRect],
      comment: 'Area snapshot'
    });
    app.notify('Area annotation saved', 'success');
  }

  function handlePageClick(event: MouseEvent) {
    if (tool !== 'note') return;
    if ((event.target as HTMLElement | null)?.closest('form')) return;
    const pt = normCoords(event);
    if (!pt) return;
    pendingNote = { x: pt.x, y: pt.y, text: '' };
  }

  async function submitPendingNote(event: SubmitEvent) {
    event.preventDefault();
    if (!pendingNote) return;
    const text = pendingNote.text.trim();
    if (!text) return;
    await saveAnnotation({
      annotation_type: 'note',
      x: pendingNote.x,
      y: pendingNote.y,
      comment: text
    });
    pendingNote = null;
    app.notify('Note pinned to page', 'success');
  }

  async function saveCommentEdit(ann: Annotation) {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    try {
      const updated = await app.api.updateAnnotation(wid, ann.id, {
        comment: editingCommentText.trim() || null
      });
      annotations = annotations.map((a) => (a.id === updated.id ? updated : a));
      editingCommentId = null;
      app.notify('Annotation updated', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to update annotation', 'error');
    }
  }

  async function removeAnnotation(id: string) {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    await app.api.deleteAnnotation(wid, id);
    annotations = annotations.filter((a) => a.id !== id);
    if (selectedAnnotationId === id) selectedAnnotationId = null;
    app.notify('Annotation removed', 'info');
  }

  async function copyMarkdownAnnotations() {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    try {
      const md = await app.api.exportAnnotationsMarkdown(wid, tab.attachment.id);
      if (await copyToClipboard(md)) {
        app.notify('Copied annotations as Markdown', 'success');
      }
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to export Markdown', 'error');
    }
  }

  async function saveAnnotationsAsNote() {
    const wid = app.activeWorkspaceId;
    if (!wid) return;
    try {
      const md = await app.api.exportAnnotationsMarkdown(wid, tab.attachment.id);
      const created = await app.api.createNote(wid, {
        item_id: tab.itemId,
        title: `Annotations — ${tab.attachment.file_name}`,
        content_md: md
      });
      if (app.selectedItemId === tab.itemId) {
        app.selectedNotes = [created, ...app.selectedNotes];
      }
      paperNotes = [created, ...paperNotes];
      app.workspaceNotes = [created, ...app.workspaceNotes];
      app.notify('Saved annotations to item notes', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to save note', 'error');
    }
  }
</script>

<div class="flex min-h-0 flex-1 flex-col bg-[var(--bg-canvas)]">
  <!-- Reader toolbar -->
  <div class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg-surface)] px-3 py-1.5">
    <!-- Page & Zoom Controls -->
    <div class="flex items-center gap-1.5">
      <button
        type="button"
        aria-label="Previous page"
        disabled={currentPage <= 1}
        class="rounded p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:opacity-35"
        onclick={() => (currentPage = Math.max(1, currentPage - 1))}
      >
        <ChevronLeft class="h-4 w-4" />
      </button>
      <div class="flex items-center gap-1 text-xs">
        <label for="pdf-page-input" class="sr-only">Current page</label>
        <input
          id="pdf-page-input"
          type="number"
          min="1"
          max={numPages || 1}
          value={currentPage}
          onchange={(e) => {
            const val = Number((e.currentTarget as HTMLInputElement).value);
            if (!Number.isNaN(val) && numPages > 0) {
              currentPage = Math.max(1, Math.min(numPages, Math.floor(val)));
            }
          }}
          class="w-12 rounded border border-[var(--border)] bg-[var(--bg-canvas)] px-1.5 py-0.5 text-center tabular-nums text-[var(--text-primary)]"
        />
        <span class="tabular-nums text-[var(--text-muted)]">/ {numPages || '–'}</span>
      </div>
      <button
        type="button"
        aria-label="Next page"
        disabled={currentPage >= numPages}
        class="rounded p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:opacity-35"
        onclick={() => (currentPage = Math.min(numPages, currentPage + 1))}
      >
        <ChevronRight class="h-4 w-4" />
      </button>

      <div class="mx-1 h-4 w-px bg-[var(--border)]"></div>

      <button
        type="button"
        aria-label="Zoom out"
        class="rounded p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
        onclick={() => (scale = Math.max(0.6, Number((scale - 0.15).toFixed(2))))}
      >
        <ZoomOut class="h-4 w-4" />
      </button>
      <span class="min-w-[44px] text-center tabular-nums text-xs text-[var(--text-secondary)]">
        {Math.round(scale * 100)}%
      </span>
      <button
        type="button"
        aria-label="Zoom in"
        class="rounded p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
        onclick={() => (scale = Math.min(2.6, Number((scale + 0.15).toFixed(2))))}
      >
        <ZoomIn class="h-4 w-4" />
      </button>
    </div>

    <!-- Annotation tools & colors -->
    <div class="flex flex-wrap items-center gap-2">
      <div class="flex items-center rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] p-0.5">
        <button
          type="button"
          aria-label="Select tool"
          class="rounded p-1.5 {tool === 'select' ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]' : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (tool = 'select')}
          title="Select"
        >
          <MousePointer2 class="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          aria-label="Highlight text tool"
          class="rounded p-1.5 {tool === 'highlight' ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]' : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (tool = 'highlight')}
          title="Highlight selected text"
        >
          <Highlighter class="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          aria-label="Sticky note tool"
          class="rounded p-1.5 {tool === 'note' ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]' : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (tool = 'note')}
          title="Click page to pin note"
        >
          <MessageSquare class="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          aria-label="Area snapshot tool"
          class="rounded p-1.5 {tool === 'area' ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]' : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (tool = 'area')}
          title="Drag box to annotate figure/table"
        >
          <Square class="h-3.5 w-3.5" />
        </button>
      </div>

      <div class="flex items-center gap-1" role="group" aria-label="Highlight colors">
        {#each HIGHLIGHT_COLORS as color (color.hex)}
          <button
            type="button"
            aria-label={`${color.label} highlight color`}
            class="h-4.5 w-4.5 rounded-full border-2 transition-transform {activeColor === color.hex
              ? 'scale-110 border-[var(--text-primary)]'
              : 'border-transparent'}"
            style={`background-color: ${color.hex};`}
            onclick={() => (activeColor = color.hex)}
          ></button>
        {/each}
      </div>

      <div class="mx-0.5 hidden h-4 w-px bg-[var(--border)] sm:block"></div>

      {#if liveConnected}
        <span
          class="inline-flex items-center gap-1 rounded-full border border-emerald-500/35 bg-emerald-500/10 px-2 py-0.5 text-[10px] font-semibold text-emerald-700 dark:text-emerald-300"
          title="Real-time annotation collaboration active"
        >
          <span class="h-1.5 w-1.5 rounded-full bg-emerald-500"></span>
          Live
        </span>
      {/if}

      <button
        type="button"
        class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
        onclick={copyMarkdownAnnotations}
      >
        <Copy class="h-3.5 w-3.5" />
        <span class="hidden sm:inline">Copy MD</span>
      </button>

      <button
        type="button"
        class="flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
        onclick={savePdfToDownloads}
        title="Save PDF to Downloads folder"
      >
        <Download class="h-3.5 w-3.5" />
        <span class="hidden sm:inline">Save PDF</span>
      </button>

      <button
        type="button"
        class="flex items-center gap-1 rounded-md bg-[var(--accent)] px-2 py-1 text-xs font-medium text-white hover:bg-[var(--accent-hover)]"
        onclick={saveAnnotationsAsNote}
      >
        <FilePlus2 class="h-3.5 w-3.5" />
        <span class="hidden sm:inline">Save to note</span>
      </button>

      <button
        type="button"
        aria-label={sidebarOpen ? 'Hide side panel' : 'Show side panel'}
        title={sidebarOpen ? 'Hide side panel' : 'Show Highlights, Notebook & Ask AI'}
        class="rounded-md border p-1.5 transition-colors {sidebarOpen
          ? 'border-[var(--accent)]/40 bg-[var(--accent-soft)] text-[var(--accent-text)]'
          : 'border-[var(--border)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
        onclick={() => (sidebarOpen = !sidebarOpen)}
      >
        <PanelRight class="h-3.5 w-3.5" />
      </button>
    </div>
  </div>

  <!-- Main Reader + Annotations Sidebar -->
  <div class="flex min-h-0 flex-1 overflow-hidden">
    <div class="flex flex-1 justify-center overflow-auto bg-[#e5e7eb] p-6 dark:bg-[#090d12]">
      {#if loadingPdf}
        <div class="flex flex-col items-center justify-center gap-2 text-xs text-[var(--text-secondary)]">
          <Loader2 class="h-6 w-6 animate-spin text-[var(--accent)]" />
          Loading PDF...
        </div>
      {:else if loadError}
        <div class="max-w-md rounded-lg border border-red-300 bg-red-50 p-4 text-xs text-red-800 dark:border-red-900 dark:bg-red-950/60 dark:text-red-200">
          {loadError}
        </div>
      {:else}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <div
          bind:this={pageWrapEl}
          role="application"
          aria-label={`PDF page ${currentPage}`}
          class="relative h-fit w-fit shrink-0 bg-white shadow-xl"
          style={`width: ${renderWidth}px; height: ${renderHeight}px;`}
          onmouseup={() => {
            if (tool === 'highlight') void handleTextMouseUp();
            if (tool === 'area') void handleOverlayMouseUp();
          }}
          onmousedown={handleOverlayMouseDown}
          onmousemove={handleOverlayMouseMove}
          onclick={handlePageClick}
          onkeydown={(e) => {
            if (e.key === 'Escape') {
              pendingNote = null;
              dragStart = null;
              dragRect = null;
            }
          }}
        >
          <canvas bind:this={canvasEl} class="block"></canvas>

          <!-- Selectable text overlay -->
          <div
            bind:this={textLayerEl}
            class="pdf-text-layer {tool === 'area' || tool === 'note' ? 'pointer-events-none' : ''}"
          ></div>

          <!-- Saved annotation overlays -->
          <div class="pointer-events-none absolute inset-0">
            {#each pageAnnotations as ann (ann.id)}
              {#if ann.annotation_type === 'note' && ann.position_json.x !== undefined && ann.position_json.y !== undefined}
                <button
                  type="button"
                  aria-label={`Sticky note on page ${ann.page_number}`}
                  class="pointer-events-auto absolute flex h-6 w-6 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-black/20 shadow-sm transition-transform {selectedAnnotationId === ann.id ? 'scale-125 ring-2 ring-[var(--accent)]' : ''}"
                  style={`left: ${ann.position_json.x * 100}%; top: ${ann.position_json.y * 100}%; background-color: ${ann.color_hex};`}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectedAnnotationId = ann.id;
                  }}
                >
                  <MessageSquare class="h-3 w-3 text-slate-900" />
                </button>
              {:else if ann.position_json.rects}
                {#each ann.position_json.rects as r, i (`${ann.id}-${i}`)}
                  <button
                    type="button"
                    aria-label={`${ann.annotation_type} annotation`}
                    class="pointer-events-auto absolute rounded-[2px] {selectedAnnotationId === ann.id ? 'ring-2 ring-[var(--accent)]' : ''}"
                    style={`left: ${r.x * 100}%; top: ${r.y * 100}%; width: ${r.w * 100}%; height: ${r.h * 100}%; background-color: ${ann.color_hex}${ann.annotation_type === 'area' ? '30' : '55'}; border: ${ann.annotation_type === 'area' ? `2px solid ${ann.color_hex}` : 'none'};`}
                    onclick={(e) => {
                      e.stopPropagation();
                      selectedAnnotationId = ann.id;
                    }}
                  ></button>
                {/each}
              {/if}
            {/each}

            {#if dragRect}
              <div
                class="absolute border-2 border-dashed"
                style={`left: ${dragRect.x * 100}%; top: ${dragRect.y * 100}%; width: ${dragRect.w * 100}%; height: ${dragRect.h * 100}%; border-color: ${activeColor}; background-color: ${activeColor}28;`}
              ></div>
            {/if}
          </div>

          {#if pendingNote}
            <form
              onsubmit={submitPendingNote}
              class="absolute z-20 w-60 rounded-lg border border-[var(--border)] bg-[var(--bg-surface)] p-2.5 shadow-xl"
              style={`left: ${Math.min(70, pendingNote.x * 100)}%; top: ${Math.min(78, pendingNote.y * 100)}%;`}
            >
              <label for="pending-pdf-note" class="mb-1 block text-[11px] font-medium text-[var(--text-secondary)]">
                Pin note on page {currentPage}
              </label>
              <textarea
                id="pending-pdf-note"
                rows="3"
                required
                bind:value={pendingNote.text}
                placeholder="Write a comment..."
                class="w-full rounded border border-[var(--border)] bg-[var(--bg-canvas)] p-1.5 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              ></textarea>
              <div class="mt-2 flex justify-end gap-1.5">
                <button
                  type="button"
                  class="rounded px-2 py-1 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                  onclick={() => (pendingNote = null)}
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  class="rounded bg-[var(--accent)] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[var(--accent-hover)]"
                >
                  Pin note
                </button>
              </div>
            </form>
          {/if}
        </div>
      {/if}
    </div>

    <!-- 3-Tab Side Panel: Highlights | Notebook | Ask AI -->
    {#if sidebarOpen}
      <aside class="flex w-80 shrink-0 flex-col border-l border-[var(--border)] bg-[var(--bg-surface)] xl:w-[348px]">
        <div class="border-b border-[var(--border)] p-2">
          <div class="grid grid-cols-3 rounded-lg bg-[var(--bg-subtle)] p-0.5 text-[11px] font-medium">
            <button
              type="button"
              class="flex items-center justify-center gap-1 rounded-md py-1.5 transition-colors {sidebarTab === 'highlights'
                ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
              onclick={() => (sidebarTab = 'highlights')}
            >
              <Highlighter class="h-3 w-3" />
              <span>Marks ({annotations.length})</span>
            </button>
            <button
              type="button"
              class="flex items-center justify-center gap-1 rounded-md py-1.5 transition-colors {sidebarTab === 'notebook'
                ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
              onclick={() => {
                sidebarTab = 'notebook';
                if (paperNotes.length === 0 && standaloneNotes.length === 0) {
                  void loadNotebookNotes();
                }
              }}
            >
              <BookOpen class="h-3 w-3" />
              <span>Notebook</span>
            </button>
            <button
              type="button"
              class="flex items-center justify-center gap-1 rounded-md py-1.5 transition-colors {sidebarTab === 'ai'
                ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
              onclick={() => (sidebarTab = 'ai')}
            >
              <Sparkles class="h-3 w-3 {aiEnabled ? 'text-[var(--accent)]' : ''}" />
              <span>Ask AI</span>
            </button>
          </div>
        </div>

        {#if sidebarTab === 'highlights'}
          <div class="border-b border-[var(--border)] px-3 py-2">
            <div class="flex items-center justify-between">
              <span class="text-[11px] font-medium text-[var(--text-secondary)]">Filter by color</span>
              {#if colorFilter}
                <button
                  type="button"
                  class="text-[11px] text-[var(--accent)] hover:underline"
                  onclick={() => (colorFilter = null)}
                >
                  All colors
                </button>
              {/if}
            </div>
            <div class="mt-1.5 flex items-center gap-1.5">
              {#each HIGHLIGHT_COLORS as color (color.hex)}
                <button
                  type="button"
                  aria-label={`Filter by ${color.label}`}
                  class="h-4 w-4 rounded-full border-2 {colorFilter === color.hex
                    ? 'border-[var(--text-primary)]'
                    : 'border-transparent opacity-80 hover:opacity-100'}"
                  style={`background-color: ${color.hex};`}
                  onclick={() => (colorFilter = colorFilter === color.hex ? null : color.hex)}
                ></button>
              {/each}
            </div>
          </div>

          <div class="min-h-0 flex-1 space-y-2 overflow-y-auto p-3">
            {#if filteredSidebarAnnotations.length === 0}
              <p class="rounded-lg border border-dashed border-[var(--border)] p-4 text-center text-xs text-[var(--text-muted)]">
                Select text with the Highlight tool, drag an Area box, or click with Note to annotate.
              </p>
            {:else}
              {#each filteredSidebarAnnotations as ann (ann.id)}
                <div
                  class="rounded-lg border p-2.5 text-xs transition-colors {selectedAnnotationId === ann.id
                    ? 'border-[var(--accent)] bg-[var(--bg-selected)]'
                    : 'border-[var(--border)] bg-[var(--bg-canvas)]'}"
                >
                  <div class="mb-1.5 flex items-center justify-between">
                    <button
                      type="button"
                      class="flex items-center gap-1.5 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--accent)]"
                      onclick={() => {
                        currentPage = ann.page_number;
                        selectedAnnotationId = ann.id;
                      }}
                    >
                      <span class="h-2.5 w-2.5 rounded-full" style={`background-color: ${ann.color_hex};`}></span>
                      <span>Page {ann.page_number}</span>
                      <span class="capitalize text-[var(--text-muted)]">{ann.annotation_type}</span>
                    </button>
                    <button
                      type="button"
                      aria-label="Delete annotation"
                      class="text-[var(--text-muted)] hover:text-[var(--danger)]"
                      onclick={() => removeAnnotation(ann.id)}
                    >
                      <Trash2 class="h-3.5 w-3.5" />
                    </button>
                  </div>

                  {#if ann.selected_text}
                    <blockquote
                      class="mb-1.5 border-l-2 pl-2 text-[11px] leading-relaxed text-[var(--text-primary)]"
                      style={`border-color: ${ann.color_hex};`}
                    >
                      {ann.selected_text}
                    </blockquote>
                  {/if}

                  {#if editingCommentId === ann.id}
                    <div class="space-y-1.5">
                      <label for={`edit-ann-${ann.id}`} class="sr-only">Annotation comment</label>
                      <textarea
                        id={`edit-ann-${ann.id}`}
                        rows="2"
                        bind:value={editingCommentText}
                        class="w-full rounded border border-[var(--border)] bg-[var(--bg-surface)] p-1.5 text-xs text-[var(--text-primary)]"
                      ></textarea>
                      <div class="flex justify-end gap-1">
                        <button type="button" class="px-2 py-0.5 text-[11px] text-[var(--text-muted)]" onclick={() => (editingCommentId = null)}>
                          Cancel
                        </button>
                        <button type="button" class="rounded bg-[var(--accent)] px-2 py-0.5 text-[11px] text-white" onclick={() => saveCommentEdit(ann)}>
                          Save
                        </button>
                      </div>
                    </div>
                  {:else}
                    <button
                      type="button"
                      class="w-full text-left text-[11px] {ann.comment ? 'text-[var(--text-secondary)]' : 'italic text-[var(--text-muted)] hover:text-[var(--text-secondary)]'}"
                      onclick={() => {
                        editingCommentId = ann.id;
                        editingCommentText = ann.comment ?? '';
                      }}
                    >
                      {ann.comment || 'Add a comment...'}
                    </button>
                  {/if}
                </div>
              {/each}
            {/if}
          </div>
        {:else if sidebarTab === 'notebook'}
          <div class="flex min-h-0 flex-1 flex-col p-3 text-xs">
            <div class="mb-2 flex items-center justify-between gap-2">
              <div class="flex rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] p-0.5 text-[10px] font-medium">
                <button
                  type="button"
                  class="rounded px-2 py-0.5 {noteScope === 'paper'
                    ? 'bg-[var(--accent)] text-white'
                    : 'text-[var(--text-secondary)]'}"
                  onclick={() => switchNoteScope('paper')}
                >
                  This Paper ({paperNotes.length})
                </button>
                <button
                  type="button"
                  class="rounded px-2 py-0.5 {noteScope === 'standalone'
                    ? 'bg-[var(--accent)] text-white'
                    : 'text-[var(--text-secondary)]'}"
                  onclick={() => switchNoteScope('standalone')}
                >
                  Standalone ({standaloneNotes.length})
                </button>
              </div>
              <button
                type="button"
                class="inline-flex items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                onclick={handleCreateNotebookNote}
              >
                <Plus class="h-3 w-3" />
                New
              </button>
            </div>

            {#if loadingNotes}
              <div class="flex items-center justify-center py-6 text-[var(--text-muted)]">
                <Loader2 class="mr-2 h-4 w-4 animate-spin text-[var(--accent)]" />
                Loading notes…
              </div>
            {:else}
              {#if visibleNotes.length > 0}
                <div class="mb-2 flex max-h-24 flex-wrap gap-1 overflow-y-auto">
                  {#each visibleNotes as n (n.id)}
                    <button
                      type="button"
                      class="flex max-w-full items-center gap-1 rounded-md border px-2 py-1 text-[11px] transition-colors {activeNoteId === n.id
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)] font-medium text-[var(--accent-text)]'
                        : 'border-[var(--border)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'}"
                      onclick={() => selectNote(n)}
                    >
                      <span class="truncate max-w-[160px]">{n.title}</span>
                    </button>
                  {/each}
                </div>
              {/if}

              <div class="flex min-h-0 flex-1 flex-col gap-2">
                <div class="flex items-center gap-1.5">
                  <input
                    type="text"
                    bind:value={noteTitle}
                    placeholder={noteScope === 'paper' ? 'Note title for this paper…' : 'Standalone note title…'}
                    class="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-xs font-medium text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  />
                  {#if activeNoteId}
                    <button
                      type="button"
                      aria-label="Delete current note"
                      class="rounded p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
                      onclick={() => activeNoteId && handleDeleteNotebookNote(activeNoteId)}
                    >
                      <Trash2 class="h-3.5 w-3.5" />
                    </button>
                  {/if}
                </div>

                <div class="flex items-center justify-between gap-2 text-[10px]">
                  <div class="flex rounded border border-[var(--border)] bg-[var(--bg-canvas)] p-0.5">
                    <button
                      type="button"
                      class="rounded px-2 py-0.5 {!notePreview ? 'bg-[var(--bg-surface)] font-medium text-[var(--text-primary)]' : 'text-[var(--text-muted)]'}"
                      onclick={() => (notePreview = false)}
                    >
                      Write
                    </button>
                    <button
                      type="button"
                      class="rounded px-2 py-0.5 {notePreview ? 'bg-[var(--bg-surface)] font-medium text-[var(--text-primary)]' : 'text-[var(--text-muted)]'}"
                      onclick={() => (notePreview = true)}
                    >
                      Preview
                    </button>
                  </div>
                  <button
                    type="button"
                    class="rounded border border-[var(--border)] px-2 py-0.5 font-mono text-[var(--accent)] hover:bg-[var(--bg-hover)]"
                    onclick={insertPageLinkIntoNote}
                    title="Insert a clickable reference to the current PDF page"
                  >
                    + [[Page {currentPage}]]
                  </button>
                </div>

                {#if notePreview}
                  <div class="min-h-0 flex-1 overflow-y-auto rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] p-2.5 text-xs leading-relaxed text-[var(--text-primary)] prose-sm">
                    {#if noteContent.trim()}
                      {@html renderMarkdownWithLatex(noteContent)}
                    {:else}
                      <p class="italic text-[var(--text-muted)]">Nothing to preview yet.</p>
                    {/if}
                  </div>
                  {#if notePageRefs.length > 0}
                    <div class="flex flex-wrap items-center gap-1 text-[10px]">
                      <span class="text-[var(--text-muted)]">Jump to:</span>
                      {#each notePageRefs as p (p)}
                        <button
                          type="button"
                          class="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 font-mono text-[var(--accent-text)] hover:underline"
                          onclick={() => jumpToPage(p)}
                        >
                          Page {p}
                        </button>
                      {/each}
                    </div>
                  {/if}
                {:else}
                  <textarea
                    bind:value={noteContent}
                    placeholder="Write Markdown notes or $LaTeX$ equations… Click + [[Page N]] to link pages."
                    class="min-h-[160px] flex-1 resize-none rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] p-2.5 font-mono text-[11px] leading-relaxed text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  ></textarea>
                {/if}

                <button
                  type="button"
                  disabled={savingNote}
                  class="flex items-center justify-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
                  onclick={handleSaveNotebookNote}
                >
                  {#if savingNote}
                    <Loader2 class="h-3.5 w-3.5 animate-spin" />
                    Saving…
                  {:else}
                    <Save class="h-3.5 w-3.5" />
                    Save note
                  {/if}
                </button>
              </div>
            {/if}
          </div>
        {:else}
          <!-- Ask AI Tab -->
          <div class="flex min-h-0 flex-1 flex-col p-3 text-xs">
            {#if !aiEnabled}
              <div class="my-auto space-y-3 rounded-xl border border-dashed border-[var(--border-strong)] bg-[var(--bg-canvas)] p-4 text-center">
                <Sparkles class="mx-auto h-6 w-6 text-[var(--accent)]" />
                <div class="space-y-1">
                  <h3 class="font-semibold text-[var(--text-primary)]">AI Assistant is not configured</h3>
                  <p class="text-[11px] leading-relaxed text-[var(--text-muted)]">
                    Configure a local Ollama model, Gemini, OpenAI-compatible, or custom AI provider in Settings to ask questions about this PDF.
                  </p>
                </div>
                <button
                  type="button"
                  class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 text-xs font-medium text-white hover:bg-[var(--accent-hover)]"
                  onclick={() => app.openSettings('ai')}
                >
                  <Settings class="h-3.5 w-3.5" />
                  Open AI Settings
                </button>
              </div>
            {:else}
              <div class="mb-2 flex items-center justify-between gap-2">
                <span class="truncate rounded bg-[var(--accent-soft)] px-2 py-0.5 text-[10px] font-medium text-[var(--accent-text)]">
                  {app.aiConfig.provider_name || app.aiConfig.provider} · {app.aiConfig.model}
                </span>
                <button
                  type="button"
                  disabled={aiSummarizing || (!aiIsLocal && !app.isOnline)}
                  class="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border)] px-2 py-1 text-[10px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50"
                  onclick={handleAiStructuredSummary}
                  title="Extract structured summary and save to Notebook"
                >
                  {#if aiSummarizing}
                    <Loader2 class="h-3 w-3 animate-spin" />
                  {:else}
                    <Sparkles class="h-3 w-3 text-[var(--accent)]" />
                  {/if}
                  Summary
                </button>
              </div>

              {#if !aiIsLocal && !app.isOnline}
                <p class="mb-2 rounded-md border border-amber-500/40 bg-amber-500/10 px-2.5 py-1.5 text-[11px] text-amber-800 dark:text-amber-200">
                  You are offline. Switch to local Ollama in AI Settings or reconnect to query cloud AI.
                </p>
              {/if}

              {#if aiMessages.length === 0}
                <div class="space-y-1.5 py-2">
                  <p class="text-[11px] text-[var(--text-muted)]">Quick questions for this paper:</p>
                  {#each [
                    'Summarize the main contributions of this paper.',
                    'What methodology and dataset were used?',
                    'What are the key limitations and future work?'
                  ] as prompt (prompt)}
                    <button
                      type="button"
                      disabled={aiAsking || (!aiIsLocal && !app.isOnline)}
                      class="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-2 text-left text-[11px] text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)] disabled:opacity-50"
                      onclick={() => handleAskAi(prompt)}
                    >
                      {prompt}
                    </button>
                  {/each}
                </div>
              {/if}

              <div class="min-h-0 flex-1 space-y-2.5 overflow-y-auto py-1">
                {#each aiMessages as msg, idx (idx)}
                  <div class="space-y-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-2.5">
                    <p class="font-medium text-[var(--text-primary)]">{msg.question}</p>
                    <div class="text-[11px] leading-relaxed text-[var(--text-secondary)]">
                      {@html renderMarkdownWithLatex(msg.response.answer)}
                    </div>
                    <div class="flex flex-wrap items-center justify-between gap-1 pt-1">
                      <div class="flex flex-wrap gap-1">
                        {#each msg.response.citations as cit, ci (ci)}
                          {#if cit.page_number}
                            <button
                              type="button"
                              class="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--accent-text)] hover:underline"
                              onclick={() => jumpToPage(cit.page_number!)}
                            >
                              p. {cit.page_number}
                            </button>
                          {/if}
                        {/each}
                      </div>
                      <button
                        type="button"
                        class="inline-flex items-center gap-1 text-[10px] font-medium text-[var(--accent)] hover:underline"
                        onclick={() => saveAiAnswerToNotebook(msg.question, msg.response.answer)}
                      >
                        <BookOpen class="h-3 w-3" />
                        Save to Notebook
                      </button>
                    </div>
                  </div>
                {/each}

                {#if aiAsking}
                  <div class="flex items-center gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-2.5 text-[11px] text-[var(--text-muted)]">
                    <Loader2 class="h-3.5 w-3.5 animate-spin text-[var(--accent)]" />
                    Thinking from document text…
                  </div>
                {/if}
              </div>

              {#if aiError}
                <p class="mb-2 rounded border border-red-400/40 bg-red-500/10 px-2 py-1 text-[11px] text-red-700 dark:text-red-300">
                  {aiError}
                </p>
              {/if}

              <form
                onsubmit={(e) => {
                  e.preventDefault();
                  void handleAskAi();
                }}
                class="mt-2 flex items-center gap-1.5 border-t border-[var(--border)] pt-2"
              >
                <input
                  type="text"
                  bind:value={aiQuestion}
                  placeholder="Ask about this document…"
                  disabled={aiAsking || (!aiIsLocal && !app.isOnline)}
                  class="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-xs text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none disabled:opacity-50"
                />
                <button
                  type="submit"
                  aria-label="Ask AI"
                  disabled={aiAsking || !aiQuestion.trim() || (!aiIsLocal && !app.isOnline)}
                  class="rounded-md bg-[var(--accent)] p-1.5 text-white hover:bg-[var(--accent-hover)] disabled:opacity-50"
                >
                  {#if aiAsking}
                    <Loader2 class="h-3.5 w-3.5 animate-spin" />
                  {:else}
                    <Send class="h-3.5 w-3.5" />
                  {/if}
                </button>
              </form>
            {/if}
          </div>
        {/if}
      </aside>
    {/if}
  </div>
</div>
