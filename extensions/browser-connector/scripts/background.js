// src/browser-ext.ts
function getRawGlobal() {
  return globalThis;
}
function hasNativeBrowserApi() {
  const g = getRawGlobal();
  return typeof g.browser !== "undefined" && Boolean(g.browser?.runtime);
}
function getExtApi() {
  const g = getRawGlobal();
  if (g.browser && g.browser.runtime) {
    return g.browser;
  }
  const c = g.chrome;
  if (!c || !c.runtime) {
    throw new Error("Browser extension API is unavailable in this context.");
  }
  const checkErr = (reject) => {
    const msg = c.runtime.lastError?.message;
    if (msg) {
      reject(new Error(msg));
      return true;
    }
    return false;
  };
  return {
    storage: {
      local: {
        get: (keys) => new Promise((resolve, reject) => {
          c.storage.local.get(keys ?? null, (items) => {
            if (!checkErr(reject)) resolve(items ?? {});
          });
        }),
        set: (items) => new Promise((resolve, reject) => {
          c.storage.local.set(items, () => {
            if (!checkErr(reject)) resolve();
          });
        })
      },
      sync: c.storage.sync ? {
        get: (keys) => new Promise((resolve, reject) => {
          c.storage.sync.get(keys ?? null, (items) => {
            if (!checkErr(reject)) resolve(items ?? {});
          });
        }),
        set: (items) => new Promise((resolve, reject) => {
          c.storage.sync.set(items, () => {
            if (!checkErr(reject)) resolve();
          });
        })
      } : void 0
    },
    runtime: {
      get lastError() {
        return c.runtime.lastError;
      },
      sendMessage: (message) => new Promise((resolve, reject) => {
        c.runtime.sendMessage(message, (response) => {
          if (!checkErr(reject)) resolve(response);
        });
      }),
      onMessage: c.runtime.onMessage
    },
    tabs: {
      query: (queryInfo) => new Promise((resolve, reject) => {
        c.tabs.query(queryInfo, (tabs) => {
          if (!checkErr(reject)) resolve(tabs ?? []);
        });
      }),
      sendMessage: (tabId, message) => new Promise((resolve, reject) => {
        c.tabs.sendMessage(tabId, message, (response) => {
          if (!checkErr(reject)) resolve(response);
        });
      })
    },
    scripting: c.scripting
  };
}

// src/types.ts
var DEFAULT_SETTINGS = {
  mode: "desktop",
  desktopUrl: "http://127.0.0.1:23119",
  serverUrl: "http://localhost:8080",
  apiKey: "",
  defaultWorkspaceId: "",
  defaultCollectionId: "",
  autoFetchOaPdf: true
};

