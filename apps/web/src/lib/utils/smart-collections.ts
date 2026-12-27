import type { Author, Item, SmartCollection } from '../api/types';

export interface SmartMatchContext {
  pdfItemIds: Set<string>;
  tagItemIds: Record<string, string[]>;
  collectionItemIds: Record<string, string[]>;
}

function normalizeForMatch(raw: string): string {
  return raw
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();
}

function formatAuthorsForSearch(authors: Author[]): string {
  return (authors ?? [])
    .map((a) => a.literal || [a.given, a.family].filter(Boolean).join(' '))
    .filter(Boolean)
    .join(' ');
}

function extractScopeText(
  item: Item,
  scope: SmartCollection['search_scope'] = 'title_abstract'
): string {
  switch (scope) {
    case 'title_only':
      return item.title;
    case 'all_metadata':
      return [
        item.title,
        item.abstract_text ?? '',
        formatAuthorsForSearch(item.authors),
        item.venue ?? '',
        item.publisher ?? '',
        item.doi ?? '',
        item.citation_key
      ].join(' ');
    case 'title_abstract':
    default:
      return [item.title, item.abstract_text ?? '', item.venue ?? ''].join(' ');
  }
}

function tokenizeNormalized(normalized: string): string[] {
  return normalized.split(' ').filter((tok) => tok.length > 0);
}

/** Return true when a Smart Collection rule defines at least one explicit filter criterion. */
export function hasExplicitSmartCriteria(rule: Omit<SmartCollection, 'id'>): boolean {
  return Boolean(
    rule.query?.trim() ||
      rule.item_type ||
      rule.year_from != null ||
      rule.year_to != null ||
      rule.tag_id ||
      rule.collection_id ||
      rule.is_favorite ||
      rule.unread_only ||
      rule.has_doi ||
      rule.has_pdf
  );
}

type ScopeKey = 'title_only' | 'title_abstract' | 'all_metadata';

const normalizedScopeCache = new WeakMap<Item, Partial<Record<ScopeKey, string>>>();
const scopeTokenCache = new WeakMap<Item, Partial<Record<ScopeKey, Set<string>>>>();

function getNormalizedScopeText(item: Item, scope: ScopeKey): string {
  let entry = normalizedScopeCache.get(item);
  if (!entry) {
    entry = {};
    normalizedScopeCache.set(item, entry);
  }
  const cached = entry[scope];
  if (cached !== undefined) return cached;
  const computed = normalizeForMatch(extractScopeText(item, scope));
  entry[scope] = computed;
  return computed;
}

function getScopeTokenSet(item: Item, scope: ScopeKey): Set<string> {
  let entry = scopeTokenCache.get(item);
  if (!entry) {
    entry = {};
    scopeTokenCache.set(item, entry);
  }
  const cached = entry[scope];
  if (cached) return cached;
  const computed = new Set(tokenizeNormalized(getNormalizedScopeText(item, scope)));
  entry[scope] = computed;
  return computed;
}

export interface CompiledSmartRule {
  item_type?: SmartCollection['item_type'];
  year_from?: number | null;
  year_to?: number | null;
  is_favorite?: boolean;
  unread_only?: boolean;
  has_doi?: boolean;
  has_pdf?: boolean;
  tagIdSet: Set<string> | null;
  collectionIdSet: Set<string> | null;
  hasQuery: boolean;
  needle: string;
  paddedNeedle: string;
  queryTokens: string[];
  mode: 'phrase' | 'all_words' | 'any_word';
  scope: ScopeKey;
}

/** Precompile a Smart Collection rule once before filtering many items. */
export function compileSmartRule(
  rule: Omit<SmartCollection, 'id'>,
  ctx: SmartMatchContext
): CompiledSmartRule {
  const explicit = hasExplicitSmartCriteria(rule);
  const effectiveQuery = explicit ? rule.query?.trim() ?? '' : rule.name?.trim() ?? '';
  const needle = effectiveQuery ? normalizeForMatch(effectiveQuery) : '';
  const mode = explicit ? rule.match_mode ?? 'phrase' : 'phrase';
  const scope: ScopeKey = rule.search_scope ?? 'title_abstract';

  return {
    item_type: rule.item_type,
    year_from: rule.year_from,
    year_to: rule.year_to,
    is_favorite: rule.is_favorite,
    unread_only: rule.unread_only,
    has_doi: rule.has_doi,
    has_pdf: rule.has_pdf,
    tagIdSet: rule.tag_id ? new Set(ctx.tagItemIds[rule.tag_id] ?? []) : null,
    collectionIdSet: rule.collection_id ? new Set(ctx.collectionItemIds[rule.collection_id] ?? []) : null,
    hasQuery: Boolean(effectiveQuery),
    needle,
    paddedNeedle: needle ? ` ${needle} ` : '',
    queryTokens: needle && mode !== 'phrase' ? tokenizeNormalized(needle) : [],
    mode,
    scope
  };
}

