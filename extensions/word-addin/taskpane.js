const MODE_STORAGE_KEY = 'sitasia.word.mode';
const BRIDGE_STORAGE_KEY = 'sitasia.word.bridgeUrl';
const SERVER_STORAGE_KEY = 'sitasia.word.serverUrl';
const API_KEY_STORAGE_KEY = 'sitasia.word.apiKey';
const WORKSPACE_STORAGE_KEY = 'sitasia.word.workspaceId';
const COLLECTION_STORAGE_KEY = 'sitasia.word.collectionId';
const STYLE_STORAGE_KEY = 'sitasia.word.style';
const LOCALE_STORAGE_KEY = 'sitasia.word.locale';
const BIB_HEADING_STORAGE_KEY = 'sitasia.word.bibHeading';
const AUTO_UPDATE_STORAGE_KEY = 'sitasia.word.autoUpdate';
const CITED_PROP_KEY = 'SitasiaCitedIds';
const CITATION_STATE_PROP_KEY = 'SitasiaCitationState';
const BIB_CONTROL_TAG = 'sitasia-bibliography';
const CITE_TAG_PREFIX = 'sitasia-cite:';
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
  collectionId: '',
  workspaces: [],
  collections: [],
  styles: [],
  style: 'apa',
  styleFilter: '',
  locale: '',
  bibHeading: 'References',
  autoUpdateCites: true,
  results: [],
  selectedIds: [],
  selectedMeta: new Map(),
  clusters: [],
  citedIds: [],
  citedItems: new Map(),
  activeClusterId: null,
  activeClusterLabel: '',
  selectionFromWordClick: false,
  forceNewCitation: false,
  selectionTimer: null,
  connected: false,
  loadingResults: false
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

