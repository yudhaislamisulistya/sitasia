import { getExtApi } from "./browser-ext.ts";
import {
  formatAuthorsInput,
  normalizeArxivId,
  normalizeDoi,
  parseAuthorsInput,
} from "./scraper.ts";
import {
  DEFAULT_SETTINGS,
  type ConnectorMode,
  type ConnectorRequest,
  type ConnectorSettings,
  type CslItemType,
  type EnrichResult,
  type PingResult,
  type SaveResult,
  type ScrapedPaper,
  type TargetCollection,
  type TargetsResult,
} from "./types.ts";

const ext = getExtApi();

function el<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`Missing popup element #${id}`);
  return node as T;
}

const statusBadge = el<HTMLDivElement>("status-badge");
const statusLabel = el<HTMLSpanElement>("status-label");
const tabSave = el<HTMLButtonElement>("tab-save");
const tabSettings = el<HTMLButtonElement>("tab-settings");
const panelSave = el<HTMLElement>("panel-save");
const panelSettings = el<HTMLElement>("panel-settings");

const sourceSiteEl = el<HTMLSpanElement>("source-site");
const detectedViaEl = el<HTMLSpanElement>("detected-via");
const saveForm = el<HTMLFormElement>("save-form");
const fieldTitle = el<HTMLTextAreaElement>("field-title");
const fieldAuthors = el<HTMLInputElement>("field-authors");
const fieldYear = el<HTMLInputElement>("field-year");
const fieldType = el<HTMLSelectElement>("field-type");
const fieldVenue = el<HTMLInputElement>("field-venue");
const fieldDoi = el<HTMLInputElement>("field-doi");
const btnEnrich = el<HTMLButtonElement>("btn-enrich");
const selectWorkspace = el<HTMLSelectElement>("select-workspace");
const selectCollection = el<HTMLSelectElement>("select-collection");
const saveBanner = el<HTMLDivElement>("save-banner");
const btnSave = el<HTMLButtonElement>("btn-save");

const settingsForm = el<HTMLFormElement>("settings-form");
const groupDesktop = el<HTMLDivElement>("group-desktop");
const groupServer = el<HTMLDivElement>("group-server");
const cfgDesktopUrl = el<HTMLInputElement>("cfg-desktop-url");
const cfgServerUrl = el<HTMLInputElement>("cfg-server-url");
const cfgApiKey = el<HTMLInputElement>("cfg-api-key");
const cfgAutoOa = el<HTMLInputElement>("cfg-auto-oa");
const btnToggleKey = el<HTMLButtonElement>("btn-toggle-key");
const settingsBanner = el<HTMLDivElement>("settings-banner");
const btnSaveSettings = el<HTMLButtonElement>("btn-save-settings");

let currentSettings: ConnectorSettings = { ...DEFAULT_SETTINGS };
let currentPaper: ScrapedPaper = {
  item_type: "article-journal",
  title: "",
  authors: [],
  source_site: "Web Page",
  detected_via: [],
};

async function sendBg<T>(req: ConnectorRequest): Promise<T> {
  return await ext.runtime.sendMessage<T>(req);
}

