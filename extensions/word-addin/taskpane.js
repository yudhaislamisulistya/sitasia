const BRIDGE_STORAGE_KEY = 'sitasia.word.bridgeUrl';
const STYLE_STORAGE_KEY = 'sitasia.word.style';
const CITED_PROP_KEY = 'SitasiaCitedIds';
const DEFAULT_BRIDGE_URL = 'http://127.0.0.1:23119';

const state = {
  bridgeUrl: DEFAULT_BRIDGE_URL,
  style: 'apa',
  results: [],
  selectedId: null,
  citedIds: [],
  citedItems: new Map(),
  connected: false
};

const els = {};

function inWordHost() {
  return typeof globalThis.Word !== 'undefined' && typeof globalThis.Word.run === 'function';
}

function getEl(id) {
  return document.getElementById(id);
}

function formatAuthors(authors) {
  if (!Array.isArray(authors) || authors.length === 0) return 'Unknown author';
  const last = (a) => a.family || a.literal || a.given || 'Unknown';
  if (authors.length === 1) return last(authors[0]);
  if (authors.length === 2) return `${last(authors[0])} & ${last(authors[1])}`;
  return `${last(authors[0])} et al.`;
}

function setFeedback(message, isError = false) {
  els.feedback.textContent = message;
  els.feedback.classList.toggle('error', isError);
  els.feedback.classList.toggle('hidden', !message);
}

function setStatus(label, online) {
  state.connected = online;
  els.status.textContent = label;
  els.status.classList.toggle('status-online', online);
  els.status.classList.toggle('status-offline', !online);
  els.status.classList.remove('status-checking');
}

async function bridgeFetch(path, options = {}) {
  const base = state.bridgeUrl.replace(/\/+$/, '');
  const res = await fetch(`${base}${path}`, {
    ...options,
    headers: {
      Accept: 'application/json',
      ...(options.body ? { 'Content-Type': 'application/json' } : {}),
      ...(options.headers || {})
    }
  });
  if (!res.ok) {
    const body = await res.text().catch(() => '');
    throw new Error(body || `Bridge returned HTTP ${res.status}`);
  }
  return res.json();
}

async function loadSavedPrefs() {
  try {
    const savedUrl = localStorage.getItem(BRIDGE_STORAGE_KEY);
    if (savedUrl) state.bridgeUrl = savedUrl;
    const savedStyle = localStorage.getItem(STYLE_STORAGE_KEY);
    if (savedStyle) state.style = savedStyle;
  } catch {
    // ignore storage errors in restricted hosts
  }
  els.bridgeUrlInput.value = state.bridgeUrl;
  els.styleSelect.value = state.style;
}

async function loadCitedIdsFromDocument() {
  if (!inWordHost()) return;
  try {
    await globalThis.Word.run(async (context) => {
      const props = context.document.properties.customProperties;
      const item = props.getItemOrNullObject(CITED_PROP_KEY);
      item.load('value');
      await context.sync();
      if (!item.isNullObject && typeof item.value === 'string') {
        const parsed = JSON.parse(item.value);
        if (Array.isArray(parsed)) {
          state.citedIds = parsed.filter((id) => typeof id === 'string');
        }
      }
    });
  } catch {
    // ignore when document property API is unavailable
  }
}

async function persistCitedIdsToDocument() {
  if (!inWordHost()) return;
  try {
    await globalThis.Word.run(async (context) => {
      const props = context.document.properties.customProperties;
      props.add(CITED_PROP_KEY, JSON.stringify(state.citedIds));
      await context.sync();
    });
  } catch {
    // ignore when document property API is unavailable
  }
}

function renderResults() {
  els.resultsList.innerHTML = '';
  if (state.results.length === 0) {
    const li = document.createElement('li');
    li.className = 'empty';
    li.textContent = 'No matching references found.';
    els.resultsList.appendChild(li);
    els.insertCitationBtn.disabled = true;
    return;
  }

  for (const hit of state.results) {
    const item = hit.item || hit;
    const li = document.createElement('li');
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `item${state.selectedId === item.id ? ' selected' : ''}`;
    btn.onclick = () => {
      state.selectedId = item.id;
      renderResults();
    };

    const title = document.createElement('span');
    title.className = 'item-title';
    title.textContent = item.title || 'Untitled';

    const meta = document.createElement('span');
    meta.className = 'item-meta';
    const year = item.year ? ` (${item.year})` : '';
    const venue = item.venue ? ` · ${item.venue}` : '';
    meta.textContent = `${formatAuthors(item.authors)}${year}${venue}`;

    btn.appendChild(title);
    btn.appendChild(meta);
    li.appendChild(btn);
    els.resultsList.appendChild(li);
  }

  els.insertCitationBtn.disabled = !state.selectedId;
}

