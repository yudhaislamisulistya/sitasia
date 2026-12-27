<script lang="ts">
  import * as pdfjsLib from 'pdfjs-dist';
  import pdfWorkerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
  import {
    ChevronLeft,
    ChevronRight,
    Copy,
    FilePlus2,
    Highlighter,
    Loader2,
    MessageSquare,
    MousePointer2,
    Square,
    Trash2,
    ZoomIn,
    ZoomOut
  } from 'lucide-svelte';
  import type { Annotation, AnnotationRect, AnnotationType } from '$lib/api/types';
  import { app, type PdfTab } from '$lib/stores/app.svelte';
  import { copyToClipboard } from '$lib/utils/format';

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
    } catch (err) {
      loadError = err instanceof Error ? err.message : 'Unable to load PDF document';
    } finally {
      loadingPdf = false;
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
        class="flex items-center gap-1 rounded-md bg-[var(--accent)] px-2 py-1 text-xs font-medium text-white hover:bg-[var(--accent-hover)]"
        onclick={saveAnnotationsAsNote}
      >
        <FilePlus2 class="h-3.5 w-3.5" />
        <span class="hidden sm:inline">Save to note</span>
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

    <!-- Annotations Sidebar -->
    <aside class="hidden w-[300px] shrink-0 flex-col border-l border-[var(--border)] bg-[var(--bg-surface)] md:flex">
      <div class="border-b border-[var(--border)] p-3">
        <div class="flex items-center justify-between">
          <h2 class="text-xs font-semibold text-[var(--text-primary)]">
            Annotations ({annotations.length})
          </h2>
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
        <div class="mt-2 flex items-center gap-1.5">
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
    </aside>
  </div>
</div>
