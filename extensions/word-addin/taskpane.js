const MODE_STORAGE_KEY = 'sitasia.word.mode';
const BRIDGE_STORAGE_KEY = 'sitasia.word.bridgeUrl';
const SERVER_STORAGE_KEY = 'sitasia.word.serverUrl';
const API_KEY_STORAGE_KEY = 'sitasia.word.apiKey';
const WORKSPACE_STORAGE_KEY = 'sitasia.word.workspaceId';
const STYLE_STORAGE_KEY = 'sitasia.word.style';
const CITED_PROP_KEY = 'SitasiaCitedIds';
const DEFAULT_BRIDGE_URL = 'http://127.0.0.1:23119';

function detectDefaults() {
  const loc = typeof window !== 'undefined' ? window.location : null;
  const isHosted =
    Boolean(loc) &&
    typeof loc.pathname === 'string' &&
    loc.pathname.startsWith('/word-addin');
  const host = loc && typeof loc.hostname === 'string' ? loc.hostname : '';
  const isLoopback = host === '127.0.0.1' || host === 'localhost' || host === '::1';

  if (isHosted && !isLoopback) {
    return {
      mode: 'server',
      bridgeUrl: DEFAULT_BRIDGE_URL,
      serverUrl: loc.origin
    };
  }
  if (isHosted && isLoopback) {
    return {
      mode: 'desktop',
      bridgeUrl: loc.origin,
      serverUrl: ''
    };
  }
  return {
    mode: 'desktop',
    bridgeUrl: DEFAULT_BRIDGE_URL,
    serverUrl: ''
  };
}

const defaults = detectDefaults();

const state = {
  mode: defaults.mode,
  bridgeUrl: defaults.bridgeUrl,
  serverUrl: defaults.serverUrl,
  apiKey: '',
  workspaceId: '',
  workspaces: [],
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

function getRoamingSettings() {
  if (
    typeof globalThis.Office !== 'undefined' &&
    globalThis.Office.context &&
    globalThis.Office.context.roamingSettings
  ) {
    return globalThis.Office.context.roamingSettings;
  }
  return null;
}

function readPref(key) {
  try {
    const roaming = getRoamingSettings();
    if (roaming) {
      const value = roaming.get(key);
      if (typeof value === 'string' && value.length > 0) return value;
    }
  } catch {
    // fallback to localStorage
  }
  try {
    const value = localStorage.getItem(key);
    if (typeof value === 'string' && value.length > 0) return value;
  } catch {
    // ignore storage errors in restricted hosts
  }
  return null;
}

function writePref(key, value) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // ignore
  }
  try {
    const roaming = getRoamingSettings();
    if (roaming) {
      roaming.set(key, value);
      if (typeof roaming.saveAsync === 'function') {
        roaming.saveAsync(() => {});
      }
    }
  } catch {
    // ignore
  }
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

function syncSettingsVisibility() {
  const isServer = els.modeSelect.value === 'server';
  els.desktopSettings.classList.toggle('hidden', isServer);
  els.serverSettings.classList.toggle('hidden', !isServer);
}

function renderWorkspaceSelect() {
  els.workspaceSelect.innerHTML = '';
  if (state.workspaces.length === 0) {
    const opt = document.createElement('option');
    opt.value = '';
    opt.textContent = 'Connect to load workspaces…';
    els.workspaceSelect.appendChild(opt);
    return;
  }
  for (const ws of state.workspaces) {
    const opt = document.createElement('option');
    opt.value = ws.id;
    opt.textContent = ws.name;
    els.workspaceSelect.appendChild(opt);
  }
  if (state.workspaces.some((w) => w.id === state.workspaceId)) {
    els.workspaceSelect.value = state.workspaceId;
  } else {
    state.workspaceId = state.workspaces[0].id;
    els.workspaceSelect.value = state.workspaceId;
    writePref(WORKSPACE_STORAGE_KEY, state.workspaceId);
  }
}