function makeClusterId() {
  return `c${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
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

function setStatus(label, statusKind) {
  state.connected = statusKind === 'online';
  els.statusText.textContent = label;
  els.status.classList.toggle('status-online', statusKind === 'online');
  els.status.classList.toggle('status-offline', statusKind === 'offline');
  els.status.classList.toggle('status-checking', statusKind === 'checking');
}

function setButtonLoading(btn, loading, loadingLabel) {
  if (!btn) return;
  if (loading) {
    if (!btn.dataset.origLabel) {
      btn.dataset.origLabel = btn.textContent.trim();
    }
    btn.disabled = true;
    btn.innerHTML = '';
    const spinner = document.createElement('span');
    spinner.className = 'btn-spinner';
    spinner.setAttribute('aria-hidden', 'true');
    const txt = document.createElement('span');
    txt.textContent = loadingLabel || btn.dataset.origLabel;
    btn.appendChild(spinner);
    btn.appendChild(txt);
  } else {
    if (btn.dataset.origLabel) {
      btn.textContent = btn.dataset.origLabel;
      delete btn.dataset.origLabel;
    }
    btn.disabled = false;
  }
}

function switchTab(tab) {
  const isRefs = tab === 'refs';
  els.tabBtnRefs.classList.toggle('active', isRefs);
  els.tabBtnRefs.setAttribute('aria-selected', String(isRefs));
  els.tabRefs.classList.toggle('hidden', !isRefs);

  els.tabBtnCiteSettings.classList.toggle('active', !isRefs);
  els.tabBtnCiteSettings.setAttribute('aria-selected', String(!isRefs));
  els.tabCiteSettings.classList.toggle('hidden', isRefs);
}

function syncSettingsVisibility() {
  const isServer = els.modeSelect.value === 'server';
  els.desktopSettings.classList.toggle('hidden', isServer);
  els.serverSettings.classList.toggle('hidden', !isServer);
}

function activeBaseUrl() {
  return state.mode === 'server'
    ? state.serverUrl.trim() || defaults.serverUrl || ''
    : state.bridgeUrl.trim() || DEFAULT_BRIDGE_URL;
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

function activeFetch(path, options = {}) {
  const base = activeBaseUrl();
  if (!base) {
    throw new Error('Set your Sitasia Server URL in Connection settings.');
  }
  return apiFetch(base, path, options, state.mode === 'server' ? state.apiKey : '');
}

function buildFlattenedCollections(collections) {
  const byParent = new Map();
  for (const col of collections) {
    const pid = col.parent_id || '';
    if (!byParent.has(pid)) byParent.set(pid, []);
    byParent.get(pid).push(col);
  }
  const out = [];
  function walk(parentId, depth) {
    const children = (byParent.get(parentId) || []).sort((a, b) =>
      (a.name || '').localeCompare(b.name || '')
    );
    for (const c of children) {
      out.push({ ...c, depth });
      walk(c.id, depth + 1);
    }
  }
  walk('', 0);
  // Append any orphans whose parent wasn't returned
  const seen = new Set(out.map((c) => c.id));
  for (const col of collections) {
    if (!seen.has(col.id)) out.push({ ...col, depth: 0 });
  }
  return out;
}

function renderWorkspaceSelect() {
  els.scopeWorkspaceSelect.innerHTML = '';
  if (state.workspaces.length === 0) {
    const opt = document.createElement('option');
    opt.value = '';
    opt.textContent = 'All References';
    els.scopeWorkspaceSelect.appendChild(opt);
    return;
  }

  for (const ws of state.workspaces) {
    const opt = document.createElement('option');
    opt.value = ws.id;
    const prefix = ws.type === 'group' ? '[Group] ' : '';
    opt.textContent = `${prefix}${ws.name || 'All References'}`;
    els.scopeWorkspaceSelect.appendChild(opt);
  }

  if (state.workspaces.some((w) => w.id === state.workspaceId)) {
    els.scopeWorkspaceSelect.value = state.workspaceId;
  } else {
    state.workspaceId = state.workspaces[0].id;
    els.scopeWorkspaceSelect.value = state.workspaceId;
    writePref(WORKSPACE_STORAGE_KEY, state.workspaceId);
  }
}

function renderCollectionSelect() {
  els.scopeCollectionSelect.innerHTML = '';
  const allOpt = document.createElement('option');
  allOpt.value = '';
  allOpt.textContent = 'All Collections';
  els.scopeCollectionSelect.appendChild(allOpt);

  const flat = buildFlattenedCollections(state.collections);
  for (const col of flat) {
    const opt = document.createElement('option');
    opt.value = col.id;
    const indent = col.depth > 0 ? `${'  '.repeat(col.depth)}↳ ` : '';
    opt.textContent = `${indent}${col.name}`;
    els.scopeCollectionSelect.appendChild(opt);
  }

  if (state.collectionId && state.collections.some((c) => c.id === state.collectionId)) {
    els.scopeCollectionSelect.value = state.collectionId;
  } else {
    state.collectionId = '';
    els.scopeCollectionSelect.value = '';
  }
}

function updateActiveStyleBadge() {
  const found = state.styles.find((s) => s.id === state.style);
  els.activeStyleBadge.textContent = found ? found.name : state.style;
}

function renderStylesDropdown() {
  const all = state.styles;
  const q = state.styleFilter.trim().toLowerCase();
  const filtered = q
    ? all.filter(
        (s) =>
          (s.name || '').toLowerCase().includes(q) ||
          (s.id || '').toLowerCase().includes(q)
      )
    : all;

  els.stylesCount.textContent = q
    ? `${filtered.length} / ${all.length} styles`
    : `${all.length} styles`;

  els.styleSelect.innerHTML = '';
  if (filtered.length === 0) {
    const opt = document.createElement('option');
    opt.value = '';
    opt.disabled = true;
    opt.textContent = 'No matching styles';
    els.styleSelect.appendChild(opt);
    return;
  }
  for (const s of filtered) {
    const opt = document.createElement('option');
    opt.value = s.id;
    opt.textContent = s.custom ? `${s.name} (Custom CSL)` : s.name;
    els.styleSelect.appendChild(opt);
  }
  if (filtered.some((s) => s.id === state.style)) {
    els.styleSelect.value = state.style;
  }
  updateActiveStyleBadge();
}

function renderLoadingSkeletons(count = 5) {
  els.resultsList.innerHTML = '';
  for (let i = 0; i < count; i += 1) {
    const li = document.createElement('li');
    li.className = 'skeleton-item';
    li.setAttribute('aria-hidden', 'true');
    const l1 = document.createElement('div');
    l1.className = 'skeleton-line skeleton-w-85';
    const l2 = document.createElement('div');
    l2.className = 'skeleton-line skeleton-w-55';
    li.appendChild(l1);
    li.appendChild(l2);
    els.resultsList.appendChild(li);
  }
}

function syncInsertButtonState() {
  const count = state.selectedIds.length;
  const editing = Boolean(state.activeClusterId && !state.forceNewCitation);
  els.insertCitationBtn.disabled = count === 0;
  if (editing) {
    els.insertCitationBtn.textContent =
      count > 1 ? `Update Citation (${count} papers)` : count === 1 ? 'Update Citation (1 paper)' : 'Update Citation';
  } else {
    els.insertCitationBtn.textContent =
      count > 1 ? `Insert Citation (${count} papers)` : count === 1 ? 'Insert Citation (1 paper)' : 'Insert Citation';
  }
}

function renderActiveCiteBanner() {
  if (!els.activeCiteBanner || !els.activeCiteLabel) return;
  const editing = Boolean(state.activeClusterId && !state.forceNewCitation);
  els.activeCiteBanner.classList.toggle('hidden', !editing);
  els.activeCiteLabel.textContent = state.activeClusterLabel || '#';
}

function openConfirmModal({ title, message, confirmLabel = 'Remove' }) {
  if (!els.confirmModal) {
    return Promise.resolve(true);
  }
  els.confirmModalTitle.textContent = title;
  els.confirmModalMessage.textContent = message;
  els.confirmOkBtn.textContent = confirmLabel;
  els.confirmModal.classList.remove('hidden');

  return new Promise((resolve) => {
    const finish = (accepted) => {
      els.confirmModal.classList.add('hidden');
      els.confirmOkBtn.onclick = null;
      els.confirmCancelBtn.onclick = null;
      resolve(accepted);
    };
    els.confirmOkBtn.onclick = () => finish(true);
    els.confirmCancelBtn.onclick = () => finish(false);
  });
}

function toggleSelectItem(item) {
  const id = item.id;
  if (!id) return;
  const idx = state.selectedIds.indexOf(id);
  if (idx >= 0) {
    state.selectedIds = state.selectedIds.filter((x) => x !== id);
  } else {
    state.selectedIds = [...state.selectedIds, id];
    if (!state.selectedMeta.has(id)) {
      state.selectedMeta.set(id, { locator: '', prefix: '', suppress_author: false });
    }
    state.citedItems.set(id, item);
  }
  renderResults();
  renderSelectedTray();
  syncInsertButtonState();
}

function renderSelectedTray() {
  const count = state.selectedIds.length;
  els.selectedCount.textContent = String(count);
  els.selectedTray.classList.toggle('hidden', count === 0);
  els.selectedList.innerHTML = '';

  for (const id of state.selectedIds) {
    const item = state.citedItems.get(id);
    const meta = state.selectedMeta.get(id) || {
      locator: '',
      prefix: '',
      suppress_author: false
    };
    const li = document.createElement('li');
    li.className = 'staged-item';

    const head = document.createElement('div');
    head.className = 'staged-head';
    const title = document.createElement('span');
    title.className = 'item-title';
    title.textContent = item ? item.title : id;
    const removeBtn = document.createElement('button');
    removeBtn.type = 'button';
    removeBtn.className = 'staged-remove';
    removeBtn.setAttribute('aria-label', 'Remove from selection');
    removeBtn.textContent = '×';
    removeBtn.onclick = () => {
      state.selectedIds = state.selectedIds.filter((x) => x !== id);
      renderResults();
      renderSelectedTray();
      syncInsertButtonState();
    };
    head.appendChild(title);
    head.appendChild(removeBtn);

    const opts = document.createElement('div');
    opts.className = 'staged-opts';

    const pageInput = document.createElement('input');
    pageInput.type = 'text';
    pageInput.placeholder = 'Page (e.g. 42)';
    pageInput.value = meta.locator || '';
    pageInput.oninput = () => {
      const current = state.selectedMeta.get(id) || {};
      state.selectedMeta.set(id, { ...current, locator: pageInput.value });
    };

    const prefixInput = document.createElement('input');
    prefixInput.type = 'text';
    prefixInput.placeholder = 'Prefix (e.g. see)';
    prefixInput.value = meta.prefix || '';
    prefixInput.oninput = () => {
      const current = state.selectedMeta.get(id) || {};
      state.selectedMeta.set(id, { ...current, prefix: prefixInput.value });
    };

    opts.appendChild(pageInput);
    opts.appendChild(prefixInput);

    const suppressLabel = document.createElement('label');
    suppressLabel.className = 'checkbox-row';
    const suppressCheck = document.createElement('input');
    suppressCheck.type = 'checkbox';
    suppressCheck.checked = Boolean(meta.suppress_author);
    suppressCheck.onchange = () => {
      const current = state.selectedMeta.get(id) || {};
      state.selectedMeta.set(id, { ...current, suppress_author: suppressCheck.checked });
    };
    const suppressSpan = document.createElement('span');
    suppressSpan.textContent = 'Suppress author';
    suppressLabel.appendChild(suppressCheck);
    suppressLabel.appendChild(suppressSpan);

    li.appendChild(head);
    li.appendChild(opts);
    li.appendChild(suppressLabel);
    els.selectedList.appendChild(li);
  }
}

function renderResults() {
  els.resultsCount.textContent = String(state.results.length);
  els.resultsList.innerHTML = '';
  if (state.results.length === 0) {
    const li = document.createElement('li');
    li.className = 'empty';
    li.textContent = 'No matching references found.';
    els.resultsList.appendChild(li);
    syncInsertButtonState();
    return;
  }

  const selectedSet = new Set(state.selectedIds);
  const citedIndexById = new Map(state.citedIds.map((id, idx) => [id, idx + 1]));
  for (const hit of state.results) {
    const item = hit.item || hit;
    const isChecked = selectedSet.has(item.id);
    const citedNum = citedIndexById.get(item.id);

    const li = document.createElement('li');
    li.dataset.itemId = item.id || '';
    const label = document.createElement('label');
    label.className = `item item-row${isChecked ? ' selected' : ''}`;

    const checkbox = document.createElement('input');
    checkbox.type = 'checkbox';
    checkbox.className = 'item-check';
    checkbox.checked = isChecked;
    checkbox.onchange = () => {
      state.selectionFromWordClick = false;
      toggleSelectItem(item);
    };

    const body = document.createElement('div');
    body.className = 'item-body';

    const headRow = document.createElement('div');
    headRow.className = 'item-head-row';

    const title = document.createElement('span');
    title.className = 'item-title';
    title.textContent = item.title || 'Untitled';

    const statusBadge = document.createElement('span');
    if (citedNum != null) {
      statusBadge.className = 'cite-status-badge is-cited';
      statusBadge.textContent = `Cited #${citedNum}`;
    } else {
      statusBadge.className = 'cite-status-badge is-uncited';
      statusBadge.textContent = 'Uncited';
    }

    headRow.appendChild(title);
    headRow.appendChild(statusBadge);

    const meta = document.createElement('span');
    meta.className = 'item-meta';
    const year = item.year ? ` (${item.year})` : '';
    const venue = item.venue ? ` · ${item.venue}` : '';
    meta.textContent = `${formatAuthors(item.authors)}${year}${venue}`;

    body.appendChild(headRow);
    body.appendChild(meta);
    label.appendChild(checkbox);
    label.appendChild(body);
    li.appendChild(label);
    els.resultsList.appendChild(li);
  }

  syncInsertButtonState();
}