function setBanner(
  node: HTMLDivElement,
  kind: "success" | "warning" | "error" | null,
  message = "",
): void {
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

function setStatus(kind: "checking" | "online" | "offline", label: string): void {
  statusBadge.className = `status-badge status-${kind}`;
  statusLabel.textContent = label;
}

function switchTab(target: "save" | "settings"): void {
  const isSave = target === "save";
  tabSave.classList.toggle("active", isSave);
  tabSave.setAttribute("aria-selected", String(isSave));
  tabSettings.classList.toggle("active", !isSave);
  tabSettings.setAttribute("aria-selected", String(!isSave));
  panelSave.hidden = !isSave;
  panelSettings.hidden = isSave;
}

function selectedMode(): ConnectorMode {
  const checked = settingsForm.querySelector('input[name="mode"]:checked') as HTMLInputElement | null;
  return checked?.value === "server" ? "server" : "desktop";
}

function syncModeVisibility(mode: ConnectorMode): void {
  groupDesktop.hidden = mode !== "desktop";
  groupServer.hidden = mode !== "server";
  btnEnrich.hidden = mode !== "server";
}

function populateSettingsForm(settings: ConnectorSettings): void {
  const radio = settingsForm.querySelector(
    `input[name="mode"][value="${settings.mode}"]`,
  ) as HTMLInputElement | null;
  if (radio) radio.checked = true;
  cfgDesktopUrl.value = settings.desktopUrl;
  cfgServerUrl.value = settings.serverUrl;
  cfgApiKey.value = settings.apiKey;
  cfgAutoOa.checked = settings.autoFetchOaPdf !== false;
  syncModeVisibility(settings.mode);
}

function populatePaperForm(paper: ScrapedPaper): void {
  currentPaper = { ...paper };
  sourceSiteEl.textContent = paper.source_site || "Web Page";
  detectedViaEl.textContent =
    paper.detected_via.length > 0 ? paper.detected_via.join(" · ") : "manual";
  fieldTitle.value = paper.title || "";
  fieldAuthors.value = formatAuthorsInput(paper.authors || []);
  fieldYear.value = paper.year ? String(paper.year) : "";
  fieldType.value = paper.item_type || "webpage";
  fieldVenue.value = paper.venue || "";
  fieldDoi.value = paper.doi || (paper.arxiv_id ? `arXiv:${paper.arxiv_id}` : paper.isbn || "");
}

function readPaperFromForm(): ScrapedPaper {
  const rawYear = fieldYear.value.trim();
  const parsedYear = rawYear ? Number.parseInt(rawYear, 10) : undefined;
  const rawId = fieldDoi.value.trim();
  const doi = normalizeDoi(rawId) ?? currentPaper.doi;
  const arxivId = !normalizeDoi(rawId) && /arxiv/i.test(rawId)
    ? normalizeArxivId(rawId)
    : currentPaper.arxiv_id;

  return {
    ...currentPaper,
    title: fieldTitle.value.trim(),
    authors: parseAuthorsInput(fieldAuthors.value),
    year: parsedYear && !Number.isNaN(parsedYear) ? parsedYear : undefined,
    item_type: (fieldType.value as CslItemType) || currentPaper.item_type || "webpage",
    venue: fieldVenue.value.trim() || undefined,
    doi: doi || undefined,
    arxiv_id: arxivId || undefined,
  };
}

function renderTargets(
  workspaces: TargetsResult["workspaces"],
  collections: TargetCollection[],
  activeWorkspaceId: string,
  preferredCollectionId?: string,
): void {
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

  const byParent = new Map<string | null, TargetCollection[]>();
  for (const col of collections) {
    const key = col.parent_id ?? null;
    const list = byParent.get(key) ?? [];
    list.push(col);
    byParent.set(key, list);
  }

  const appendTree = (parentId: string | null, depth: number): void => {
    const kids = byParent.get(parentId) ?? [];
    for (const col of kids) {
      const opt = document.createElement("option");
      opt.value = col.id;
      const indent = depth > 0 ? `${"  ".repeat(depth)}↳ ` : "";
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

async function refreshConnectionAndTargets(workspaceId?: string): Promise<boolean> {
  setStatus("checking", "Checking…");
  syncModeVisibility(currentSettings.mode);

  const ping = await sendBg<PingResult>({ type: "PING_TARGET" });
  if (!ping.ok) {
    const label = currentSettings.mode === "desktop" ? "Desktop Offline" : "Server Error";
    setStatus("offline", label);
    renderTargets([], [], "");
    return false;
  }

  const onlineText =
    currentSettings.mode === "desktop"
      ? `Desktop v${ping.version ?? "local"}`
      : ping.user
        ? `Server · ${ping.user}`
        : "Server Online";
  setStatus("online", onlineText);

  const targets = await sendBg<TargetsResult & { ok: boolean; error?: string }>({
    type: "LOAD_TARGETS",
    workspaceId,
  });
  if (targets.ok) {
    renderTargets(
      targets.workspaces,
      targets.collections,
      targets.workspaceId,
      currentSettings.defaultCollectionId,
    );
  }
  return true;
}

async function extractFromActiveTab(): Promise<void> {
  const tabs = await ext.tabs.query({ active: true, currentWindow: true });
  const activeTab = tabs[0];
  if (!activeTab?.id) {
    populatePaperForm({
      item_type: "webpage",
      title: "",
      authors: [],
      source_site: "Manual Entry",
      detected_via: [],
    });
    return;
  }

  if (activeTab.url && /^(chrome|edge|about|moz-extension|chrome-extension):/i.test(activeTab.url)) {
    populatePaperForm({
      item_type: "webpage",
      title: "",
      authors: [],
      source_site: "Browser Page",
      detected_via: [],
    });
    setBanner(saveBanner, "warning", "Open an academic article page or fill in metadata manually.");
    return;
  }

  try {
    const res = await ext.tabs.sendMessage<{ ok: boolean; paper?: ScrapedPaper }>(activeTab.id, {
      type: "EXTRACT_METADATA",
    });
    if (res?.paper) {
      populatePaperForm(res.paper);
      return;
    }
  } catch {
    // Content script was not present yet (e.g. tab opened prior to install) — inject & retry
    if (ext.scripting) {
      try {
        await ext.scripting.executeScript({
          target: { tabId: activeTab.id },
          files: ["scripts/content.js"],
        });
        const retry = await ext.tabs.sendMessage<{ ok: boolean; paper?: ScrapedPaper }>(
          activeTab.id,
          { type: "EXTRACT_METADATA" },
        );
        if (retry?.paper) {
          populatePaperForm(retry.paper);
          return;
        }
      } catch {
        // Fall through to tab title/URL fallback
      }
    }
  }

  populatePaperForm({
    item_type: "webpage",
    title: activeTab.title || "",
    authors: [],
    url: activeTab.url,
    source_site: "Tab Fallback",
    detected_via: ["tab-title"],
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
  const targets = await sendBg<TargetsResult & { ok: boolean }>({
    type: "LOAD_TARGETS",
    workspaceId: wid,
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
  btnEnrich.textContent = "…";
  setBanner(saveBanner, null);
  try {
    const res = await sendBg<EnrichResult>({ type: "ENRICH_IDENTIFIER", identifier });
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
      detected_via: Array.from(new Set([...currentPaper.detected_via, "server-lookup"])),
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
  btnSave.textContent = "Saving…";
  try {
    const workspaceId = selectWorkspace.value || undefined;
    const collectionId = selectCollection.value || undefined;

    const result = await sendBg<SaveResult>({
      type: "SAVE_PAPER",
      paper,
      workspaceId,
      collectionId,
    });

    if (!result.ok) {
      setBanner(
        saveBanner,
        "error",
        result.error || "Failed to save reference. Check connection in Settings.",
      );
      return;
    }

    // Remember user's last chosen workspace/collection silently
    await sendBg({
      type: "SAVE_SETTINGS",
      settings: {
        defaultWorkspaceId: workspaceId ?? "",
        defaultCollectionId: collectionId ?? "",
      },
    });
    currentSettings.defaultWorkspaceId = workspaceId ?? "";
    currentSettings.defaultCollectionId = collectionId ?? "";

    if (result.deduplicated) {
      setBanner(
        saveBanner,
        "warning",
        "Already in your library (matched by DOI). Collection link updated.",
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

  const nextSettings: Partial<ConnectorSettings> = {
    mode: selectedMode(),
    desktopUrl: cfgDesktopUrl.value.trim() || DEFAULT_SETTINGS.desktopUrl,
    serverUrl: cfgServerUrl.value.trim() || DEFAULT_SETTINGS.serverUrl,
    apiKey: cfgApiKey.value.trim(),
    autoFetchOaPdf: cfgAutoOa.checked,
  };

  if (nextSettings.mode === "server" && !nextSettings.apiKey) {
    setBanner(settingsBanner, "error", "API Key is required for Self-Hosted Server mode.");
    cfgApiKey.focus();
    return;
  }

  btnSaveSettings.disabled = true;
  btnSaveSettings.textContent = "Testing…";
  try {
    const ping = await sendBg<PingResult>({
      type: "PING_TARGET",
      settings: nextSettings,
    });
    const saved = await sendBg<{ ok: boolean; settings: ConnectorSettings }>({
      type: "SAVE_SETTINGS",
      settings: nextSettings,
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
        `Settings saved, but connection failed: ${ping.error ?? "unreachable"}`,
      );
      return;
    }

    const msg =
      ping.mode === "desktop"
        ? `Connected to Desktop Bridge (v${ping.version ?? "local"}) and saved.`
        : `Connected as ${ping.user ?? "authenticated user"} and saved.`;
    setBanner(settingsBanner, "success", msg);
    await refreshConnectionAndTargets();
  } finally {
    btnSaveSettings.disabled = false;
    btnSaveSettings.textContent = "Test & Save Settings";
  }
});

async function init(): Promise<void> {
  const settingsRes = await sendBg<{ ok: boolean; settings?: ConnectorSettings }>({
    type: "GET_SETTINGS",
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
