// src/browser-ext.ts
function getRawGlobal() {
  return globalThis;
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

// src/scraper.ts
function cleanWhitespace(raw) {
  if (!raw) return "";
  return raw.replace(/\s+/g, " ").trim();
}
function nonEmpty(raw) {
  const cleaned = cleanWhitespace(raw);
  return cleaned.length > 0 ? cleaned : void 0;
}
function normalizeDoi(raw) {
  if (!raw) return void 0;
  let value = cleanWhitespace(raw);
  value = value.replace(/^https?:\/\/(?:dx\.)?doi\.org\//i, "");
  value = value.replace(/^doi:\s*/i, "");
  value = value.replace(/^info:doi\//i, "");
  value = value.replace(/[.,;)\]>]+$/, "");
  value = value.trim();
  const match = value.match(/^(10\.\d{4,9}\/\S+)$/i);
  return match ? match[1] : void 0;
}
function normalizeArxivId(raw) {
  if (!raw) return void 0;
  let value = cleanWhitespace(raw);
  value = value.replace(/^https?:\/\/(?:www\.)?arxiv\.org\/(?:abs|pdf|html)\//i, "");
  value = value.replace(/\.pdf$/i, "");
  value = value.replace(/^arXiv:\s*/i, "");
  const modern = value.match(/^(\d{4}\.\d{4,5}(?:v\d+)?)$/i);
  if (modern) return modern[1];
  const old = value.match(/^([a-z-]+(?:\.[A-Z]{2})?\/\d{7}(?:v\d+)?)$/i);
  if (old) return old[1];
  return void 0;
}
function normalizeAuthor(raw) {
  const cleaned = cleanWhitespace(raw).replace(/\s*\(\s*ORCID[^)]*\)/gi, "");
  if (!cleaned) return void 0;
  if (cleaned.includes(",")) {
    const [familyPart, ...rest] = cleaned.split(",");
    const family2 = nonEmpty(familyPart);
    const given2 = nonEmpty(rest.join(" "));
    if (family2 && given2) {
      return { given: given2, family: family2 };
    }
    if (family2) {
      return { family: family2 };
    }
  }
  const tokens = cleaned.split(/\s+/).filter(Boolean);
  if (tokens.length === 1) {
    return { family: tokens[0] };
  }
  const family = tokens[tokens.length - 1];
  const given = tokens.slice(0, -1).join(" ");
  return { given, family };
}
function formatAuthorsInput(authors) {
  return authors.map((a) => {
    if (a.literal) return a.literal.trim();
    if (a.family && a.given) return `${a.family}, ${a.given}`;
    return (a.family ?? a.given ?? "").trim();
  }).filter(Boolean).join("; ");
}
function parseAuthorsInput(raw) {
  return raw.split(/[;\n]+/).map((part) => normalizeAuthor(part)).filter((a) => Boolean(a));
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

// src/popup.ts
var ext = getExtApi();
function el(id) {
  const node = document.getElementById(id);
  if (!node) throw new Error(`Missing popup element #${id}`);
  return node;
}
var statusBadge = el("status-badge");
var statusLabel = el("status-label");
var tabSave = el("tab-save");
var tabSettings = el("tab-settings");
var panelSave = el("panel-save");
var panelSettings = el("panel-settings");
var sourceSiteEl = el("source-site");
var detectedViaEl = el("detected-via");
var saveForm = el("save-form");
var fieldTitle = el("field-title");
var fieldAuthors = el("field-authors");
var fieldYear = el("field-year");
var fieldType = el("field-type");
var fieldVenue = el("field-venue");
var fieldDoi = el("field-doi");
var btnEnrich = el("btn-enrich");
var selectWorkspace = el("select-workspace");
var selectCollection = el("select-collection");
var saveBanner = el("save-banner");
var btnSave = el("btn-save");
var settingsForm = el("settings-form");
var groupDesktop = el("group-desktop");
var groupServer = el("group-server");
var cfgDesktopUrl = el("cfg-desktop-url");
var cfgServerUrl = el("cfg-server-url");
var cfgApiKey = el("cfg-api-key");
var cfgAutoOa = el("cfg-auto-oa");
var btnToggleKey = el("btn-toggle-key");
var settingsBanner = el("settings-banner");
var btnSaveSettings = el("btn-save-settings");
var currentSettings = { ...DEFAULT_SETTINGS };
var currentPaper = {
  item_type: "article-journal",
  title: "",
  authors: [],
  source_site: "Web Page",
  detected_via: []
};
async function sendBg(req) {
  return await ext.runtime.sendMessage(req);
}
function setBanner(node, kind, message = "") {
  if (!kind || !message) {
    node.hidden = true;
    node.textContent = "";
    node.className = "banner";
    return;
  }
  node.hidden = false;
  node.textContent = message;
  node.className = `banner banner-${kind}`;
}
function setStatus(kind, label) {
  statusBadge.className = `status-badge status-${kind}`;
  statusLabel.textContent = label;
}
function switchTab(target) {
  const isSave = target === "save";
  tabSave.classList.toggle("active", isSave);
  tabSave.setAttribute("aria-selected", String(isSave));
  tabSettings.classList.toggle("active", !isSave);
  tabSettings.setAttribute("aria-selected", String(!isSave));
  panelSave.hidden = !isSave;
  panelSettings.hidden = isSave;
}
function selectedMode() {
  const checked = settingsForm.querySelector('input[name="mode"]:checked');
  return checked?.value === "server" ? "server" : "desktop";
}
function syncModeVisibility(mode) {
  groupDesktop.hidden = mode !== "desktop";
  groupServer.hidden = mode !== "server";
  btnEnrich.hidden = mode !== "server";
}
function populateSettingsForm(settings) {
  const radio = settingsForm.querySelector(
    `input[name="mode"][value="${settings.mode}"]`
  );
  if (radio) radio.checked = true;
  cfgDesktopUrl.value = settings.desktopUrl;
  cfgServerUrl.value = settings.serverUrl;
  cfgApiKey.value = settings.apiKey;
  cfgAutoOa.checked = settings.autoFetchOaPdf !== false;
  syncModeVisibility(settings.mode);
}
function populatePaperForm(paper) {
  currentPaper = { ...paper };
  sourceSiteEl.textContent = paper.source_site || "Web Page";
  detectedViaEl.textContent = paper.detected_via.length > 0 ? paper.detected_via.join(" \xB7 ") : "manual";
  fieldTitle.value = paper.title || "";
  fieldAuthors.value = formatAuthorsInput(paper.authors || []);
  fieldYear.value = paper.year ? String(paper.year) : "";
  fieldType.value = paper.item_type || "webpage";
  fieldVenue.value = paper.venue || "";
  fieldDoi.value = paper.doi || (paper.arxiv_id ? `arXiv:${paper.arxiv_id}` : paper.isbn || "");
}
function readPaperFromForm() {
  const rawYear = fieldYear.value.trim();
  const parsedYear = rawYear ? Number.parseInt(rawYear, 10) : void 0;
  const rawId = fieldDoi.value.trim();
  const doi = normalizeDoi(rawId) ?? currentPaper.doi;
  const arxivId = !normalizeDoi(rawId) && /arxiv/i.test(rawId) ? normalizeArxivId(rawId) : currentPaper.arxiv_id;
  return {
    ...currentPaper,
    title: fieldTitle.value.trim(),
    authors: parseAuthorsInput(fieldAuthors.value),
    year: parsedYear && !Number.isNaN(parsedYear) ? parsedYear : void 0,
    item_type: fieldType.value || currentPaper.item_type || "webpage",
    venue: fieldVenue.value.trim() || void 0,
    doi: doi || void 0,
    arxiv_id: arxivId || void 0
  };
}
function renderTargets(workspaces, collections, activeWorkspaceId, preferredCollectionId) {
  selectWorkspace.innerHTML = "";
  if (workspaces.length === 0) {
    const opt = document.createElement("option");
    opt.value = "";
    opt.textContent = "Default";
    selectWorkspace.appendChild(opt);
  } else {
    for (const ws of workspaces) {
      const opt = document.createElement("option");
      opt.value = ws.id;
      opt.textContent = ws.name;
      if (ws.id === activeWorkspaceId) opt.selected = true;
      selectWorkspace.appendChild(opt);
    }
  }
  selectCollection.innerHTML = "";
  const rootOpt = document.createElement("option");
  rootOpt.value = "";
  rootOpt.textContent = "None (Root)";
  selectCollection.appendChild(rootOpt);
  const byParent = /* @__PURE__ */ new Map();
  for (const col of collections) {
    const key = col.parent_id ?? null;
    const list = byParent.get(key) ?? [];
    list.push(col);
    byParent.set(key, list);
  }
  const appendTree = (parentId, depth) => {
    const kids = byParent.get(parentId) ?? [];
    for (const col of kids) {
      const opt = document.createElement("option");
      opt.value = col.id;
      const indent = depth > 0 ? `${"  ".repeat(depth)}\u21B3 ` : "";
      opt.textContent = `${indent}${col.name}`;
      if (preferredCollectionId && col.id === preferredCollectionId) {
        opt.selected = true;
      }
      selectCollection.appendChild(opt);
      appendTree(col.id, depth + 1);
    }
  };
  appendTree(null, 0);
}
async function refreshConnectionAndTargets(workspaceId) {
  setStatus("checking", "Checking\u2026");
  syncModeVisibility(currentSettings.mode);
  const ping = await sendBg({ type: "PING_TARGET" });
  if (!ping.ok) {
    const label = currentSettings.mode === "desktop" ? "Desktop Offline" : "Server Error";
    setStatus("offline", label);
    renderTargets([], [], "");
    return false;
  }
  const onlineText = currentSettings.mode === "desktop" ? `Desktop v${ping.version ?? "local"}` : ping.user ? `Server \xB7 ${ping.user}` : "Server Online";
  setStatus("online", onlineText);
  const targets = await sendBg({
    type: "LOAD_TARGETS",
    workspaceId
  });
  if (targets.ok) {
    renderTargets(
      targets.workspaces,
      targets.collections,
      targets.workspaceId,
      currentSettings.defaultCollectionId
    );
  }
  return true;
}
async function extractFromActiveTab() {
  const tabs = await ext.tabs.query({ active: true, currentWindow: true });
  const activeTab = tabs[0];
  if (!activeTab?.id) {
    populatePaperForm({
      item_type: "webpage",
      title: "",
      authors: [],
      source_site: "Manual Entry",
      detected_via: []
    });
    return;
  }
  if (activeTab.url && /^(chrome|edge|about|moz-extension|chrome-extension):/i.test(activeTab.url)) {
    populatePaperForm({
      item_type: "webpage",
      title: "",
      authors: [],
      source_site: "Browser Page",
      detected_via: []
    });
    setBanner(saveBanner, "warning", "Open an academic article page or fill in metadata manually.");
    return;
  }
  try {
    const res = await ext.tabs.sendMessage(activeTab.id, {
      type: "EXTRACT_METADATA"
    });
    if (res?.paper) {
      populatePaperForm(res.paper);
      return;
    }
  } catch {
    if (ext.scripting) {
      try {
        await ext.scripting.executeScript({
          target: { tabId: activeTab.id },
          files: ["scripts/content.js"]
        });
        const retry = await ext.tabs.sendMessage(
          activeTab.id,
          { type: "EXTRACT_METADATA" }
        );
        if (retry?.paper) {
          populatePaperForm(retry.paper);
          return;
        }
      } catch {
      }
    }
  }
  populatePaperForm({
    item_type: "webpage",
    title: activeTab.title || "",
    authors: [],
    url: activeTab.url,
    source_site: "Tab Fallback",
    detected_via: ["tab-title"]
  });
}
tabSave.addEventListener("click", () => switchTab("save"));
tabSettings.addEventListener("click", () => switchTab("settings"));
settingsForm.querySelectorAll('input[name="mode"]').forEach((radio) => {
  radio.addEventListener("change", () => {
    const mode = selectedMode();
    groupDesktop.hidden = mode !== "desktop";
    groupServer.hidden = mode !== "server";
    setBanner(settingsBanner, null);
  });
});
btnToggleKey.addEventListener("click", () => {
  const isPassword = cfgApiKey.type === "password";
  cfgApiKey.type = isPassword ? "text" : "password";
  btnToggleKey.textContent = isPassword ? "Hide" : "Show";
});
selectWorkspace.addEventListener("change", async () => {
  const wid = selectWorkspace.value;
  const targets = await sendBg({
    type: "LOAD_TARGETS",
    workspaceId: wid
  });
  if (targets.ok) {
    renderTargets(targets.workspaces, targets.collections, targets.workspaceId);
  }
});
btnEnrich.addEventListener("click", async () => {
  const identifier = fieldDoi.value.trim() || currentPaper.doi || currentPaper.arxiv_id || "";
  if (!identifier) {
    setBanner(saveBanner, "warning", "Enter a DOI, arXiv ID, ISBN, or PMID to enrich.");
    return;
  }
  btnEnrich.disabled = true;
  btnEnrich.textContent = "\u2026";
  setBanner(saveBanner, null);
  try {
    const res = await sendBg({ type: "ENRICH_IDENTIFIER", identifier });
    if (!res.ok || !res.draft) {
      setBanner(saveBanner, "error", res.error || "Could not enrich metadata.");
      return;
    }
    populatePaperForm({
      ...currentPaper,
      ...res.draft,
      title: res.draft.title || currentPaper.title,
      authors: res.draft.authors?.length ? res.draft.authors : currentPaper.authors,
      source_site: currentPaper.source_site,
      detected_via: Array.from(/* @__PURE__ */ new Set([...currentPaper.detected_via, "server-lookup"]))
    });
    setBanner(saveBanner, "success", "Metadata enriched from Sitasia Server.");
  } finally {
    btnEnrich.disabled = false;
    btnEnrich.textContent = "Enrich";
  }
});
saveForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  setBanner(saveBanner, null);
  const paper = readPaperFromForm();
  if (!paper.title) {
    setBanner(saveBanner, "error", "Please enter a paper title before saving.");
    fieldTitle.focus();
    return;
  }
  btnSave.disabled = true;
  btnSave.textContent = "Saving\u2026";
  try {
    const workspaceId = selectWorkspace.value || void 0;
    const collectionId = selectCollection.value || void 0;
    const result = await sendBg({
      type: "SAVE_PAPER",
      paper,
      workspaceId,
      collectionId
    });
    if (!result.ok) {
      setBanner(
        saveBanner,
        "error",
        result.error || "Failed to save reference. Check connection in Settings."
      );
      return;
    }
    await sendBg({
      type: "SAVE_SETTINGS",
      settings: {
        defaultWorkspaceId: workspaceId ?? "",
        defaultCollectionId: collectionId ?? ""
      }
    });
    currentSettings.defaultWorkspaceId = workspaceId ?? "";
    currentSettings.defaultCollectionId = collectionId ?? "";
    if (result.deduplicated) {
      setBanner(
        saveBanner,
        "warning",
        "Already in your library (matched by DOI). Collection link updated."
      );
    } else if (result.error) {
      setBanner(saveBanner, "warning", result.error);
    } else {
      const dest = result.target === "desktop" ? "Sitasia Desktop" : "Sitasia Server";
      const oaNote = result.oaPdfFetched ? " (OA PDF attached)" : "";
      setBanner(saveBanner, "success", `Saved to ${dest}${oaNote}.`);
    }
  } finally {
    btnSave.disabled = false;
    btnSave.textContent = "Save to Sitasia";
  }
});
settingsForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  setBanner(settingsBanner, null);
  const nextSettings = {
    mode: selectedMode(),
    desktopUrl: cfgDesktopUrl.value.trim() || DEFAULT_SETTINGS.desktopUrl,
    serverUrl: cfgServerUrl.value.trim() || DEFAULT_SETTINGS.serverUrl,
    apiKey: cfgApiKey.value.trim(),
    autoFetchOaPdf: cfgAutoOa.checked
  };
  if (nextSettings.mode === "server" && !nextSettings.apiKey) {
    setBanner(settingsBanner, "error", "API Key is required for Self-Hosted Server mode.");
    cfgApiKey.focus();
    return;
  }
  btnSaveSettings.disabled = true;
  btnSaveSettings.textContent = "Testing\u2026";
  try {
    const ping = await sendBg({
      type: "PING_TARGET",
      settings: nextSettings
    });
    const saved = await sendBg({
      type: "SAVE_SETTINGS",
      settings: nextSettings
    });
    if (saved?.settings) {
      currentSettings = saved.settings;
      populateSettingsForm(currentSettings);
    }
    if (!ping.ok) {
      setStatus("offline", nextSettings.mode === "desktop" ? "Desktop Offline" : "Server Error");
      setBanner(
        settingsBanner,
        "warning",
        `Settings saved, but connection failed: ${ping.error ?? "unreachable"}`
      );
      return;
    }
    const msg = ping.mode === "desktop" ? `Connected to Desktop Bridge (v${ping.version ?? "local"}) and saved.` : `Connected as ${ping.user ?? "authenticated user"} and saved.`;
    setBanner(settingsBanner, "success", msg);
    await refreshConnectionAndTargets();
  } finally {
    btnSaveSettings.disabled = false;
    btnSaveSettings.textContent = "Test & Save Settings";
  }
});
async function init() {
  const settingsRes = await sendBg({
    type: "GET_SETTINGS"
  });
  if (settingsRes?.settings) {
    currentSettings = settingsRes.settings;
  }
  populateSettingsForm(currentSettings);
  await Promise.all([extractFromActiveTab(), refreshConnectionAndTargets()]);
}
init().catch((err) => {
  setStatus("offline", "Error");
  setBanner(saveBanner, "error", err instanceof Error ? err.message : "Failed to initialize popup.");
});
