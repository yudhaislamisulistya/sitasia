import {
  enrichIdentifier,
  loadSettings,
  loadTargets,
  pingTarget,
  savePaper,
  saveSettings,
} from "./api.ts";
import { getExtApi, hasNativeBrowserApi } from "./browser-ext.ts";
import type { ConnectorRequest, ConnectorSettings } from "./types.ts";

const ext = getExtApi();

function mergeSettings(
  base: ConnectorSettings,
  override?: Partial<ConnectorSettings>,
): ConnectorSettings {
  if (!override) return base;
  return {
    mode: override.mode === "server" ? "server" : override.mode === "desktop" ? "desktop" : base.mode,
    desktopUrl: (override.desktopUrl ?? base.desktopUrl).trim() || base.desktopUrl,
    serverUrl: (override.serverUrl ?? base.serverUrl).trim() || base.serverUrl,
    apiKey: (override.apiKey ?? base.apiKey).trim(),
    defaultWorkspaceId: (override.defaultWorkspaceId ?? base.defaultWorkspaceId).trim(),
    defaultCollectionId: (override.defaultCollectionId ?? base.defaultCollectionId).trim(),
    autoFetchOaPdf:
      typeof override.autoFetchOaPdf === "boolean"
        ? override.autoFetchOaPdf
        : base.autoFetchOaPdf !== false,
  };
}

async function handleRequest(req: ConnectorRequest): Promise<unknown> {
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
          error: err instanceof Error ? err.message : "Failed to load targets.",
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
  const req = message as ConnectorRequest | undefined;
  if (!req || !req.type || req.type === "EXTRACT_METADATA") {
    return false;
  }

  const task = handleRequest(req).catch((err) => ({
    ok: false,
    error: err instanceof Error ? err.message : "Unexpected worker error.",
  }));

  if (hasNativeBrowserApi()) {
    return task;
  }

  task.then((result) => sendResponse(result));
  return true;
});