function renderCited() {
  els.citedCount.textContent = String(state.citedIds.length);
  els.insertBibBtn.disabled = state.citedIds.length === 0;
  els.citedList.innerHTML = '';

  if (state.citedIds.length === 0) {
    const li = document.createElement('li');
    li.className = 'empty';
    li.textContent = 'No citations inserted yet.';
    els.citedList.appendChild(li);
    return;
  }

  for (const id of state.citedIds) {
    const cached = state.citedItems.get(id);
    const li = document.createElement('li');
    li.className = 'item';
    const title = document.createElement('span');
    title.className = 'item-title';
    title.textContent = cached ? cached.title : id;
    const meta = document.createElement('span');
    meta.className = 'item-meta';
    meta.textContent = cached
      ? `${formatAuthors(cached.authors)}${cached.year ? ` (${cached.year})` : ''}`
      : 'Stored in document';
    li.appendChild(title);
    li.appendChild(meta);
    els.citedList.appendChild(li);
  }
}

async function connectAndLoadStyles() {
  setStatus('Connecting to Desktop…', false);
  try {
    const ping = await bridgeFetch('/ping');
    setStatus(`Connected (v${ping.version || 'desktop'})`, true);
    const styles = await bridgeFetch('/cite/styles').catch(() => []);
    if (Array.isArray(styles) && styles.length > 0) {
      const current = state.style;
      els.styleSelect.innerHTML = '';
      for (const s of styles) {
        const opt = document.createElement('option');
        opt.value = s.id;
        opt.textContent = s.name;
        els.styleSelect.appendChild(opt);
      }
      if (styles.some((s) => s.id === current)) {
        els.styleSelect.value = current;
      } else {
        state.style = styles[0].id;
        els.styleSelect.value = state.style;
      }
    }
    await runSearch('');
  } catch (err) {
    setStatus('Sitasia Desktop not detected', false);
    setFeedback(
      err instanceof Error
        ? `Open Sitasia Desktop to enable local bridge (${err.message}).`
        : 'Open Sitasia Desktop to enable local bridge.',
      true
    );
  }
}

async function runSearch(query) {
  setFeedback('');
  try {
    const params = new URLSearchParams({ q: query.trim(), limit: '25' });
    const data = await bridgeFetch(`/cite/search?${params.toString()}`);
    state.results = Array.isArray(data.hits) ? data.hits : Array.isArray(data) ? data : [];
    for (const hit of state.results) {
      const item = hit.item || hit;
      if (item && item.id) {
        state.citedItems.set(item.id, item);
      }
    }
    if (!state.selectedId && state.results.length > 0) {
      const first = state.results[0].item || state.results[0];
      state.selectedId = first.id;
    }
    renderResults();
  } catch (err) {
    setFeedback(err instanceof Error ? err.message : 'Search failed', true);
  }
}

async function insertTextOrCopy(text, label) {
  if (inWordHost()) {
    await globalThis.Word.run(async (context) => {
      const range = context.document.getSelection();
      range.insertText(text, globalThis.Word.InsertLocation.replace);
      await context.sync();
    });
    setFeedback(`Inserted ${label}.`);
    return;
  }
  await navigator.clipboard.writeText(text);
  setFeedback(`Copied ${label} (Word host not detected).`);
}