function rebuildCitedIdsFromClusters() {
  const unique = [];
  for (const cluster of state.clusters) {
    for (const entry of cluster.items || []) {
      if (entry.item_id && !unique.includes(entry.item_id)) {
        unique.push(entry.item_id);
      }
    }
  }
  state.citedIds = unique;
}

function renderCited() {
  rebuildCitedIdsFromClusters();
  els.citedCount.textContent = String(state.citedIds.length);
  els.insertBibBtn.disabled = state.citedIds.length === 0;
  els.refreshCitesBtn.disabled = state.clusters.length === 0;
  els.citedList.innerHTML = '';

  if (state.citedIds.length === 0) {
    const li = document.createElement('li');
    li.className = 'empty';
    li.textContent = 'No citations inserted yet.';
    els.citedList.appendChild(li);
    return;
  }

  state.citedIds.forEach((id, idx) => {
    const cached = state.citedItems.get(id);
    const li = document.createElement('li');
    li.className = 'item cited-row cited-row-clickable';

    const body = document.createElement('div');
    body.className = 'item-body';
    body.title = 'Click to check/uncheck this reference for citation';
    body.onclick = () => {
      state.selectionFromWordClick = false;
      toggleSelectItem(cached || { id, title: id, authors: [] });
    };
    const title = document.createElement('span');
    title.className = 'item-title';
    const badge = document.createElement('span');
    badge.className = 'cluster-badge';
    badge.textContent = `#${idx + 1}`;
    title.appendChild(badge);
    title.appendChild(document.createTextNode(cached ? cached.title : id));
    const meta = document.createElement('span');
    meta.className = 'item-meta';
    meta.textContent = cached
      ? `${formatAuthors(cached.authors)}${cached.year ? ` (${cached.year})` : ''}`
      : 'Stored in document';
    body.appendChild(title);
    body.appendChild(meta);

    const removeBtn = document.createElement('button');
    removeBtn.type = 'button';
    removeBtn.className = 'cited-remove';
    removeBtn.title = 'Remove this reference and update document citations';
    removeBtn.setAttribute('aria-label', `Remove ${cached ? cached.title : id}`);
    removeBtn.textContent = '×';
    removeBtn.onclick = (event) => {
      event.stopPropagation();
      void handleRemoveCitedItem(id);
    };

    li.appendChild(body);
    li.appendChild(removeBtn);
    els.citedList.appendChild(li);
  });

  if (state.results.length > 0 && !state.loadingResults) {
    renderResults();
  }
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
  const savedCollection = readPref(COLLECTION_STORAGE_KEY);
  if (savedCollection) state.collectionId = savedCollection;
  const savedStyle = readPref(STYLE_STORAGE_KEY);
  if (savedStyle) state.style = savedStyle;
  const savedLocale = readPref(LOCALE_STORAGE_KEY);
  if (savedLocale !== null) state.locale = savedLocale;
  const savedHeading = readPref(BIB_HEADING_STORAGE_KEY);
  if (savedHeading) state.bibHeading = savedHeading;
  const savedAutoUpdate = readPref(AUTO_UPDATE_STORAGE_KEY);
  if (savedAutoUpdate === '0') state.autoUpdateCites = false;

  els.modeSelect.value = state.mode;
  els.bridgeUrlInput.value = state.bridgeUrl;
  els.serverUrlInput.value = state.serverUrl;
  els.serverApiKeyInput.value = state.apiKey;
  els.localeSelect.value = state.locale;
  els.bibHeadingInput.value = state.bibHeading;
  els.autoUpdateCites.checked = state.autoUpdateCites;
  syncSettingsVisibility();
}

function getDocumentSettings() {
  if (
    typeof globalThis.Office !== 'undefined' &&
    globalThis.Office.context &&
    globalThis.Office.context.document &&
    globalThis.Office.context.document.settings
  ) {
    return globalThis.Office.context.document.settings;
  }
  return null;
}

function saveDocumentSettingsAsync(settings) {
  return new Promise((resolve) => {
    if (!settings || typeof settings.saveAsync !== 'function') {
      resolve(false);
      return;
    }
    try {
      settings.saveAsync(() => resolve(true));
    } catch {
      resolve(false);
    }
  });
}

function applyCitationControlBox(cc) {
  if (!cc) return;
  cc.title = 'Sitasia Citation';
  try {
    if (
      typeof globalThis.Word !== 'undefined' &&
      typeof globalThis.Word.ContentControlAppearance !== 'undefined' &&
      globalThis.Word.ContentControlAppearance.boundingBox
    ) {
      cc.appearance = globalThis.Word.ContentControlAppearance.boundingBox;
    } else {
      cc.appearance = 'BoundingBox';
    }
    cc.color = '#0E5A5F';
  } catch {
    // Older Word builds may ignore appearance/color assignment.
  }
}

async function loadCitationStateFromDocument() {
  const settings = getDocumentSettings();
  if (settings && typeof settings.get === 'function') {
    try {
      const raw = settings.get(CITATION_STATE_PROP_KEY);
      if (typeof raw === 'string' && raw.length > 0) {
        const parsed = JSON.parse(raw);
        if (parsed && Array.isArray(parsed.clusters)) {
          state.clusters = parsed.clusters;
          if (typeof parsed.style === 'string' && parsed.style) state.style = parsed.style;
          if (typeof parsed.locale === 'string') {
            state.locale = parsed.locale;
            els.localeSelect.value = state.locale;
          }
          return;
        }
      }
      const legacyIdsRaw = settings.get(CITED_PROP_KEY);
      if (typeof legacyIdsRaw === 'string' && legacyIdsRaw.length > 0) {
        const ids = JSON.parse(legacyIdsRaw);
        if (Array.isArray(ids)) {
          state.clusters = ids
            .filter((id) => typeof id === 'string')
            .map((id) => ({
              id: makeClusterId(),
              items: [{ item_id: id, locator: '', prefix: '', suppress_author: false }]
            }));
          return;
        }
      }
    } catch {
      // Fallback to legacy customProperties below
    }
  }

  if (!inWordHost()) return;
  try {
    await globalThis.Word.run(async (context) => {
      const props = context.document.properties.customProperties;
      const stateProp = props.getItemOrNullObject(CITATION_STATE_PROP_KEY);
      const legacyProp = props.getItemOrNullObject(CITED_PROP_KEY);
      stateProp.load('value');
      legacyProp.load('value');
      await context.sync();

      if (!stateProp.isNullObject && typeof stateProp.value === 'string') {
        const parsed = JSON.parse(stateProp.value);
        if (parsed && Array.isArray(parsed.clusters)) {
          state.clusters = parsed.clusters;
          if (typeof parsed.style === 'string' && parsed.style) state.style = parsed.style;
          if (typeof parsed.locale === 'string') state.locale = parsed.locale;
          els.localeSelect.value = state.locale;
          return;
        }
      }
      if (!legacyProp.isNullObject && typeof legacyProp.value === 'string') {
        const ids = JSON.parse(legacyProp.value);
        if (Array.isArray(ids)) {
          state.clusters = ids
            .filter((id) => typeof id === 'string')
            .map((id) => ({
              id: makeClusterId(),
              items: [{ item_id: id, locator: '', prefix: '', suppress_author: false }]
            }));
        }
      }
    });
  } catch {
    // ignore when document property API is unavailable
  }
}

