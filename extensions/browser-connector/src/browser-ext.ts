export interface ExtTab {
  id?: number;
  url?: string;
  title?: string;
}

export interface ExtStorageArea {
  get(keys?: string | string[] | Record<string, unknown> | null): Promise<Record<string, unknown>>;
  set(items: Record<string, unknown>): Promise<void>;
}

export interface ExtRuntimeMessageSender {
  tab?: ExtTab;
  id?: string;
}

export interface ExtBrowserApi {
  storage: {
    local: ExtStorageArea;
    sync?: ExtStorageArea;
  };
  runtime: {
    lastError?: { message?: string };
    sendMessage<T = unknown>(message: unknown): Promise<T>;
    onMessage: {
      addListener(
        listener: (
          message: unknown,
          sender: ExtRuntimeMessageSender,
          sendResponse: (response?: unknown) => void,
        ) => boolean | Promise<unknown> | void,
      ): void;
    };
  };
  tabs: {
    query(queryInfo: { active?: boolean; currentWindow?: boolean }): Promise<ExtTab[]>;
    sendMessage<T = unknown>(tabId: number, message: unknown): Promise<T>;
  };
  scripting?: {
    executeScript<T = unknown>(injection: {
      target: { tabId: number };
      func?: (...args: unknown[]) => T;
      files?: string[];
    }): Promise<Array<{ result?: T }>>;
  };
}

interface RawCallbackStorageArea {
  get(
    keys: string | string[] | Record<string, unknown> | null | undefined,
    cb: (items: Record<string, unknown>) => void,
  ): void;
  set(items: Record<string, unknown>, cb?: () => void): void;
}

interface RawChromeApi {
  storage: {
    local: RawCallbackStorageArea;
    sync?: RawCallbackStorageArea;
  };
  runtime: {
    lastError?: { message?: string };
    sendMessage(message: unknown, cb?: (response: unknown) => void): unknown;
    onMessage: ExtBrowserApi["runtime"]["onMessage"];
  };
  tabs: {
    query(
      queryInfo: { active?: boolean; currentWindow?: boolean },
      cb?: (tabs: ExtTab[]) => void,
    ): unknown;
    sendMessage(tabId: number, message: unknown, cb?: (response: unknown) => void): unknown;
  };
  scripting?: ExtBrowserApi["scripting"];
}

function getRawGlobal(): {
  browser?: ExtBrowserApi;
  chrome?: RawChromeApi;
} {
  return globalThis as unknown as {
    browser?: ExtBrowserApi;
    chrome?: RawChromeApi;
  };
}

/**
 * Returns true when running inside Firefox WebExtensions (`globalThis.browser`),
 * where Promise-based APIs and Promise-returning `onMessage` listeners are native.
 */
export function hasNativeBrowserApi(): boolean {
  const g = getRawGlobal();
  return typeof g.browser !== "undefined" && Boolean(g.browser?.runtime);
}

/**
 * Unified cross-browser Promise API wrapper for Chrome, Edge, and Firefox MV3.
 */
export function getExtApi(): ExtBrowserApi {
  const g = getRawGlobal();
  if (g.browser && g.browser.runtime) {
    return g.browser;
  }

  const c = g.chrome;
  if (!c || !c.runtime) {
    throw new Error("Browser extension API is unavailable in this context.");
  }

  const checkErr = (reject: (err: Error) => void): boolean => {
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
        get: (keys) =>
          new Promise((resolve, reject) => {
            c.storage.local.get(keys ?? null, (items) => {
              if (!checkErr(reject)) resolve(items ?? {});
            });
          }),
        set: (items) =>
          new Promise((resolve, reject) => {
            c.storage.local.set(items, () => {
              if (!checkErr(reject)) resolve();
            });
          }),
      },
      sync: c.storage.sync
        ? {
            get: (keys) =>
              new Promise((resolve, reject) => {
                c.storage.sync!.get(keys ?? null, (items) => {
                  if (!checkErr(reject)) resolve(items ?? {});
                });
              }),
            set: (items) =>
              new Promise((resolve, reject) => {
                c.storage.sync!.set(items, () => {
                  if (!checkErr(reject)) resolve();
                });
              }),
          }
        : undefined,
    },
    runtime: {
      get lastError() {
        return c.runtime.lastError;
      },
      sendMessage: <T = unknown>(message: unknown) =>
        new Promise<T>((resolve, reject) => {
          c.runtime.sendMessage(message, (response) => {
            if (!checkErr(reject)) resolve(response as T);
          });
        }),
      onMessage: c.runtime.onMessage,
    },
    tabs: {
      query: (queryInfo) =>
        new Promise((resolve, reject) => {
          c.tabs.query(queryInfo, (tabs) => {
            if (!checkErr(reject)) resolve(tabs ?? []);
          });
        }),
      sendMessage: <T = unknown>(tabId: number, message: unknown) =>
        new Promise<T>((resolve, reject) => {
          c.tabs.sendMessage(tabId, message, (response) => {
            if (!checkErr(reject)) resolve(response as T);
          });
        }),
    },
    scripting: c.scripting,
  };
}