async function handleInsertCitation() {
  if (!state.selectedId) return;
  try {
    const formatted = await bridgeFetch('/cite/format', {
      method: 'POST',
      body: JSON.stringify({
        item_ids: [state.selectedId],
        style: state.style,
        mode: 'in-text',
        format: 'plain'
      })
    });
    const inText =
      (Array.isArray(formatted.in_text) && formatted.in_text[0]) ||
      (Array.isArray(formatted.bibliography) && formatted.bibliography[0]) ||
      '';
    if (!inText) {
      setFeedback('Empty citation returned from Sitasia Desktop.', true);
      return;
    }

    await insertTextOrCopy(inText, 'citation');
    if (!state.citedIds.includes(state.selectedId)) {
      state.citedIds = [...state.citedIds, state.selectedId];
      await persistCitedIdsToDocument();
      renderCited();
    }
  } catch (err) {
    setFeedback(err instanceof Error ? err.message : 'Failed to insert citation', true);
  }
}

async function handleInsertBibliography() {
  if (state.citedIds.length === 0) return;
  try {
    const formatted = await bridgeFetch('/cite/format', {
      method: 'POST',
      body: JSON.stringify({
        item_ids: state.citedIds,
        style: state.style,
        mode: 'bibliography',
        format: 'plain'
      })
    });
    const entries = Array.isArray(formatted.bibliography) ? formatted.bibliography : [];
    if (entries.length === 0) {
      setFeedback('No bibliography entries returned.', true);
      return;
    }

    if (inWordHost()) {
      await globalThis.Word.run(async (context) => {
        const body = context.document.body;
        body.insertParagraph('References', globalThis.Word.InsertLocation.end);
        for (const entry of entries) {
          body.insertParagraph(entry, globalThis.Word.InsertLocation.end);
        }
        await context.sync();
      });
      setFeedback(`Inserted bibliography (${entries.length} entries).`);
    } else {
      await navigator.clipboard.writeText(`References\n\n${entries.join('\n\n')}`);
      setFeedback(`Copied bibliography (${entries.length} entries).`);
    }
  } catch (err) {
    setFeedback(err instanceof Error ? err.message : 'Failed to insert bibliography', true);
  }
}

async function bootstrap() {
  els.status = getEl('bridge-status');
  els.settingsPanel = getEl('settings-panel');
  els.toggleSettings = getEl('toggle-settings');
  els.bridgeUrlInput = getEl('bridge-url-input');
  els.saveBridgeUrl = getEl('save-bridge-url');
  els.styleSelect = getEl('style-select');
  els.searchForm = getEl('search-form');
  els.searchInput = getEl('search-input');
  els.feedback = getEl('feedback');
  els.resultsList = getEl('results-list');
  els.refreshBtn = getEl('refresh-btn');
  els.insertCitationBtn = getEl('insert-citation-btn');
  els.citedCount = getEl('cited-count');
  els.citedList = getEl('cited-list');
  els.clearCitedBtn = getEl('clear-cited-btn');
  els.insertBibBtn = getEl('insert-bib-btn');

  await loadSavedPrefs();
  await loadCitedIdsFromDocument();
  renderCited();

  els.toggleSettings.onclick = () => {
    els.settingsPanel.classList.toggle('hidden');
  };

  els.saveBridgeUrl.onclick = async () => {
    state.bridgeUrl = els.bridgeUrlInput.value.trim() || DEFAULT_BRIDGE_URL;
    try {
      localStorage.setItem(BRIDGE_STORAGE_KEY, state.bridgeUrl);
    } catch {
      // ignore
    }
    els.settingsPanel.classList.add('hidden');
    await connectAndLoadStyles();
  };

  els.styleSelect.onchange = () => {
    state.style = els.styleSelect.value;
    try {
      localStorage.setItem(STYLE_STORAGE_KEY, state.style);
    } catch {
      // ignore
    }
  };

  els.searchForm.onsubmit = async (event) => {
    event.preventDefault();
    await runSearch(els.searchInput.value);
  };

  els.refreshBtn.onclick = () => connectAndLoadStyles();
  els.insertCitationBtn.onclick = () => handleInsertCitation();
  els.insertBibBtn.onclick = () => handleInsertBibliography();
  els.clearCitedBtn.onclick = async () => {
    state.citedIds = [];
    await persistCitedIdsToDocument();
    renderCited();
  };

  await connectAndLoadStyles();
}

if (typeof globalThis.Office !== 'undefined' && typeof globalThis.Office.onReady === 'function') {
  globalThis.Office.onReady(() => {
    void bootstrap();
  });
} else {
  document.addEventListener('DOMContentLoaded', () => {
    void bootstrap();
  });
}
