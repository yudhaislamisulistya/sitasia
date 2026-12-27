import { getExtApi } from "./browser-ext.ts";
import {
  DEFAULT_SETTINGS,
  type ConnectorSettings,
  type EnrichResult,
  type PingResult,
  type SaveResult,
  type ScrapedPaper,
  type TargetCollection,
  type TargetsResult,
  type TargetWorkspace,
} from "./types.ts";

const SETTINGS_STORAGE_KEY = "sitasia_connector_settings";
const REQUEST_TIMEOUT_MS = 10_000;

export function normalizeBaseUrl(raw: string, fallback: string): string {
  const trimmed = (raw || fallback).trim().replace(/\/+$/, "");
  if (!trimmed) return fallback;
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  return `http://${trimmed}`;
}

export async function loadSettings(): Promise<ConnectorSettings> {
  const api = getExtApi();
  const data = await api.storage.local.get(SETTINGS_STORAGE_KEY);
  const stored = (data[SETTINGS_STORAGE_KEY] ?? {}) as Partial<ConnectorSettings>;
  return {
    mode: stored.mode === "server" ? "server" : "desktop",
    desktopUrl: normalizeBaseUrl(stored.desktopUrl ?? "", DEFAULT_SETTINGS.desktopUrl),
    serverUrl: normalizeBaseUrl(stored.serverUrl ?? "", DEFAULT_SETTINGS.serverUrl),
    apiKey: (stored.apiKey ?? "").trim(),
    defaultWorkspaceId: (stored.defaultWorkspaceId ?? "").trim(),
    defaultCollectionId: (stored.defaultCollectionId ?? "").trim(),
    autoFetchOaPdf: stored.autoFetchOaPdf !== false,
  };
}

export async function saveSettings(
  patch: Partial<ConnectorSettings>,
): Promise<ConnectorSettings> {
  const current = await loadSettings();
  const next: ConnectorSettings = {
    mode: patch.mode === "server" ? "server" : patch.mode === "desktop" ? "desktop" : current.mode,
    desktopUrl: normalizeBaseUrl(patch.desktopUrl ?? current.desktopUrl, DEFAULT_SETTINGS.desktopUrl),
    serverUrl: normalizeBaseUrl(patch.serverUrl ?? current.serverUrl, DEFAULT_SETTINGS.serverUrl),
    apiKey: (patch.apiKey ?? current.apiKey).trim(),
    defaultWorkspaceId: (patch.defaultWorkspaceId ?? current.defaultWorkspaceId).trim(),
    defaultCollectionId: (patch.defaultCollectionId ?? current.defaultCollectionId).trim(),
    autoFetchOaPdf:
      typeof patch.autoFetchOaPdf === "boolean"
        ? patch.autoFetchOaPdf
        : current.autoFetchOaPdf !== false,
  };
  const api = getExtApi();
  await api.storage.local.set({ [SETTINGS_STORAGE_KEY]: next });
  return next;
}

function buildHeaders(settings: ConnectorSettings, hasBody = false): Record<string, string> {
  const headers: Record<string, string> = {
    Accept: "application/json",
  };
  if (hasBody) {
    headers["Content-Type"] = "application/json";
  }
  if (settings.mode === "server" && settings.apiKey) {
    headers.Authorization = `Bearer ${settings.apiKey}`;
  }
  return headers;
}