async function persistCitationStateToDocument() {
  rebuildCitedIdsFromClusters();
  const payload = JSON.stringify({
    style: state.style,
    locale: state.locale,
    clusters: state.clusters
  });
  const citedPayload = JSON.stringify(state.citedIds);

  // Primary: Office.context.document.settings (no 255-char OOXML customProperty limit)
  const settings = getDocumentSettings();
  if (settings && typeof settings.set === 'function') {
    try {
      settings.set(CITATION_STATE_PROP_KEY, payload);
      settings.set(CITED_PROP_KEY, citedPayload);
      await saveDocumentSettingsAsync(settings);
    } catch {
      // continue to best-effort legacy mirror when short enough
    }
  }

  // Secondary legacy mirror only when <= 240 chars (Word customProperties cap is 255)
  if (!inWordHost()) return;
  if (payload.length <= 240 && citedPayload.length <= 240) {
    try {
      await globalThis.Word.run(async (context) => {
        const props = context.document.properties.customProperties;
        props.add(CITATION_STATE_PROP_KEY, payload);
        props.add(CITED_PROP_KEY, citedPayload);
        await context.sync();
      });
    } catch {
      // Never fail citation flow if legacy customProperties is restricted
    }
  }
}

async function loadCollectionsForWorkspace(wid) {
  els.collectionSpinner.classList.remove('hidden');
  try {
    if (!wid) {
      state.collections = [];
      renderCollectionSelect();
      return;
    }
    const cols =
      state.mode === 'server'
        ? await activeFetch(`/api/v1/workspaces/${encodeURIComponent(wid)}/collections`)
        : await activeFetch(`/collections?workspace_id=${encodeURIComponent(wid)}`);
    state.collections = Array.isArray(cols) ? cols : [];
    renderCollectionSelect();
  } catch {
    state.collections = [];
    renderCollectionSelect();
  } finally {
    els.collectionSpinner.classList.add('hidden');
  }
}

const RELOADED_VERSION_SESSION_KEY = 'sitasia.word.reloadedFor';

function normalizeCleanVersion(raw) {
  return String(raw || '')
    .trim()
    .replace(/^[vV]/, '')
    .replace(/[^A-Za-z0-9._-]/g, '');
}

function checkTaskpaneVersionFreshness(remoteVersion) {
  if (typeof document === 'undefined' || typeof window === 'undefined') return false;
  const meta = document.querySelector('meta[name="sitasia-version"]');
  const loaded = normalizeCleanVersion(meta ? meta.getAttribute('content') : '');
  const remote = normalizeCleanVersion(remoteVersion);
  if (!loaded || !remote || loaded === remote) return false;
  try {
    if (window.sessionStorage && window.sessionStorage.getItem(RELOADED_VERSION_SESSION_KEY) === remote) {
      return false;
    }
    if (window.sessionStorage) {
      window.sessionStorage.setItem(RELOADED_VERSION_SESSION_KEY, remote);
    }
  } catch {
    // proceed without sessionStorage guard only if unavailable? Skip reload to prevent loops.
    return false;
  }
  const url = new URL(window.location.href);
  url.searchParams.set('v', remote);
  window.location.replace(url.toString());
  return true;
}

async function connectAndLoadStyles() {
  setFeedback('');
  els.workspaceSpinner.classList.remove('hidden');
  if (state.mode === 'server') {
    setStatus('Connecting to Server…', 'checking');
    try {
      const health = await apiFetch(activeBaseUrl(), '/api/v1/health');
      if (health && health.version && checkTaskpaneVersionFreshness(health.version)) {
        return;
      }
      if (!state.apiKey.trim()) {
        setStatus('API key required', 'offline');
        els.settingsPanel.classList.remove('hidden');
        setFeedback(
          'Create an API key in Sitasia Settings → API Keys and paste it above.',
          true
        );
        return;
      }
      const workspaces = await activeFetch('/api/v1/workspaces');
      state.workspaces = Array.isArray(workspaces) ? workspaces : [];
      renderWorkspaceSelect();
      if (!state.workspaceId) {
        setStatus('No workspace found', 'offline');
        setFeedback('No accessible workspace was returned for this API key.', true);
        return;
      }
      setStatus(`Server (v${health.version || 'web'})`, 'online');
      const styles = await activeFetch(
        `/api/v1/citations/styles?workspace_id=${encodeURIComponent(state.workspaceId)}`
      ).catch(() => []);
      if (Array.isArray(styles) && styles.length > 0) {
        state.styles = styles;
        renderStylesDropdown();
      }
      await loadCollectionsForWorkspace(state.workspaceId);
      await runSearch(els.searchInput.value || '');
    } catch (err) {
      setStatus('Server unreachable', 'offline');
      setFeedback(
        err instanceof Error
          ? `Could not connect to Sitasia Server (${err.message}).`
          : 'Could not connect to Sitasia Server.',
        true
      );
      state.results = [];
      renderResults();
    } finally {
      els.workspaceSpinner.classList.add('hidden');
    }
    return;
  }

  setStatus('Connecting to Desktop…', 'checking');
  try {
    const ping = await activeFetch('/ping');
    if (ping && ping.version && checkTaskpaneVersionFreshness(ping.version)) {
      return;
    }
    setStatus(`Desktop (v${ping.version || 'local'})`, 'online');
    const workspaces = await activeFetch('/workspaces').catch(() => []);
    state.workspaces = Array.isArray(workspaces) ? workspaces : [];
    renderWorkspaceSelect();
    const styles = await activeFetch(
      state.workspaceId
        ? `/cite/styles?workspace_id=${encodeURIComponent(state.workspaceId)}`
        : '/cite/styles'
    ).catch(() => []);
    if (Array.isArray(styles) && styles.length > 0) {
      state.styles = styles;
      renderStylesDropdown();
    }
    await loadCollectionsForWorkspace(state.workspaceId);
    await runSearch(els.searchInput.value || '');
  } catch (err) {
    setStatus('Desktop bridge offline', 'offline');
    setFeedback(
      err instanceof Error
        ? `Open Sitasia Desktop or switch to Self-Hosted Server mode in Connection (${err.message}).`
        : 'Open Sitasia Desktop or switch to Self-Hosted Server mode in Connection.',
      true
    );
    state.results = [];
    renderResults();
  } finally {
    els.workspaceSpinner.classList.add('hidden');
  }
}

async function runSearch(query) {
  setFeedback('');
  state.loadingResults = true;
  setButtonLoading(els.searchSubmitBtn, true, 'Searching…');
  renderLoadingSkeletons(5);

  try {
    const trimmed = String(query || '').trim();
    const params = new URLSearchParams({ limit: '50' });
    if (state.collectionId) {
      params.set('collection_id', state.collectionId);
    }

    let data;
    if (state.mode === 'server') {
      if (!state.workspaceId) {
        setFeedback('Connect to a Sitasia Server workspace first.', true);
        state.results = [];
        return;
      }
      if (!trimmed) {
        params.set('is_trashed', 'false');
        data = await activeFetch(
          `/api/v1/workspaces/${encodeURIComponent(state.workspaceId)}/items?${params.toString()}`
        );
      } else {
        params.set('q', trimmed);
        data = await activeFetch(
          `/api/v1/workspaces/${encodeURIComponent(state.workspaceId)}/search?${params.toString()}`
        );
      }
    } else {
      if (state.workspaceId) params.set('workspace_id', state.workspaceId);
      params.set('q', trimmed);
      data = await activeFetch(`/cite/search?${params.toString()}`);
    }

    state.results = Array.isArray(data.hits) ? data.hits : Array.isArray(data) ? data : [];
    for (const hit of state.results) {
      const item = hit.item || hit;
      if (item && item.id) {
        state.citedItems.set(item.id, item);
      }
    }
  } catch (err) {
    setFeedback(err instanceof Error ? err.message : 'Search failed', true);
    state.results = [];
  } finally {
    state.loadingResults = false;
    setButtonLoading(els.searchSubmitBtn, false);
    renderResults();
    renderCited();
  }
}

