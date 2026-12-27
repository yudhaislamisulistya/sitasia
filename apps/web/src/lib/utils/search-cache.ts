import type { PaperSearchQuery, PaperSearchResponse } from '../api/types';

const CACHE_KEY = 'sitasia.paperSearchCache.v1';
const MAX_ENTRIES = 60;
const TTL_MS = 24 * 60 * 60 * 1000;

export interface CachedPaperSearchEntry {
  key: string;
  query: string;
  sources: string[];
  year_from?: number | null;
  year_to?: number | null;
  oa_only?: boolean;
  page?: number;
  limit?: number;
  saved_at: number;
  response: PaperSearchResponse;
}

export function buildPaperSearchCacheKey(input: PaperSearchQuery): string {
  const sources = [...(input.sources ?? [])].map((s) => s.trim().toLowerCase()).sort().join(',');
  return [
    input.query.trim().toLowerCase(),
    sources || 'all',
    input.year_from ?? '',
    input.year_to ?? '',
    input.oa_only ? 'oa' : 'any',
    input.limit ?? 10,
    `p${input.page ?? 1}`
  ].join('|');
}

function readAll(): CachedPaperSearchEntry[] {
  try {
    const raw = localStorage.getItem(CACHE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const now = Date.now();
    return parsed.filter(
      (entry): entry is CachedPaperSearchEntry =>
        Boolean(entry && typeof entry.key === 'string' && typeof entry.saved_at === 'number') &&
        now - entry.saved_at < TTL_MS
    );
  } catch {
    return [];
  }
}

function writeAll(entries: CachedPaperSearchEntry[]): void {
  try {
    localStorage.setItem(CACHE_KEY, JSON.stringify(entries.slice(0, MAX_ENTRIES)));
  } catch {
    // Trim aggressively when storage quota is tight
    try {
      localStorage.setItem(CACHE_KEY, JSON.stringify(entries.slice(0, 15)));
    } catch {
      // ignore unavailable storage
    }
  }
}

export function getCachedPaperSearch(input: PaperSearchQuery): CachedPaperSearchEntry | null {
  const key = buildPaperSearchCacheKey(input);
  const all = readAll();
  const match = all.find((e) => e.key === key) ?? null;
  if (match) {
    // Touch entry to keep LRU fresh
    const reordered = [match, ...all.filter((e) => e.key !== key)];
    writeAll(reordered);
  }
  return match;
}

export function setCachedPaperSearch(input: PaperSearchQuery, response: PaperSearchResponse): void {
  const key = buildPaperSearchCacheKey(input);
  const entry: CachedPaperSearchEntry = {
    key,
    query: input.query.trim(),
    sources: input.sources ?? [],
    year_from: input.year_from ?? null,
    year_to: input.year_to ?? null,
    oa_only: Boolean(input.oa_only),
    page: input.page ?? 1,
    limit: input.limit ?? 10,
    saved_at: Date.now(),
    response: { ...response, cached: true }
  };
  const rest = readAll().filter((e) => e.key !== key);
  writeAll([entry, ...rest]);
}

export function listCachedPaperSearchQueries(): CachedPaperSearchEntry[] {
  return readAll().sort((a, b) => b.saved_at - a.saved_at);
}

export function getPaperSearchCacheStats(): { count: number; bytes: number } {
  try {
    const raw = localStorage.getItem(CACHE_KEY) ?? '';
    return {
      count: readAll().length,
      bytes: raw.length
    };
  } catch {
    return { count: 0, bytes: 0 };
  }
}

export function clearPaperSearchCache(): void {
  try {
    localStorage.removeItem(CACHE_KEY);
  } catch {
    // ignore
  }
}