async function fetchWithTimeout(url: string, init: RequestInit): Promise<Response> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
  try {
    return await fetch(url, { ...init, signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}

async function readErrorMessage(resp: Response): Promise<string> {
  const text = await resp.text().catch(() => "");
  if (!text) return `HTTP ${resp.status} ${resp.statusText}`;
  try {
    const parsed = JSON.parse(text) as { error?: string; message?: string };
    if (typeof parsed.error === "string" && parsed.error) return parsed.error;
    if (typeof parsed.message === "string" && parsed.message) return parsed.message;
  } catch {
    // Plain text error body
  }
  return text.length > 180 ? `${text.slice(0, 180)}…` : text;
}

export async function pingTarget(settings: ConnectorSettings): Promise<PingResult> {
  try {
    if (settings.mode === "desktop") {
      const url = `${normalizeBaseUrl(settings.desktopUrl, DEFAULT_SETTINGS.desktopUrl)}/ping`;
      const resp = await fetchWithTimeout(url, {
        method: "GET",
        headers: buildHeaders(settings),
      });
      if (!resp.ok) {
        return {
          ok: false,
          mode: "desktop",
          service: "Sitasia Desktop Bridge",
          error: await readErrorMessage(resp),
        };
      }
      const data = (await resp.json()) as { service?: string; version?: string };
      return {
        ok: true,
        mode: "desktop",
        service: data.service ?? "sitasia-desktop-bridge",
        version: data.version,
      };
    }

    if (!settings.apiKey) {
      return {
        ok: false,
        mode: "server",
        service: "Sitasia Server",
        error: "API Key is required for Self-Hosted Server mode.",
      };
    }
    const url = `${normalizeBaseUrl(settings.serverUrl, DEFAULT_SETTINGS.serverUrl)}/api/v1/auth/me`;
    const resp = await fetchWithTimeout(url, {
      method: "GET",
      headers: buildHeaders(settings),
    });
    if (!resp.ok) {
      return {
        ok: false,
        mode: "server",
        service: "Sitasia Server",
        error: await readErrorMessage(resp),
      };
    }
    const user = (await resp.json()) as { display_name?: string; username?: string; email?: string };
    return {
      ok: true,
      mode: "server",
      service: "sitasia-server",
      user: user.display_name || user.username || user.email || "Authenticated",
    };
  } catch (err) {
    const msg =
      err instanceof Error
        ? err.name === "AbortError"
          ? "Connection timed out."
          : err.message
        : "Network error";
    return {
      ok: false,
      mode: settings.mode,
      service: settings.mode === "desktop" ? "Sitasia Desktop Bridge" : "Sitasia Server",
      error: msg,
    };
  }
}

export async function loadTargets(
  settings: ConnectorSettings,
  preferredWorkspaceId?: string,
): Promise<TargetsResult> {
  const base =
    settings.mode === "desktop"
      ? normalizeBaseUrl(settings.desktopUrl, DEFAULT_SETTINGS.desktopUrl)
      : `${normalizeBaseUrl(settings.serverUrl, DEFAULT_SETTINGS.serverUrl)}/api/v1`;

  const wsResp = await fetchWithTimeout(`${base}/workspaces`, {
    method: "GET",
    headers: buildHeaders(settings),
  });
  if (!wsResp.ok) {
    throw new Error(await readErrorMessage(wsResp));
  }
  const workspaces = (await wsResp.json()) as TargetWorkspace[];
  if (workspaces.length === 0) {
    return { workspaces: [], collections: [], workspaceId: "" };
  }

  const wanted = preferredWorkspaceId || settings.defaultWorkspaceId;
  const activeWs = workspaces.find((w) => w.id === wanted) ?? workspaces[0];

  const colUrl =
    settings.mode === "desktop"
      ? `${base}/collections?workspace_id=${encodeURIComponent(activeWs.id)}`
      : `${base}/workspaces/${encodeURIComponent(activeWs.id)}/collections`;

  const colResp = await fetchWithTimeout(colUrl, {
    method: "GET",
    headers: buildHeaders(settings),
  });
  const collections = colResp.ok ? ((await colResp.json()) as TargetCollection[]) : [];

  return {
    workspaces,
    collections,
    workspaceId: activeWs.id,
  };
}

export async function savePaper(
  settings: ConnectorSettings,
  paper: ScrapedPaper,
  workspaceId?: string,
  collectionId?: string,
): Promise<SaveResult> {
  try {
    const cleanTitle = paper.title.trim();
    if (!cleanTitle) {
      return { ok: false, target: settings.mode, error: "Title cannot be empty." };
    }

    if (settings.mode === "desktop") {
      const base = normalizeBaseUrl(settings.desktopUrl, DEFAULT_SETTINGS.desktopUrl);
      const payload = {
        workspace_id: workspaceId || settings.defaultWorkspaceId || undefined,
        collection_id: collectionId || settings.defaultCollectionId || undefined,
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
        auto_fetch_oa_pdf: settings.autoFetchOaPdf !== false,
      };
      const resp = await fetchWithTimeout(`${base}/connector/save`, {
        method: "POST",
        headers: buildHeaders(settings, true),
        body: JSON.stringify(payload),
      });
      if (!resp.ok) {
        return { ok: false, target: "desktop", error: await readErrorMessage(resp) };
      }
      const data = (await resp.json()) as { item?: { id?: string; title?: string }; deduplicated?: boolean };
      return {
        ok: true,
        target: "desktop",
        itemId: data.item?.id,
        title: data.item?.title ?? cleanTitle,
        deduplicated: Boolean(data.deduplicated),
      };
    }

    // Self-hosted Sitasia Server mode
    if (!settings.apiKey) {
      return {
        ok: false,
        target: "server",
        error: "API Key is required for Self-Hosted Server mode.",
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
      abstract_text: paper.abstract_text,
    };

    const resp = await fetchWithTimeout(`${base}/workspaces/${encodeURIComponent(targetWid)}/items`, {
      method: "POST",
      headers: buildHeaders(settings, true),
      body: JSON.stringify(draft),
    });
    if (!resp.ok) {
      return { ok: false, target: "server", error: await readErrorMessage(resp) };
    }
    const item = (await resp.json()) as { id: string; title?: string };

    const targetCid = collectionId || settings.defaultCollectionId;
    if (targetCid && item.id) {
      const colResp = await fetchWithTimeout(
        `${base}/workspaces/${encodeURIComponent(targetWid)}/collections/${encodeURIComponent(targetCid)}/items/${encodeURIComponent(item.id)}`,
        {
          method: "POST",
          headers: buildHeaders(settings, false),
        },
      );
      if (!colResp.ok && colResp.status !== 204) {
        return {
          ok: true,
          target: "server",
          itemId: item.id,
          title: item.title ?? cleanTitle,
          error: `Saved item, but could not add to collection: ${await readErrorMessage(colResp)}`,
        };
      }
    }

    let oaPdfFetched = false;
    if (
      settings.autoFetchOaPdf !== false &&
      item.id &&
      Boolean(paper.doi?.trim() || paper.arxiv_id?.trim())
    ) {
      try {
        const oaResp = await fetchWithTimeout(
          `${base}/workspaces/${encodeURIComponent(targetWid)}/items/${encodeURIComponent(item.id)}/attachments/fetch-oa`,
          {
            method: "POST",
            headers: buildHeaders(settings, false),
          },
        );
        if (oaResp.ok) oaPdfFetched = true;
      } catch {
        // Best-effort OA PDF fetch never fails paper saving.
      }
    }

    return {
      ok: true,
      target: "server",
      itemId: item.id,
      title: item.title ?? cleanTitle,
      deduplicated: false,
      oaPdfFetched,
    };
  } catch (err) {
    const msg =
      err instanceof Error
        ? err.name === "AbortError"
          ? "Request timed out."
          : err.message
        : "Network error";
    return { ok: false, target: settings.mode, error: msg };
  }
}

export async function enrichIdentifier(
  settings: ConnectorSettings,
  identifier: string,
): Promise<EnrichResult> {
  if (settings.mode !== "server") {
    return {
      ok: false,
      error: "Identifier enrichment uses your Self-Hosted Sitasia Server.",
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
      body: JSON.stringify({ identifier: trimmed }),
    });
    if (!resp.ok) {
      return { ok: false, error: await readErrorMessage(resp) };
    }
    const draft = (await resp.json()) as Partial<ScrapedPaper>;
    return { ok: true, draft };
  } catch (err) {
    return {
      ok: false,
      error: err instanceof Error ? err.message : "Lookup request failed.",
    };
  }
}