// src/api.ts
var SETTINGS_STORAGE_KEY = "sitasia_connector_settings";
var REQUEST_TIMEOUT_MS = 1e4;
function normalizeBaseUrl(raw, fallback) {
  const trimmed = (raw || fallback).trim().replace(/\/+$/, "");
  if (!trimmed) return fallback;
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  return `http://${trimmed}`;
}
async function loadSettings() {
  const api = getExtApi();
  const data = await api.storage.local.get(SETTINGS_STORAGE_KEY);
  const stored = data[SETTINGS_STORAGE_KEY] ?? {};
  return {
    mode: stored.mode === "server" ? "server" : "desktop",
    desktopUrl: normalizeBaseUrl(stored.desktopUrl ?? "", DEFAULT_SETTINGS.desktopUrl),
    serverUrl: normalizeBaseUrl(stored.serverUrl ?? "", DEFAULT_SETTINGS.serverUrl),
    apiKey: (stored.apiKey ?? "").trim(),
    defaultWorkspaceId: (stored.defaultWorkspaceId ?? "").trim(),
    defaultCollectionId: (stored.defaultCollectionId ?? "").trim(),
    autoFetchOaPdf: stored.autoFetchOaPdf !== false
  };
}
async function saveSettings(patch) {
  const current = await loadSettings();
  const next = {
    mode: patch.mode === "server" ? "server" : patch.mode === "desktop" ? "desktop" : current.mode,
    desktopUrl: normalizeBaseUrl(patch.desktopUrl ?? current.desktopUrl, DEFAULT_SETTINGS.desktopUrl),
    serverUrl: normalizeBaseUrl(patch.serverUrl ?? current.serverUrl, DEFAULT_SETTINGS.serverUrl),
    apiKey: (patch.apiKey ?? current.apiKey).trim(),
    defaultWorkspaceId: (patch.defaultWorkspaceId ?? current.defaultWorkspaceId).trim(),
    defaultCollectionId: (patch.defaultCollectionId ?? current.defaultCollectionId).trim(),
    autoFetchOaPdf: typeof patch.autoFetchOaPdf === "boolean" ? patch.autoFetchOaPdf : current.autoFetchOaPdf !== false
  };
  const api = getExtApi();
  await api.storage.local.set({ [SETTINGS_STORAGE_KEY]: next });
  return next;
}
function buildHeaders(settings, hasBody = false) {
  const headers = {
    Accept: "application/json"
  };
  if (hasBody) {
    headers["Content-Type"] = "application/json";
  }
  if (settings.mode === "server" && settings.apiKey) {
    headers.Authorization = `Bearer ${settings.apiKey}`;
  }
  return headers;
}
async function fetchWithTimeout(url, init) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
  try {
    return await fetch(url, { ...init, signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}
async function readErrorMessage(resp) {
  const text = await resp.text().catch(() => "");
  if (!text) return `HTTP ${resp.status} ${resp.statusText}`;
  try {
    const parsed = JSON.parse(text);
    if (typeof parsed.error === "string" && parsed.error) return parsed.error;
    if (typeof parsed.message === "string" && parsed.message) return parsed.message;
  } catch {
  }
  return text.length > 180 ? `${text.slice(0, 180)}\u2026` : text;
}
async function pingTarget(settings) {
  try {
    if (settings.mode === "desktop") {
      const url2 = `${normalizeBaseUrl(settings.desktopUrl, DEFAULT_SETTINGS.desktopUrl)}/ping`;
      const resp2 = await fetchWithTimeout(url2, {
        method: "GET",
        headers: buildHeaders(settings)
      });
      if (!resp2.ok) {
        return {
          ok: false,
          mode: "desktop",
          service: "Sitasia Desktop Bridge",
          error: await readErrorMessage(resp2)
        };
      }
      const data = await resp2.json();
      return {
        ok: true,
        mode: "desktop",
        service: data.service ?? "sitasia-desktop-bridge",
        version: data.version
      };
    }
    if (!settings.apiKey) {
      return {
        ok: false,
        mode: "server",
        service: "Sitasia Server",
        error: "API Key is required for Self-Hosted Server mode."
      };
    }
    const url = `${normalizeBaseUrl(settings.serverUrl, DEFAULT_SETTINGS.serverUrl)}/api/v1/auth/me`;
    const resp = await fetchWithTimeout(url, {
      method: "GET",
      headers: buildHeaders(settings)
    });
    if (!resp.ok) {
      return {
        ok: false,
        mode: "server",
        service: "Sitasia Server",
        error: await readErrorMessage(resp)
      };
    }
    const user = await resp.json();
    return {
      ok: true,
      mode: "server",
      service: "sitasia-server",
      user: user.display_name || user.username || user.email || "Authenticated"
    };
  } catch (err) {
    const msg = err instanceof Error ? err.name === "AbortError" ? "Connection timed out." : err.message : "Network error";
    return {
      ok: false,
      mode: settings.mode,
      service: settings.mode === "desktop" ? "Sitasia Desktop Bridge" : "Sitasia Server",
      error: msg
    };
  }
}
async function loadTargets(settings, preferredWorkspaceId) {
  const base = settings.mode === "desktop" ? normalizeBaseUrl(settings.desktopUrl, DEFAULT_SETTINGS.desktopUrl) : `${normalizeBaseUrl(settings.serverUrl, DEFAULT_SETTINGS.serverUrl)}/api/v1`;
  const wsResp = await fetchWithTimeout(`${base}/workspaces`, {
    method: "GET",
    headers: buildHeaders(settings)
  });
  if (!wsResp.ok) {
    throw new Error(await readErrorMessage(wsResp));
  }
  const workspaces = await wsResp.json();
  if (workspaces.length === 0) {
    return { workspaces: [], collections: [], workspaceId: "" };
  }
  const wanted = preferredWorkspaceId || settings.defaultWorkspaceId;
  const activeWs = workspaces.find((w) => w.id === wanted) ?? workspaces[0];
  const colUrl = settings.mode === "desktop" ? `${base}/collections?workspace_id=${encodeURIComponent(activeWs.id)}` : `${base}/workspaces/${encodeURIComponent(activeWs.id)}/collections`;
  const colResp = await fetchWithTimeout(colUrl, {
    method: "GET",
    headers: buildHeaders(settings)
  });
  const collections = colResp.ok ? await colResp.json() : [];
  return {
    workspaces,
    collections,
    workspaceId: activeWs.id
  };
}
async function savePaper(settings, paper, workspaceId, collectionId) {
  try {
    const cleanTitle = paper.title.trim();
    if (!cleanTitle) {
      return { ok: false, target: settings.mode, error: "Title cannot be empty." };
    }
    if (settings.mode === "desktop") {
      const base2 = normalizeBaseUrl(settings.desktopUrl, DEFAULT_SETTINGS.desktopUrl);
      const payload = {
        workspace_id: workspaceId || settings.defaultWorkspaceId || void 0,
        collection_id: collectionId || settings.defaultCollectionId || void 0,
        item_type: paper.item_type,
        title: cleanTitle,
        authors: paper.authors,
        year: paper.year,
        venue: paper.venue,
        volume: paper.volume,
        issue: paper.issue,
        pages: paper.pages,
        doi: paper.doi,
        isbn: paper.isbn,
        arxiv_id: paper.arxiv_id,
        url: paper.url,
        abstract_text: paper.abstract_text,
        auto_fetch_oa_pdf: settings.autoFetchOaPdf !== false
      };
      const resp2 = await fetchWithTimeout(`${base2}/connector/save`, {
        method: "POST",
        headers: buildHeaders(settings, true),
        body: JSON.stringify(payload)
      });
      if (!resp2.ok) {
        return { ok: false, target: "desktop", error: await readErrorMessage(resp2) };
      }
      const data = await resp2.json();
      return {
        ok: true,
        target: "desktop",
        itemId: data.item?.id,
        title: data.item?.title ?? cleanTitle,
        deduplicated: Boolean(data.deduplicated)
      };
    }
    if (!settings.apiKey) {
      return {
        ok: false,
        target: "server",
        error: "API Key is required for Self-Hosted Server mode."
      };
    }
    const base = `${normalizeBaseUrl(settings.serverUrl, DEFAULT_SETTINGS.serverUrl)}/api/v1`;
    let targetWid = workspaceId || settings.defaultWorkspaceId;
    if (!targetWid) {
      const targets = await loadTargets(settings);
      targetWid = targets.workspaceId;
    }
    if (!targetWid) {
      return { ok: false, target: "server", error: "No accessible workspace found on server." };
    }
    const draft = {
      item_type: paper.item_type,
      title: cleanTitle,
      authors: paper.authors,
      year: paper.year,
      venue: paper.venue,
      volume: paper.volume,
      issue: paper.issue,
      pages: paper.pages,
      publisher: paper.publisher,
      doi: paper.doi,
      isbn: paper.isbn,
      issn: paper.issn,
      arxiv_id: paper.arxiv_id,
      pmid: paper.pmid,
      url: paper.url,
      language: paper.language,
      abstract_text: paper.abstract_text
    };
    const resp = await fetchWithTimeout(`${base}/workspaces/${encodeURIComponent(targetWid)}/items`, {
      method: "POST",
      headers: buildHeaders(settings, true),
      body: JSON.stringify(draft)
    });
    if (!resp.ok) {
      return { ok: false, target: "server", error: await readErrorMessage(resp) };
    }
    const item = await resp.json();
    const targetCid = collectionId || settings.defaultCollectionId;
    if (targetCid && item.id) {
      const colResp = await fetchWithTimeout(
        `${base}/workspaces/${encodeURIComponent(targetWid)}/collections/${encodeURIComponent(targetCid)}/items/${encodeURIComponent(item.id)}`,
        {
          method: "POST",
          headers: buildHeaders(settings, false)
        }
      );
      if (!colResp.ok && colResp.status !== 204) {
        return {
          ok: true,
          target: "server",
          itemId: item.id,
          title: item.title ?? cleanTitle,
          error: `Saved item, but could not add to collection: ${await readErrorMessage(colResp)}`
        };
      }
    }
    let oaPdfFetched = false;
    if (settings.autoFetchOaPdf !== false && item.id && Boolean(paper.doi?.trim() || paper.arxiv_id?.trim())) {
      try {
        const oaResp = await fetchWithTimeout(
          `${base}/workspaces/${encodeURIComponent(targetWid)}/items/${encodeURIComponent(item.id)}/attachments/fetch-oa`,
          {
            method: "POST",
            headers: buildHeaders(settings, false)
          }
        );
        if (oaResp.ok) oaPdfFetched = true;
      } catch {
      }
    }
    return {
      ok: true,
      target: "server",
      itemId: item.id,
      title: item.title ?? cleanTitle,
      deduplicated: false,
      oaPdfFetched
    };
  } catch (err) {
    const msg = err instanceof Error ? err.name === "AbortError" ? "Request timed out." : err.message : "Network error";
    return { ok: false, target: settings.mode, error: msg };
  }
}
async function enrichIdentifier(settings, identifier) {
  if (settings.mode !== "server") {
    return {
      ok: false,
      error: "Identifier enrichment uses your Self-Hosted Sitasia Server."
    };
  }
  const trimmed = identifier.trim();
  if (!trimmed) {
    return { ok: false, error: "Enter a DOI, arXiv ID, ISBN, or PMID first." };
  }
  if (!settings.apiKey) {
    return { ok: false, error: "API Key is required for Self-Hosted Server mode." };
  }
  try {
    const base = `${normalizeBaseUrl(settings.serverUrl, DEFAULT_SETTINGS.serverUrl)}/api/v1`;
    const resp = await fetchWithTimeout(`${base}/lookup/identifier`, {
      method: "POST",
      headers: buildHeaders(settings, true),
      body: JSON.stringify({ identifier: trimmed })
    });
    if (!resp.ok) {
      return { ok: false, error: await readErrorMessage(resp) };
    }
    const draft = await resp.json();
    return { ok: true, draft };
  } catch (err) {
    return {
      ok: false,
      error: err instanceof Error ? err.message : "Lookup request failed."
    };
  }
}

// src/background.ts
var ext = getExtApi();
function mergeSettings(base, override) {
  if (!override) return base;
  return {
    mode: override.mode === "server" ? "server" : override.mode === "desktop" ? "desktop" : base.mode,
    desktopUrl: (override.desktopUrl ?? base.desktopUrl).trim() || base.desktopUrl,
    serverUrl: (override.serverUrl ?? base.serverUrl).trim() || base.serverUrl,
    apiKey: (override.apiKey ?? base.apiKey).trim(),
    defaultWorkspaceId: (override.defaultWorkspaceId ?? base.defaultWorkspaceId).trim(),
    defaultCollectionId: (override.defaultCollectionId ?? base.defaultCollectionId).trim(),
    autoFetchOaPdf: typeof override.autoFetchOaPdf === "boolean" ? override.autoFetchOaPdf : base.autoFetchOaPdf !== false
  };
}
async function handleRequest(req) {
  switch (req.type) {
    case "GET_SETTINGS": {
      const settings = await loadSettings();
      return { ok: true, settings };
    }
    case "SAVE_SETTINGS": {
      const settings = await saveSettings(req.settings);
      return { ok: true, settings };
    }
    case "PING_TARGET": {
      const base = await loadSettings();
      const effective = mergeSettings(base, req.settings);
      return await pingTarget(effective);
    }
    case "LOAD_TARGETS": {
      try {
        const base = await loadSettings();
        const effective = mergeSettings(base, req.settings);
        const result = await loadTargets(effective, req.workspaceId);
        return { ok: true, ...result };
      } catch (err) {
        return {
          ok: false,
          workspaces: [],
          collections: [],
          workspaceId: "",
          error: err instanceof Error ? err.message : "Failed to load targets."
        };
      }
    }
    case "SAVE_PAPER": {
      const base = await loadSettings();
      const effective = mergeSettings(base, req.settings);
      return await savePaper(effective, req.paper, req.workspaceId, req.collectionId);
    }
    case "ENRICH_IDENTIFIER": {
      const base = await loadSettings();
      const effective = mergeSettings(base, req.settings);
      return await enrichIdentifier(effective, req.identifier);
    }
    default:
      return { ok: false, error: "Unsupported message type." };
  }
}
ext.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  const req = message;
  if (!req || !req.type || req.type === "EXTRACT_METADATA") {
    return false;
  }
  const task = handleRequest(req).catch((err) => ({
    ok: false,
    error: err instanceof Error ? err.message : "Unexpected worker error."
  }));
  if (hasNativeBrowserApi()) {
    return task;
  }
  task.then((result) => sendResponse(result));
  return true;
});