async function formatClustersRequest(clusters, mode = null) {
  const payload = {
    clusters: clusters.map((c) =>
      c.items.map((entry) => ({
        item_id: entry.item_id,
        locator: entry.locator || undefined,
        prefix: entry.prefix || undefined,
        suppress_author: Boolean(entry.suppress_author)
      }))
    ),
    style: state.style,
    locale: state.locale || undefined,
    mode: mode || undefined,
    format: 'plain'
  };
  if (state.mode === 'server') {
    return activeFetch('/api/v1/citations/format', {
      method: 'POST',
      body: JSON.stringify({
        workspace_id: state.workspaceId || undefined,
        ...payload
      })
    });
  }
  return activeFetch('/cite/format', {
    method: 'POST',
    body: JSON.stringify({
      workspace_id: state.workspaceId || undefined,
      ...payload
    })
  });
}

function classifyCiteControlText(parentText, expectedText) {
  const raw = String(parentText || '');
  const trimmed = raw.trim();
  const expected = String(expectedText || '').trim();

  if (expected) {
    if (trimmed === expected) return 'clean_cite';
    // Tolerate deleting 1–2 trailing punctuation characters (e.g. `]` or `)`) with no prose added
    if (
      trimmed.length >= Math.max(1, expected.length - 2) &&
      expected.startsWith(trimmed)
    ) {
      return 'clean_cite';
    }
    return 'expanded_with_prose';
  }

  // Legacy clusters saved without `last_text`: treat only short pure citation tokens as clean
  const looksBracketed = /^[\[\(][^\]\)]{1,45}[\]\)]?$/.test(trimmed);
  if (trimmed.length <= 45 && looksBracketed && !/[\[\]\)]+\s+\S/.test(trimmed)) {
    return 'clean_cite';
  }
  return 'expanded_with_prose';
}

async function inspectActiveCiteControl() {
  if (!inWordHost()) {
    return { mode: 'none', clusterId: null, parentText: '', expectedText: '' };
  }
  try {
    let info = { mode: 'none', clusterId: null, parentText: '', expectedText: '' };
    await globalThis.Word.run(async (context) => {
      const sel = context.document.getSelection();
      const parent = sel.parentContentControlOrNullObject;
      parent.load('tag,text');
      await context.sync();
      if (
        !parent.isNullObject &&
        typeof parent.tag === 'string' &&
        parent.tag.startsWith(CITE_TAG_PREFIX)
      ) {
        const clusterId = parent.tag.slice(CITE_TAG_PREFIX.length);
        const cluster = state.clusters.find((c) => c.id === clusterId);
        const expectedText = cluster && cluster.last_text ? String(cluster.last_text).trim() : '';
        const parentText = String(parent.text || '');
        const mode = classifyCiteControlText(parentText, expectedText);
        info = { mode, clusterId, parentText, expectedText };
      }
    });
    return info;
  } catch {
    return { mode: 'none', clusterId: null, parentText: '', expectedText: '' };
  }
}

async function handleDocumentSelectionChanged() {
  if (!inWordHost()) return;
  const info = await inspectActiveCiteControl();
  if (info.mode === 'clean_cite' && info.clusterId) {
    const cluster = state.clusters.find((c) => c.id === info.clusterId);
    if (cluster) {
      state.activeClusterId = cluster.id;
      state.activeClusterLabel = info.expectedText || info.parentText.trim();
      state.selectionFromWordClick = true;
      state.forceNewCitation = false;
      state.selectedIds = (cluster.items || []).map((e) => e.item_id).filter(Boolean);
      for (const entry of cluster.items || []) {
        if (!entry.item_id) continue;
        state.selectedMeta.set(entry.item_id, {
          locator: entry.locator || '',
          prefix: entry.prefix || '',
          suppress_author: Boolean(entry.suppress_author)
        });
      }
      renderActiveCiteBanner();
      renderResults();
      renderSelectedTray();
      syncInsertButtonState();
      if (state.selectedIds.length > 0 && els.resultsList) {
        const firstId = state.selectedIds[0];
        const matchEl = Array.from(els.resultsList.children).find(
          (el) => el.dataset && el.dataset.itemId === firstId
        );
        if (matchEl && typeof matchEl.scrollIntoView === 'function') {
          matchEl.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
        }
      }
      return;
    }
  }

  const wasActive = Boolean(state.activeClusterId || state.selectionFromWordClick);
  state.activeClusterId = null;
  state.activeClusterLabel = '';
  state.forceNewCitation = false;
  if (state.selectionFromWordClick) {
    state.selectedIds = [];
    state.selectionFromWordClick = false;
  }
  if (wasActive) {
    renderActiveCiteBanner();
    renderResults();
    renderSelectedTray();
    syncInsertButtonState();
  }
}

function scheduleSelectionSync() {
  if (state.selectionTimer) {
    clearTimeout(state.selectionTimer);
  }
  state.selectionTimer = setTimeout(() => {
    state.selectionTimer = null;
    void handleDocumentSelectionChanged();
  }, 180);
}

async function syncClustersWithDocumentOrder(removedClusterIds = []) {
  if (!inWordHost()) return { clusters: state.clusters, removedCount: 0, duplicateBibsRemoved: 0 };
  let ordered = state.clusters;
  let removedCount = 0;
  let duplicateBibsRemoved = 0;

  await globalThis.Word.run(async (context) => {
    const controls = context.document.body.contentControls;
    controls.load('items/tag');
    await context.sync();

    const byId = new Map(state.clusters.map((c) => [c.id, c]));
    const seenClusterIds = new Set();
    const reordered = [];
    const removedSet = new Set(removedClusterIds);
    let bibSeen = false;

    for (const cc of controls.items) {
      const tag = cc.tag || '';
      if (tag === BIB_CONTROL_TAG) {
        if (bibSeen) {
          cc.delete(false);
          duplicateBibsRemoved += 1;
        } else {
          bibSeen = true;
        }
        continue;
      }
      if (!tag.startsWith(CITE_TAG_PREFIX)) continue;
      const cid = tag.slice(CITE_TAG_PREFIX.length);
      if (removedSet.has(cid)) {
        cc.delete(false);
        removedCount += 1;
        continue;
      }
      if (byId.has(cid) && !seenClusterIds.has(cid)) {
        seenClusterIds.add(cid);
        reordered.push(byId.get(cid));
      }
    }

    for (const c of state.clusters) {
      if (!seenClusterIds.has(c.id)) {
        removedCount += 1;
      }
    }
    ordered = reordered;
    await context.sync();
  });

  return { clusters: ordered, removedCount, duplicateBibsRemoved };
}

function moveCursorOutsideAfter(cc) {
  try {
    if (
      typeof cc.getRange === 'function' &&
      typeof globalThis.Word.RangeLocation !== 'undefined'
    ) {
      const afterRange = cc.getRange(globalThis.Word.RangeLocation.after);
      const spaceRange = afterRange.insertText(' ', globalThis.Word.InsertLocation.end);
      if (typeof globalThis.Word.SelectionMode !== 'undefined') {
        spaceRange.select(globalThis.Word.SelectionMode.end);
      } else {
        spaceRange.select('End');
      }
    }
  } catch {
    // Cursor movement is best-effort and must never fail citation insertion.
  }
}