async function apiFetch(baseUrl, path, options = {}, apiKey = '') {
  const base = baseUrl.replace(/\/+$/, '');
  const headers = {
    Accept: 'application/json',
    ...(options.body ? { 'Content-Type': 'application/json' } : {}),
    ...(apiKey ? { 'X-API-Key': apiKey } : {}),
    ...(options.headers || {})
  };
  const res = await fetch(`${base}${path}`, {
    ...options,
    headers
  });
  if (!res.ok) {
    const body = await res.text().catch(() => '');
    throw new Error(body || `Endpoint returned HTTP ${res.status}`);
  }
  return res.json();
}

function activeBaseUrl() {
  return state.mode === 'server'
    ? state.serverUrl.trim() || defaults.serverUrl || ''
    : state.bridgeUrl.trim() || DEFAULT_BRIDGE_URL;
}

function bridgeFetch(path, options = {}) {
  return apiFetch(activeBaseUrl(), path, options);
}

function serverFetch(path, options = {}) {
  const base = activeBaseUrl();
  if (!base) {
    throw new Error('Set your Sitasia Server URL in Settings.');
  }
  return apiFetch(base, path, options, state.apiKey);
}

async function loadSavedPrefs() {
  const savedMode = readPref(MODE_STORAGE_KEY);
  if (savedMode === 'desktop' || savedMode === 'server') {
    state.mode = savedMode;
  }
  const savedBridge = readPref(BRIDGE_STORAGE_KEY);
  if (savedBridge) state.bridgeUrl = savedBridge;
  const savedServer = readPref(SERVER_STORAGE_KEY);
  if (savedServer) state.serverUrl = savedServer;
  const savedApiKey = readPref(API_KEY_STORAGE_KEY);
  if (savedApiKey) state.apiKey = savedApiKey;
  const savedWorkspace = readPref(WORKSPACE_STORAGE_KEY);
  if (savedWorkspace) state.workspaceId = savedWorkspace;
  const savedStyle = readPref(STYLE_STORAGE_KEY);
  if (savedStyle) state.style = savedStyle;

  els.modeSelect.value = state.mode;
  els.bridgeUrlInput.value = state.bridgeUrl;
  els.serverUrlInput.value = state.serverUrl;
  els.serverApiKeyInput.value = state.apiKey;
  els.styleSelect.value = state.style;
  syncSettingsVisibility();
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

function renderStylesDropdown(styles) {
  if (!Array.isArray(styles) || styles.length === 0) return;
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
  setFeedback('');
  if (state.mode === 'server') {
    setStatus('Connecting to Server…', false);
    try {
      const health = await apiFetch(activeBaseUrl(), '/api/v1/health');
      if (!state.apiKey.trim()) {
        setStatus('API key required', false);
        els.settingsPanel.classList.remove('hidden');
        setFeedback(
          'Create an API key in Sitasia Settings → API Keys and paste it above.',
          true
        );
        return;
      }
      const workspaces = await serverFetch('/api/v1/workspaces');
      state.workspaces = Array.isArray(workspaces) ? workspaces : [];
      renderWorkspaceSelect();
      if (!state.workspaceId) {
        setStatus('No workspace found', false);
        setFeedback('No accessible workspace was returned for this API key.', true);
        return;
      }
      setStatus(`Server (v${health.version || 'web'})`, true);
      const styles = await serverFetch(
        `/api/v1/citations/styles?workspace_id=${encodeURIComponent(state.workspaceId)}`
      ).catch(() => []);
      renderStylesDropdown(styles);
      await runSearch('');
    } catch (err) {
      setStatus('Server unreachable', false);
      setFeedback(
        err instanceof Error
          ? `Could not connect to Sitasia Server (${err.message}).`
          : 'Could not connect to Sitasia Server.',
        true
      );
    }
    return;
  }

  setStatus('Connecting to Desktop…', false);
  try {
    const ping = await bridgeFetch('/ping');
    setStatus(`Desktop (v${ping.version || 'local'})`, true);
    const styles = await bridgeFetch('/cite/styles').catch(() => []);
    renderStylesDropdown(styles);
    await runSearch('');
  } catch (err) {
    setStatus('Desktop bridge offline', false);
    setFeedback(
      err instanceof Error
        ? `Open Sitasia Desktop or switch to Self-Hosted Server mode in Settings (${err.message}).`
        : 'Open Sitasia Desktop or switch to Self-Hosted Server mode in Settings.',
      true
    );
  }
}

async function runSearch(query) {
  setFeedback('');
  try {
    const params = new URLSearchParams({ q: query.trim(), limit: '25' });
    let data;
    if (state.mode === 'server') {
      if (!state.workspaceId) {
        setFeedback('Connect to a Sitasia Server workspace first.', true);
        return;
      }
      data = await serverFetch(
        `/api/v1/workspaces/${encodeURIComponent(state.workspaceId)}/search?${params.toString()}`
      );
    } else {
      data = await bridgeFetch(`/cite/search?${params.toString()}`);
    }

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

async function formatCitationRequest(itemIds, mode) {
  const payload = {
    item_ids: itemIds,
    style: state.style,
    mode,
    format: 'plain'
  };
  if (state.mode === 'server') {
    return serverFetch('/api/v1/citations/format', {
      method: 'POST',
      body: JSON.stringify({
        workspace_id: state.workspaceId || undefined,
        ...payload
      })
    });
  }
  return bridgeFetch('/cite/format', {
    method: 'POST',
    body: JSON.stringify(payload)
  });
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
    const formatted = await formatCitationRequest([state.selectedId], 'in-text');
    const inText =
      (Array.isArray(formatted.in_text) && formatted.in_text[0]) ||
      (Array.isArray(formatted.bibliography) && formatted.bibliography[0]) ||
      '';
    if (!inText) {
      setFeedback('Empty citation returned from Sitasia.', true);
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
    const formatted = await formatCitationRequest(state.citedIds, 'bibliography');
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
  els.modeSelect = getEl('mode-select');
  els.desktopSettings = getEl('desktop-settings');
  els.serverSettings = getEl('server-settings');
  els.bridgeUrlInput = getEl('bridge-url-input');
  els.serverUrlInput = getEl('server-url-input');
  els.serverApiKeyInput = getEl('server-api-key-input');
  els.workspaceSelect = getEl('workspace-select');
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

  els.modeSelect.onchange = () => {
    syncSettingsVisibility();
  };

  els.workspaceSelect.onchange = () => {
    state.workspaceId = els.workspaceSelect.value;
    writePref(WORKSPACE_STORAGE_KEY, state.workspaceId);
  };

  els.saveBridgeUrl.onclick = async () => {
    state.mode = els.modeSelect.value === 'server' ? 'server' : 'desktop';
    state.bridgeUrl = els.bridgeUrlInput.value.trim() || DEFAULT_BRIDGE_URL;
    state.serverUrl = els.serverUrlInput.value.trim() || defaults.serverUrl;
    state.apiKey = els.serverApiKeyInput.value.trim();
    state.workspaceId = els.workspaceSelect.value || state.workspaceId;

    writePref(MODE_STORAGE_KEY, state.mode);
    writePref(BRIDGE_STORAGE_KEY, state.bridgeUrl);
    writePref(SERVER_STORAGE_KEY, state.serverUrl);
    writePref(API_KEY_STORAGE_KEY, state.apiKey);
    if (state.workspaceId) {
      writePref(WORKSPACE_STORAGE_KEY, state.workspaceId);
    }

    els.settingsPanel.classList.add('hidden');
    await connectAndLoadStyles();
  };

  els.styleSelect.onchange = () => {
    state.style = els.styleSelect.value;
    writePref(STYLE_STORAGE_KEY, state.style);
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
