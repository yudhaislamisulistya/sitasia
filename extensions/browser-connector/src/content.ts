import { getExtApi } from "./browser-ext.ts";
import { extractMetadataFromDocument } from "./scraper.ts";
import type { ConnectorRequest } from "./types.ts";

const GLOBAL_FLAG = "__sitasiaConnectorListenerRegistered";
const win = globalThis as unknown as Record<string, boolean>;

if (!win[GLOBAL_FLAG]) {
  win[GLOBAL_FLAG] = true;
  const ext = getExtApi();

  ext.runtime.onMessage.addListener((message, _sender, sendResponse) => {
    const req = message as ConnectorRequest | undefined;
    if (req?.type !== "EXTRACT_METADATA") {
      return false;
    }
    const paper = extractMetadataFromDocument(document, window.location.href);
    sendResponse({ ok: true, paper });
    return false;
  });
}