async function syncWordDocumentControls(
  clusters,
  inTextList,
  bibEntries,
  newClusterId = null,
  updateClusterId = null,
  splitOptions = null
) {
  if (!inWordHost()) {
    const targetId = newClusterId || updateClusterId;
    const targetIdx = targetId
      ? clusters.findIndex((c) => c.id === targetId)
      : inTextList.length - 1;
    const text = inTextList[targetIdx] || inTextList[inTextList.length - 1] || '';
    if (text) {
      await navigator.clipboard.writeText(text);
    }
    return { insertedText: text, mode: 'clipboard' };
  }

  let insertedText = '';
  await globalThis.Word.run(async (context) => {
    const body = context.document.body;
    const controls = body.contentControls;
    controls.load('items/tag,items/text');
    await context.sync();

    const byTag = new Map();
    const extraBibControls = [];
    for (const cc of controls.items) {
      if (!cc.tag) continue;
      if (cc.tag === BIB_CONTROL_TAG) {
        if (byTag.has(BIB_CONTROL_TAG)) {
          extraBibControls.push(cc);
        } else {
          byTag.set(BIB_CONTROL_TAG, cc);
        }
      } else {
        byTag.set(cc.tag, cc);
      }
    }

    // Handle safe split when user deleted closing paren/bracket, typed prose, then inserted a new cite
    if (splitOptions && splitOptions.parentClusterId && newClusterId) {
      const parentTag = `${CITE_TAG_PREFIX}${splitOptions.parentClusterId}`;
      const parentCc = byTag.get(parentTag);
      const newIdx = clusters.findIndex((c) => c.id === newClusterId);
      const newText = newIdx >= 0 ? inTextList[newIdx] : '';

      if (parentCc && newText) {
        const expected = splitOptions.expectedText || '';
        const rawText = String(parentCc.text || '');
        let matchedPrefix = '';
        if (expected && rawText.startsWith(expected)) {
          matchedPrefix = expected;
        } else if (expected.length >= 2 && rawText.startsWith(expected.slice(0, -1))) {
          matchedPrefix = expected.slice(0, -1);
        } else if (expected.length >= 3 && rawText.startsWith(expected.slice(0, -2))) {
          matchedPrefix = expected.slice(0, -2);
        }

        if (matchedPrefix) {
          const trailing = rawText.slice(matchedPrefix.length);
          parentCc.insertText(expected, globalThis.Word.InsertLocation.replace);
          const afterRange =
            typeof parentCc.getRange === 'function' &&
            typeof globalThis.Word.RangeLocation !== 'undefined'
              ? parentCc.getRange(globalThis.Word.RangeLocation.after)
              : null;
          const anchor = afterRange
            ? afterRange.insertText(trailing || ' ', globalThis.Word.InsertLocation.end)
            : null;
          const newRange = anchor
            ? typeof globalThis.Word.RangeLocation !== 'undefined'
              ? anchor.getRange(globalThis.Word.RangeLocation.end)
              : anchor
            : context.document.getSelection();
          const newCc = newRange.insertContentControl();
          newCc.tag = `${CITE_TAG_PREFIX}${newClusterId}`;
          applyCitationControlBox(newCc);
          newCc.insertText(newText, globalThis.Word.InsertLocation.replace);
          moveCursorOutsideAfter(newCc);
          byTag.set(newCc.tag, newCc);
          insertedText = newText;
        } else {
          // Unwrap old Content Control preserving 100% of user text
          parentCc.delete(true);
          byTag.delete(parentTag);
        }
      }
    }

    // Update all existing citation Content Controls in-place for live renumbering / style switch
    for (let i = 0; i < clusters.length; i += 1) {
      const cluster = clusters[i];
      const text = inTextList[i];
      if (!text) continue;
      cluster.last_text = text;
      const tag = `${CITE_TAG_PREFIX}${cluster.id}`;
      if (cluster.id === newClusterId && !byTag.has(tag)) {
        const range = context.document.getSelection();
        const cc = range.insertContentControl();
        cc.tag = tag;
        applyCitationControlBox(cc);
        cc.insertText(text, globalThis.Word.InsertLocation.replace);
        moveCursorOutsideAfter(cc);
        insertedText = text;
      } else if (byTag.has(tag)) {
        const cc = byTag.get(tag);
        applyCitationControlBox(cc);
        if (cluster.id === newClusterId) {
          insertedText = text;
        } else {
          cc.insertText(text, globalThis.Word.InsertLocation.replace);
          if (cluster.id === updateClusterId) {
            insertedText = text;
          }
        }
      }
    }

    // Remove any accidental duplicate bibliography Content Controls
    for (const extra of extraBibControls) {
      extra.delete(false);
    }

    // Auto-update bibliography Content Control if already inserted in the document
    if (byTag.has(BIB_CONTROL_TAG)) {
      const heading = (state.bibHeading || 'References').trim() || 'References';
      const bibText =
        Array.isArray(bibEntries) && bibEntries.length > 0
          ? `${heading}\n\n${bibEntries.join('\n')}`
          : '';
      byTag.get(BIB_CONTROL_TAG).insertText(bibText, globalThis.Word.InsertLocation.replace);
    }

    await context.sync();
  });

  return { insertedText, mode: 'word' };
}

function mergeItemsIntoCluster(existingItems, incomingItems) {
  const merged = existingItems.map((entry) => ({ ...entry }));
  for (const incoming of incomingItems) {
    const idx = merged.findIndex((e) => e.item_id === incoming.item_id);
    if (idx >= 0) {
      merged[idx] = {
        ...merged[idx],
        locator: incoming.locator || merged[idx].locator || '',
        prefix: incoming.prefix || merged[idx].prefix || '',
        suppress_author: incoming.suppress_author
      };
    } else {
      merged.push({ ...incoming });
    }
  }
  return merged;
}

async function handleInsertCitation() {
  if (state.selectedIds.length === 0) return;
  setButtonLoading(els.insertCitationBtn, true, 'Inserting…');
  setFeedback('');
  try {
    const incomingItems = state.selectedIds.map((id) => {
      const meta = state.selectedMeta.get(id) || {};
      return {
        item_id: id,
        locator: (meta.locator || '').trim(),
        prefix: (meta.prefix || '').trim(),
        suppress_author: Boolean(meta.suppress_author)
      };
    });

    if (inWordHost() && state.clusters.length > 0) {
      try {
        const synced = await syncClustersWithDocumentOrder([]);
        state.clusters = synced.clusters;
      } catch {
        // Proceed with existing clusters if document scan fails
      }
    }

    const activeInfo = await inspectActiveCiteControl();
    const treatAsNew = state.forceNewCitation;
    const activeIdx =
      !treatAsNew && activeInfo.mode === 'clean_cite' && activeInfo.clusterId
        ? state.clusters.findIndex((c) => c.id === activeInfo.clusterId)
        : -1;

    let nextClusters;
    let newClusterId = null;
    let updatedClusterId = null;
    let splitOptions = null;
    let paperCount = incomingItems.length;

    if (activeIdx >= 0) {
      const target = state.clusters[activeIdx];
      const nextItems = state.selectionFromWordClick
        ? incomingItems
        : mergeItemsIntoCluster(target.items || [], incomingItems);
      nextClusters = state.clusters.map((c, idx) =>
        idx === activeIdx ? { ...c, items: nextItems } : c
      );
      updatedClusterId = target.id;
      paperCount = nextItems.length;
    } else {
      const newCluster = {
        id: makeClusterId(),
        items: incomingItems,
        last_text: ''
      };
      nextClusters = [...state.clusters, newCluster];
      newClusterId = newCluster.id;
      if (activeInfo.mode === 'expanded_with_prose' && activeInfo.clusterId) {
        splitOptions = {
          parentClusterId: activeInfo.clusterId,
          expectedText: activeInfo.expectedText
        };
      }
    }

    const formatted = await formatClustersRequest(nextClusters, null);
    const inTextList = Array.isArray(formatted.in_text) ? formatted.in_text : [];
    const bibEntries = Array.isArray(formatted.bibliography) ? formatted.bibliography : [];
    const targetIdx = updatedClusterId ? activeIdx : inTextList.length - 1;
    const targetText = inTextList[targetIdx] || '';
    if (!targetText) {
      setFeedback('Empty citation returned from Sitasia.', true);
      return;
    }

    const res = await syncWordDocumentControls(
      nextClusters,
      inTextList,
      bibEntries,
      newClusterId,
      updatedClusterId,
      splitOptions
    );
    nextClusters.forEach((c, i) => {
      if (inTextList[i]) c.last_text = inTextList[i];
    });
    state.clusters = nextClusters;
    state.activeClusterId = null;
    state.activeClusterLabel = '';
    state.selectionFromWordClick = false;
    state.forceNewCitation = false;
    await persistCitationStateToDocument();
    state.selectedIds = [];
    renderActiveCiteBanner();
    renderResults();
    renderSelectedTray();
    renderCited();

    if (res.mode === 'word') {
      const verb = updatedClusterId ? 'Updated citation in-place' : 'Inserted';
      setFeedback(
        `${verb}: ${res.insertedText} (${paperCount} paper${paperCount > 1 ? 's' : ''}).`
      );
    } else {
      setFeedback(`Copied ${res.insertedText} (Word host not detected).`);
    }
  } catch (err) {
    setFeedback(err instanceof Error ? err.message : 'Failed to insert citation', true);
  } finally {
    setButtonLoading(els.insertCitationBtn, false);
    syncInsertButtonState();
  }
}