/** Fast evaluation against a precompiled rule using WeakMap-cached normalized item text. */
export function evaluateCompiledSmartRule(
  item: Item,
  compiled: CompiledSmartRule,
  pdfItemIds: Set<string>
): boolean {
  if (compiled.item_type && item.item_type !== compiled.item_type) return false;
  if (compiled.year_from != null && (item.year == null || item.year < compiled.year_from)) return false;
  if (compiled.year_to != null && (item.year == null || item.year > compiled.year_to)) return false;
  if (compiled.is_favorite && !item.is_favorite) return false;
  if (compiled.unread_only && item.is_read) return false;
  if (compiled.has_doi && !item.doi?.trim()) return false;
  if (compiled.has_pdf && !pdfItemIds.has(item.id)) return false;
  if (compiled.tagIdSet && !compiled.tagIdSet.has(item.id)) return false;
  if (compiled.collectionIdSet && !compiled.collectionIdSet.has(item.id)) return false;

  if (compiled.hasQuery) {
    if (!compiled.needle) return false;
    if (compiled.mode === 'phrase') {
      const haystack = getNormalizedScopeText(item, compiled.scope);
      if (!haystack || !` ${haystack} `.includes(compiled.paddedNeedle)) return false;
    } else {
      if (compiled.queryTokens.length === 0) return false;
      const hayTokens = getScopeTokenSet(item, compiled.scope);
      if (compiled.mode === 'all_words') {
        if (!compiled.queryTokens.every((t) => hayTokens.has(t))) return false;
      } else {
        if (!compiled.queryTokens.some((t) => hayTokens.has(t))) return false;
      }
    }
  }

  return true;
}

/** Filter an entire item list against a Smart Collection rule, compiling the rule only once. */
export function filterItemsBySmartRule(
  items: Item[],
  rule: Omit<SmartCollection, 'id'>,
  ctx: SmartMatchContext
): Item[] {
  const compiled = compileSmartRule(rule, ctx);
  const out: Item[] = [];
  for (const item of items) {
    if (evaluateCompiledSmartRule(item, compiled, ctx.pdfItemIds)) {
      out.push(item);
    }
  }
  return out;
}

/** Strictly evaluate whether `item` matches a Smart Collection rule. */
export function evaluateSmartCollection(
  item: Item,
  rule: Omit<SmartCollection, 'id'>,
  ctx: SmartMatchContext
): boolean {
  return evaluateCompiledSmartRule(item, compileSmartRule(rule, ctx), ctx.pdfItemIds);
}

export interface SmartCollectionSuggestion {
  key: string;
  category: 'topic' | 'venue' | 'quick';
  matchCount: number;
  rule: Omit<SmartCollection, 'id'>;
}

const STOPWORDS = new Set([
  'the', 'and', 'for', 'with', 'from', 'using', 'used', 'based', 'into', 'over', 'under',
  'between', 'among', 'through', 'during', 'about', 'after', 'before', 'toward', 'towards',
  'this', 'that', 'these', 'those', 'their', 'there', 'which', 'what', 'when', 'where',
  'how', 'why', 'are', 'was', 'were', 'been', 'being', 'have', 'has', 'had', 'not', 'but',
  'can', 'may', 'will', 'new', 'novel', 'via', 'per', 'study', 'studies', 'analysis',
  'review', 'survey', 'paper', 'papers', 'approach', 'approaches', 'method', 'methods',
  'model', 'models', 'system', 'systems', 'framework', 'effect', 'effects', 'impact',
  'case', 'performance', 'evaluation', 'design', 'implementation', 'application',
  'applications', 'research', 'development', 'experimental', 'comparative', 'efficient',
  'high', 'low', 'multi', 'large', 'small', 'real', 'time', 'open', 'data', 'based',
  'dan', 'yang', 'untuk', 'pada', 'dengan', 'dari', 'dalam', 'sebagai', 'oleh', 'atau',
  'antara', 'terhadap', 'melalui', 'berbasis', 'menggunakan', 'analisis', 'sistem',
  'studi', 'metode', 'penelitian', 'implementasi', 'penerapan', 'pengaruh', 'perancangan',
  'aplikasi', 'pengembangan', 'evaluasi', 'kinerja', 'pendekatan', 'pengujian', 'hasil',
  'kajian', 'tinjauan', 'kasus', 'baru', 'lebih', 'juga', 'bisa', 'akan', 'tidak', 'adalah'
]);

