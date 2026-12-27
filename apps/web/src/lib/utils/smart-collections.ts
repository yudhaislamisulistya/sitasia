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

function containsWholePhrase(normalizedHaystack: string, normalizedPhrase: string): boolean {
  if (!normalizedPhrase) return false;
  return ` ${normalizedHaystack} `.includes(` ${normalizedPhrase} `);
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

/** Strictly evaluate whether `item` matches a Smart Collection rule. */
export function evaluateSmartCollection(
  item: Item,
  rule: Omit<SmartCollection, 'id'>,
  ctx: SmartMatchContext
): boolean {
  if (rule.item_type && item.item_type !== rule.item_type) return false;
  if (rule.year_from != null && (item.year == null || item.year < rule.year_from)) return false;
  if (rule.year_to != null && (item.year == null || item.year > rule.year_to)) return false;
  if (rule.is_favorite && !item.is_favorite) return false;
  if (rule.unread_only && item.is_read) return false;
  if (rule.has_doi && !item.doi?.trim()) return false;
  if (rule.has_pdf && !ctx.pdfItemIds.has(item.id)) return false;

  if (rule.tag_id) {
    const tagged = ctx.tagItemIds[rule.tag_id];
    if (!tagged || !tagged.includes(item.id)) return false;
  }
  if (rule.collection_id) {
    const members = ctx.collectionItemIds[rule.collection_id];
    if (!members || !members.includes(item.id)) return false;
  }

  // Legacy empty-criteria fallback: prevent showing every paper when the user only entered a name.
  const effectiveQuery = hasExplicitSmartCriteria(rule)
    ? rule.query?.trim() ?? ''
    : rule.name?.trim() ?? '';

  if (effectiveQuery) {
    const haystack = normalizeForMatch(extractScopeText(item, rule.search_scope));
    const needle = normalizeForMatch(effectiveQuery);
    if (!needle) return false;

    const mode = hasExplicitSmartCriteria(rule) ? rule.match_mode ?? 'phrase' : 'phrase';
    if (mode === 'phrase') {
      if (!containsWholePhrase(haystack, needle)) return false;
    } else {
      const hayTokens = new Set(tokenizeNormalized(haystack));
      const queryTokens = tokenizeNormalized(needle);
      if (queryTokens.length === 0) return false;
      if (mode === 'all_words') {
        if (!queryTokens.every((t) => hayTokens.has(t))) return false;
      } else {
        if (!queryTokens.some((t) => hayTokens.has(t))) return false;
      }
    }
  }

  return true;
}