async function handleRemoveCitedItem(itemId) {
  if (!itemId) return;
  const cached = state.citedItems.get(itemId);
  const label = cached ? cached.title : itemId;
  const confirmed = await openConfirmModal({
    title: 'Remove cited reference?',
    message: `"${label}" will be removed from all citations in this document and numbering/bibliography will be updated.`,
    confirmLabel: 'Remove'
  });
  if (!confirmed) return;

  const emptyClusterIds = [];
  const nextClusters = [];
  for (const cluster of state.clusters) {
    const remaining = (cluster.items || []).filter((e) => e.item_id !== itemId);
    if (remaining.length === 0) {
      emptyClusterIds.push(cluster.id);
    } else {
      nextClusters.push({ ...cluster, items: remaining });
    }
  }
  state.clusters = nextClusters;
  if (inWordHost() && emptyClusterIds.length > 0) {
    await syncClustersWithDocumentOrder(emptyClusterIds);
  }
  await persistCitationStateToDocument();
  if (state.clusters.length > 0) {
    await handleRefreshAllCitations(els.refreshCitesBtn);
  } else {
    if (inWordHost()) {
      await syncWordDocumentControls([], [], [], null, null);
    }
    renderCited();
    setFeedback('Removed reference from document citations.');
  }
}

async function handleRefreshAllCitations(triggerBtn = null) {
  if (state.clusters.length === 0 && !inWordHost()) {
    setFeedback('No document citations to update yet.');
    return;
  }
  const btn = triggerBtn || els.refreshCitesBtn;
  setButtonLoading(btn, true, 'Updating…');
  setFeedback('');
  try {
    let removedCount = 0;
    let duplicateBibsRemoved = 0;
    if (inWordHost()) {
      const synced = await syncClustersWithDocumentOrder([]);
      state.clusters = synced.clusters;
      removedCount = synced.removedCount;
      duplicateBibsRemoved = synced.duplicateBibsRemoved;
    }

    if (state.clusters.length === 0) {
      if (inWordHost()) {
        await syncWordDocumentControls([], [], [], null, null);
      }
      await persistCitationStateToDocument();
      setFeedback('No active citations found in document; cleared stale references.');
      return;
    }

    const formatted = await formatClustersRequest(state.clusters, null);
    const inTextList = Array.isArray(formatted.in_text) ? formatted.in_text : [];
    const bibEntries = Array.isArray(formatted.bibliography) ? formatted.bibliography : [];
    state.clusters.forEach((c, i) => {
      if (inTextList[i]) c.last_text = inTextList[i];
    });
    await syncWordDocumentControls(state.clusters, inTextList, bibEntries, null, null);
    await persistCitationStateToDocument();

    const extras = [];
    if (removedCount > 0) extras.push(`${removedCount} removed`);
    if (duplicateBibsRemoved > 0) extras.push(`${duplicateBibsRemoved} duplicate bib removed`);
    const suffix = extras.length > 0 ? ` (${extras.join(', ')})` : '';
    setFeedback(`Updated ${state.clusters.length} citation(s) in-place using ${state.style}${suffix}.`);
  } catch (err) {
    setFeedback(err instanceof Error ? err.message : 'Failed to update references', true);
  } finally {
    setButtonLoading(btn, false);
    renderCited();
  }
}

async function handleInsertBibliography() {
  if (state.clusters.length === 0) return;
  setButtonLoading(els.insertBibBtn, true, 'Building bibliography…');
  setFeedback('');
  try {
    const formatted = await formatClustersRequest(state.clusters, 'bibliography');
    const entries = Array.isArray(formatted.bibliography) ? formatted.bibliography : [];
    if (entries.length === 0) {
      setFeedback('No bibliography entries returned.', true);
      return;
    }

    const heading = (state.bibHeading || 'References').trim() || 'References';
    if (inWordHost()) {
      await globalThis.Word.run(async (context) => {
        const body = context.document.body;
        const controls = body.contentControls;
        controls.load('items/tag');
        await context.sync();
        const bibControls = controls.items.filter((c) => c.tag === BIB_CONTROL_TAG);
        const text = `${heading}\n\n${entries.join('\n')}`;
        if (bibControls.length > 0) {
          bibControls[0].insertText(text, globalThis.Word.InsertLocation.replace);
          for (let i = 1; i < bibControls.length; i += 1) {
            bibControls[i].delete(false);
          }
        } else {
          const cc = body.insertParagraph('', globalThis.Word.InsertLocation.end).insertContentControl();
          cc.tag = BIB_CONTROL_TAG;
          cc.title = 'Sitasia Bibliography';
          if (typeof globalThis.Word.ContentControlAppearance !== 'undefined') {
            cc.appearance = globalThis.Word.ContentControlAppearance.hidden;
          }
          cc.insertText(text, globalThis.Word.InsertLocation.replace);
        }
        await context.sync();
      });
      setFeedback(`Updated bibliography in-place (${entries.length} entries).`);
    } else {
      await navigator.clipboard.writeText(`${heading}\n\n${entries.join('\n\n')}`);
      setFeedback(`Copied bibliography (${entries.length} entries).`);
    }
  } catch (err) {
    setFeedback(err instanceof Error ? err.message : 'Failed to insert bibliography', true);
  } finally {
    setButtonLoading(els.insertBibBtn, false);
    renderCited();
  }
}