function toTitleCase(raw: string): string {
  return raw
    .trim()
    .split(/\s+/)
    .map((word) => {
      if (word.length <= 3 && word === word.toUpperCase()) return word;
      if (['ai', 'ml', 'dl', 'nlp', 'iot', 'cnn', 'rnn', 'llm', 'rag', 'slr', 'api', 'sql', 'gpu', 'pdf', 'doi'].includes(word.toLowerCase())) {
        return word.toUpperCase();
      }
      return word.charAt(0).toUpperCase() + word.slice(1).toLowerCase();
    })
    .join(' ');
}

function isUsefulToken(tok: string): boolean {
  if (tok.length < 3 || /^\d+$/.test(tok)) return false;
  return !STOPWORDS.has(tok);
}

/**
 * Generate up to `limit` (default 20) Smart Collection recommendation chips
 * derived from the user's current library (keywords, title topics, venues, and quick filters).
 */
export function generateSmartCollectionSuggestions(
  items: Item[],
  existing: SmartCollection[],
  pdfItemIds: Set<string>,
  limit = 20
): SmartCollectionSuggestion[] {
  if (items.length === 0 || limit <= 0) return [];

  const existingNames = new Set(existing.map((c) => normalizeForMatch(c.name)));
  const seenKeys = new Set<string>();
  const topicCounts = new Map<string, { label: string; count: number; isBigram: boolean }>();
  const venueCounts = new Map<string, { label: string; count: number }>();

  for (const item of items) {
    // 1. Metadata keywords (highest signal)
    const rawKeywords = item.extra_json?.keywords;
    const kwList: string[] = Array.isArray(rawKeywords)
      ? rawKeywords.filter((k): k is string => typeof k === 'string')
      : typeof rawKeywords === 'string'
        ? rawKeywords.split(/[,;]/)
        : [];
    const seenInItem = new Set<string>();
    for (const kw of kwList) {
      const cleaned = kw.trim();
      const norm = normalizeForMatch(cleaned);
      if (norm.length < 3 || seenInItem.has(norm) || STOPWORDS.has(norm)) continue;
      seenInItem.add(norm);
      const prev = topicCounts.get(norm);
      topicCounts.set(norm, {
        label: prev?.label ?? toTitleCase(cleaned),
        count: (prev?.count ?? 0) + 1,
        isBigram: norm.includes(' ')
      });
    }

    // 2. Title bigrams and unigrams
    const titleNorm = normalizeForMatch(item.title ?? '');
    const tokens = titleNorm.split(' ').filter((t) => t.length > 0);
    for (let i = 0; i < tokens.length; i += 1) {
      if (i + 1 < tokens.length && isUsefulToken(tokens[i]) && isUsefulToken(tokens[i + 1])) {
        const bg = `${tokens[i]} ${tokens[i + 1]}`;
        if (!seenInItem.has(bg)) {
          seenInItem.add(bg);
          const prev = topicCounts.get(bg);
          topicCounts.set(bg, {
            label: prev?.label ?? toTitleCase(bg),
            count: (prev?.count ?? 0) + 1,
            isBigram: true
          });
        }
      }
      if (isUsefulToken(tokens[i]) && tokens[i].length >= 4 && !seenInItem.has(tokens[i])) {
        seenInItem.add(tokens[i]);
        const prev = topicCounts.get(tokens[i]);
        topicCounts.set(tokens[i], {
          label: prev?.label ?? toTitleCase(tokens[i]),
          count: (prev?.count ?? 0) + 1,
          isBigram: false
        });
      }
    }

    // 3. Venue counts
    const venue = item.venue?.trim();
    if (venue && venue.length >= 4 && venue.length <= 52) {
      const vNorm = normalizeForMatch(venue);
      if (vNorm.length >= 4) {
        const prev = venueCounts.get(vNorm);
        venueCounts.set(vNorm, {
          label: prev?.label ?? venue,
          count: (prev?.count ?? 0) + 1
        });
      }
    }
  }

  const pushUnique = (
    target: SmartCollectionSuggestion[],
    candidate: SmartCollectionSuggestion
  ) => {
    const nameKey = normalizeForMatch(candidate.rule.name);
    if (!nameKey || existingNames.has(nameKey) || seenKeys.has(nameKey)) return;
    seenKeys.add(nameKey);
    target.push(candidate);
  };

  // Quick utility filters
  const quickCandidates: { label: string; rule: Omit<SmartCollection, 'id'>; count: number }[] = [
    {
      label: 'Recent Papers (2024+)',
      rule: { name: 'Recent Papers (2024+)', year_from: 2024 },
      count: items.filter((i) => i.year != null && i.year >= 2024).length
    },
    {
      label: 'Unread with PDF',
      rule: { name: 'Unread with PDF', unread_only: true, has_pdf: true },
      count: items.filter((i) => !i.is_read && pdfItemIds.has(i.id)).length
    },
    {
      label: 'Journal Articles',
      rule: { name: 'Journal Articles', item_type: 'article-journal' },
      count: items.filter((i) => i.item_type === 'article-journal').length
    },
    {
      label: 'Conference Papers',
      rule: { name: 'Conference Papers', item_type: 'paper-conference' },
      count: items.filter((i) => i.item_type === 'paper-conference').length
    },
    {
      label: 'Has PDF',
      rule: { name: 'Has PDF', has_pdf: true },
      count: items.filter((i) => pdfItemIds.has(i.id)).length
    },
    {
      label: 'Favorites',
      rule: { name: 'Favorites', is_favorite: true },
      count: items.filter((i) => i.is_favorite).length
    },
    {
      label: 'Has DOI',
      rule: { name: 'Has DOI', has_doi: true },
      count: items.filter((i) => Boolean(i.doi?.trim())).length
    }
  ];

  const results: SmartCollectionSuggestion[] = [];
  for (const qc of quickCandidates) {
    if (qc.count >= 1 && results.length < 5) {
      pushUnique(results, {
        key: `quick:${normalizeForMatch(qc.label)}`,
        category: 'quick',
        matchCount: qc.count,
        rule: qc.rule
      });
    }
  }

  // Ranked topics (prefer bigrams on ties, require >= 2 papers)
  const rankedTopics = Array.from(topicCounts.entries())
    .filter(([, meta]) => meta.count >= 2 && meta.label.length <= 40)
    .sort(
      (a, b) =>
        b[1].count - a[1].count ||
        Number(b[1].isBigram) - Number(a[1].isBigram) ||
        a[1].label.localeCompare(b[1].label)
    );

  // Add top topics first (up to 12)
  for (const [norm, meta] of rankedTopics) {
    if (results.length >= Math.min(limit, 16)) break;
    // Skip unigram if already covered by an existing bigram with equal/higher frequency
    if (!meta.isBigram && results.some((r) => r.category === 'topic' && normalizeForMatch(r.rule.name).includes(norm))) {
      continue;
    }
    pushUnique(results, {
      key: `topic:${norm}`,
      category: 'topic',
      matchCount: meta.count,
      rule: {
        name: meta.label,
        query: meta.label,
        match_mode: 'phrase',
        search_scope: 'title_abstract'
      }
    });
  }

  // Top venues (up to 4)
  const rankedVenues = Array.from(venueCounts.entries())
    .filter(([, meta]) => meta.count >= 2)
    .sort((a, b) => b[1].count - a[1].count || a[1].label.localeCompare(b[1].label));
  for (const [norm, meta] of rankedVenues) {
    if (results.length >= limit) break;
    pushUnique(results, {
      key: `venue:${norm}`,
      category: 'venue',
      matchCount: meta.count,
      rule: {
        name: meta.label,
        query: meta.label,
        match_mode: 'phrase',
        search_scope: 'title_abstract'
      }
    });
  }

  // Fill remaining slots up to `limit` with additional topics
  for (const [norm, meta] of rankedTopics) {
    if (results.length >= limit) break;
    pushUnique(results, {
      key: `topic:${norm}`,
      category: 'topic',
      matchCount: meta.count,
      rule: {
        name: meta.label,
        query: meta.label,
        match_mode: 'phrase',
        search_scope: 'title_abstract'
      }
    });
  }

  return results.slice(0, limit);
}