async function bootstrap() {
  els.status = getEl('bridge-status');
  els.statusText = getEl('bridge-status-text');
  els.settingsPanel = getEl('settings-panel');
  els.toggleSettings = getEl('toggle-settings');
  els.modeSelect = getEl('mode-select');
  els.desktopSettings = getEl('desktop-settings');
  els.serverSettings = getEl('server-settings');
  els.bridgeUrlInput = getEl('bridge-url-input');
  els.serverUrlInput = getEl('server-url-input');
  els.serverApiKeyInput = getEl('server-api-key-input');
  els.saveBridgeUrl = getEl('save-bridge-url');

  els.tabBtnRefs = getEl('tab-btn-refs');
  els.tabRefs = getEl('tab-refs');
  els.tabBtnCiteSettings = getEl('tab-btn-citation-settings');
  els.tabCiteSettings = getEl('tab-citation-settings');
  els.jumpStyleSettings = getEl('jump-style-settings');

  els.scopeWorkspaceSelect = getEl('scope-workspace-select');
  els.scopeCollectionSelect = getEl('scope-collection-select');
  els.workspaceSpinner = getEl('workspace-spinner');
  els.collectionSpinner = getEl('collection-spinner');
  els.activeStyleBadge = getEl('active-style-badge');

  els.styleSearchInput = getEl('style-search-input');
  els.stylesCount = getEl('styles-count');
  els.styleSelect = getEl('style-select');
  els.localeSelect = getEl('locale-select');
  els.bibHeadingInput = getEl('bib-heading-input');
  els.autoUpdateCites = getEl('auto-update-cites');
  els.applyStyleBtn = getEl('apply-style-btn');

  els.searchForm = getEl('search-form');
  els.searchInput = getEl('search-input');
  els.searchSubmitBtn = getEl('search-submit-btn');
  els.feedback = getEl('feedback');
  els.resultsCount = getEl('results-count');
  els.resultsList = getEl('results-list');
  els.refreshBtn = getEl('refresh-btn');

  els.activeCiteBanner = getEl('active-cite-banner');
  els.activeCiteLabel = getEl('active-cite-label');
  els.newCitationInsteadBtn = getEl('new-citation-instead-btn');

  els.selectedTray = getEl('selected-tray');
  els.selectedCount = getEl('selected-count');
  els.selectedList = getEl('selected-list');
  els.clearSelectedBtn = getEl('clear-selected-btn');
  els.insertCitationBtn = getEl('insert-citation-btn');

  els.citedCount = getEl('cited-count');
  els.citedList = getEl('cited-list');
  els.refreshCitesBtn = getEl('refresh-cites-btn');
  els.insertBibBtn = getEl('insert-bib-btn');

  els.confirmModal = getEl('confirm-modal');
  els.confirmModalTitle = getEl('confirm-modal-title');
  els.confirmModalMessage = getEl('confirm-modal-message');
  els.confirmCancelBtn = getEl('confirm-cancel-btn');
  els.confirmOkBtn = getEl('confirm-ok-btn');

  await loadSavedPrefs();
  await loadCitationStateFromDocument();
  renderCited();
  updateActiveStyleBadge();

  els.toggleSettings.onclick = () => {
    els.settingsPanel.classList.toggle('hidden');
  };
  els.tabBtnRefs.onclick = () => switchTab('refs');
  els.tabBtnCiteSettings.onclick = () => switchTab('citation-settings');
  els.jumpStyleSettings.onclick = () => switchTab('citation-settings');

  els.modeSelect.onchange = () => {
    syncSettingsVisibility();
  };

  els.scopeWorkspaceSelect.onchange = async () => {
    state.workspaceId = els.scopeWorkspaceSelect.value;
    state.collectionId = '';
    writePref(WORKSPACE_STORAGE_KEY, state.workspaceId);
    writePref(COLLECTION_STORAGE_KEY, '');
    await loadCollectionsForWorkspace(state.workspaceId);
    await runSearch(els.searchInput.value || '');
  };

  els.scopeCollectionSelect.onchange = async () => {
    state.collectionId = els.scopeCollectionSelect.value;
    writePref(COLLECTION_STORAGE_KEY, state.collectionId);
    await runSearch(els.searchInput.value || '');
  };

  els.saveBridgeUrl.onclick = async () => {
    state.mode = els.modeSelect.value === 'server' ? 'server' : 'desktop';
    state.bridgeUrl = els.bridgeUrlInput.value.trim() || DEFAULT_BRIDGE_URL;
    state.serverUrl = els.serverUrlInput.value.trim() || defaults.serverUrl;
    state.apiKey = els.serverApiKeyInput.value.trim();

    writePref(MODE_STORAGE_KEY, state.mode);
    writePref(BRIDGE_STORAGE_KEY, state.bridgeUrl);
    writePref(SERVER_STORAGE_KEY, state.serverUrl);
    writePref(API_KEY_STORAGE_KEY, state.apiKey);

    setButtonLoading(els.saveBridgeUrl, true, 'Connecting…');
    try {
      els.settingsPanel.classList.add('hidden');
      await connectAndLoadStyles();
    } finally {
      setButtonLoading(els.saveBridgeUrl, false);
    }
  };

  els.styleSearchInput.oninput = () => {
    state.styleFilter = els.styleSearchInput.value;
    renderStylesDropdown();
  };

  els.styleSelect.onchange = async () => {
    if (!els.styleSelect.value) return;
    state.style = els.styleSelect.value;
    writePref(STYLE_STORAGE_KEY, state.style);
    updateActiveStyleBadge();
    if (state.autoUpdateCites && state.clusters.length > 0) {
      await handleRefreshAllCitations(els.applyStyleBtn);
    }
  };

  els.localeSelect.onchange = async () => {
    state.locale = els.localeSelect.value;
    writePref(LOCALE_STORAGE_KEY, state.locale);
    if (state.autoUpdateCites && state.clusters.length > 0) {
      await handleRefreshAllCitations(els.applyStyleBtn);
    }
  };

  els.bibHeadingInput.onchange = () => {
    state.bibHeading = els.bibHeadingInput.value.trim() || 'References';
    writePref(BIB_HEADING_STORAGE_KEY, state.bibHeading);
  };

  els.autoUpdateCites.onchange = () => {
    state.autoUpdateCites = els.autoUpdateCites.checked;
    writePref(AUTO_UPDATE_STORAGE_KEY, state.autoUpdateCites ? '1' : '0');
  };

  els.applyStyleBtn.onclick = async () => {
    if (els.styleSelect.value) {
      state.style = els.styleSelect.value;
      writePref(STYLE_STORAGE_KEY, state.style);
    }
    state.locale = els.localeSelect.value;
    state.bibHeading = els.bibHeadingInput.value.trim() || 'References';
    writePref(LOCALE_STORAGE_KEY, state.locale);
    writePref(BIB_HEADING_STORAGE_KEY, state.bibHeading);
    updateActiveStyleBadge();
    if (state.clusters.length > 0) {
      await handleRefreshAllCitations(els.applyStyleBtn);
    } else {
      setFeedback(`Saved citation settings (${state.style}).`);
    }
    switchTab('refs');
  };

  els.searchForm.onsubmit = async (event) => {
    event.preventDefault();
    await runSearch(els.searchInput.value);
  };

  els.clearSelectedBtn.onclick = () => {
    state.selectedIds = [];
    state.selectionFromWordClick = false;
    renderResults();
    renderSelectedTray();
    syncInsertButtonState();
  };

  if (els.newCitationInsteadBtn) {
    els.newCitationInsteadBtn.onclick = () => {
      state.forceNewCitation = true;
      state.selectionFromWordClick = false;
      state.activeClusterId = null;
      state.activeClusterLabel = '';
      renderActiveCiteBanner();
      syncInsertButtonState();
    };
  }

  els.refreshBtn.onclick = () => connectAndLoadStyles();
  els.refreshCitesBtn.onclick = () => handleRefreshAllCitations(els.refreshCitesBtn);
  els.insertCitationBtn.onclick = () => handleInsertCitation();
  els.insertBibBtn.onclick = () => handleInsertBibliography();

  if (
    typeof globalThis.Office !== 'undefined' &&
    globalThis.Office.context &&
    globalThis.Office.context.document &&
    typeof globalThis.Office.context.document.addHandlerAsync === 'function' &&
    globalThis.Office.EventType &&
    globalThis.Office.EventType.DocumentSelectionChanged
  ) {
    globalThis.Office.context.document.addHandlerAsync(
      globalThis.Office.EventType.DocumentSelectionChanged,
      () => scheduleSelectionSync()
    );
  }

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
