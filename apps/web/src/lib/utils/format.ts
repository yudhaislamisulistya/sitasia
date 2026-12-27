import type { Author, Collection, DuplicateReason, Item, ItemType, SlrDecision, SlrRecord } from '../api/types';

export function formatAuthorsShort(authors: Author[]): string {
  if (!authors || authors.length === 0) return 'Unknown author';
  const last = (a: Author) => a.family || a.literal || a.given || 'Unknown';
  if (authors.length === 1) return last(authors[0]);
  if (authors.length === 2) return `${last(authors[0])} & ${last(authors[1])}`;
  return `${last(authors[0])} et al.`;
}

export function formatAuthorsFull(authors: Author[]): string {
  if (!authors || authors.length === 0) return 'Unknown author';
  return authors
    .map((a) => {
      if (a.literal) return a.literal;
      if (a.given && a.family) return `${a.given} ${a.family}`;
      return a.family || a.given || '';
    })
    .filter(Boolean)
    .join(', ');
}

export const ITEM_TYPE_OPTIONS: { value: ItemType; label: string }[] = [
  { value: 'article-journal', label: 'Journal article' },
  { value: 'paper-conference', label: 'Conference paper' },
  { value: 'book', label: 'Book' },
  { value: 'chapter', label: 'Book chapter' },
  { value: 'thesis', label: 'Thesis' },
  { value: 'report', label: 'Report' },
  { value: 'article', label: 'Preprint / article' },
  { value: 'webpage', label: 'Webpage' },
  { value: 'dataset', label: 'Dataset' },
  { value: 'software', label: 'Software' },
  { value: 'manuscript', label: 'Manuscript' },
  { value: 'misc', label: 'Other' }
];

export function formatItemType(type: ItemType): string {
  return ITEM_TYPE_OPTIONS.find((o) => o.value === type)?.label ?? type;
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function formatAddedDateTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '—';
  const day = String(date.getDate()).padStart(2, '0');
  const month = date.toLocaleString('en-US', { month: 'short' });
  const year = date.getFullYear();
  const hours = String(date.getHours()).padStart(2, '0');
  const minutes = String(date.getMinutes()).padStart(2, '0');
  return `${day} ${month} ${year}, ${hours}:${minutes}`;
}

export function formatDuplicateReason(reason: DuplicateReason): string {
  switch (reason.kind) {
    case 'exact_doi':
      return 'Exact DOI match';
    case 'exact_arxiv_id':
      return 'Exact arXiv ID match';
    case 'exact_isbn':
      return 'Exact ISBN match';
    case 'exact_pmid':
      return 'Exact PMID match';
    case 'fuzzy_title_match':
      return `Title similarity ${Math.round(reason.title_similarity * 100)}%`;
  }
}

export interface CollectionTreeNode {
  collection: Collection;
  children: CollectionTreeNode[];
}

export function buildCollectionTree(collections: Collection[]): CollectionTreeNode[] {
  const byId = new Map<string, CollectionTreeNode>();
  for (const col of collections) {
    byId.set(col.id, { collection: col, children: [] });
  }
  const roots: CollectionTreeNode[] = [];
  for (const col of collections) {
    const node = byId.get(col.id)!;
    if (col.parent_id && byId.has(col.parent_id)) {
      byId.get(col.parent_id)!.children.push(node);
    } else {
      roots.push(node);
    }
  }
  const sortNodes = (nodes: CollectionTreeNode[]) => {
    nodes.sort(
      (a, b) =>
        a.collection.sort_order - b.collection.sort_order ||
        a.collection.name.localeCompare(b.collection.name)
    );
    for (const n of nodes) sortNodes(n.children);
  };
  sortNodes(roots);
  return roots;
}

export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    try {
      const textarea = document.createElement('textarea');
      textarea.value = text;
      textarea.style.position = 'fixed';
      textarea.style.opacity = '0';
      document.body.appendChild(textarea);
      textarea.focus();
      textarea.select();
      const ok = document.execCommand('copy');
      document.body.removeChild(textarea);
      return ok;
    } catch {
      return false;
    }
  }
}

export const DEFAULT_CITATION_KEY_TEMPLATE = '[auth:lower][year][shorttitle]';
export const DEFAULT_PDF_FILENAME_TEMPLATE = '{year}_{author}_{shorttitle}';

export const CITATION_KEY_PRESETS: { label: string; template: string }[] = [
  { label: 'Compact (vaswani2017attention)', template: '[auth:lower][year][shorttitle]' },
  { label: 'Readable (Vaswani_2017_Attention)', template: '[auth]_[year]_[shorttitle:cap]' },
  { label: 'Upper + Venue (VASWANI-2017-neurips)', template: '[auth:upper]-[year]-[venue]' },
  { label: 'Two Authors (VaswaniShazeer2017attention)', template: '[auth2][year][shorttitle]' }
];

export const PDF_FILENAME_PRESETS: { label: string; template: string }[] = [
  { label: 'Year_Author_ShortTitle.pdf', template: '{year}_{author}_{shorttitle}' },
  { label: 'Author_Year_Title.pdf', template: '{author}_{year}_{title}' },
  { label: 'Year_Author_Venue_ShortTitle.pdf', template: '{year}_{author}_{venue}_{shorttitle}' }
];

const KEY_STOP_WORDS = new Set([
  'a', 'an', 'the', 'on', 'of', 'in', 'to', 'for', 'and', 'or', 'with', 'by', 'from', 'at',
  'as', 'is', 'are', 'towards', 'toward', 'via', 'into', 'using'
]);

function asciiSlug(raw: string): string {
  return raw
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/ß/g, 'ss')
    .replace(/[^a-zA-Z0-9]/g, '')
    .toLowerCase();
}

function capitalizeFirst(raw: string): string {
  return raw ? raw[0].toUpperCase() + raw.slice(1) : '';
}

function authorSurname(author?: Author): string {
  if (!author) return '';
  return author.family || author.literal || author.given || '';
}

function titleContentWords(title: string): string[] {
  return title
    .split(/[^a-zA-Z0-9\u00C0-\u024F]+/)
    .map(asciiSlug)
    .filter((w) => w.length > 0 && !KEY_STOP_WORDS.has(w));
}

function venueFirstWord(venue?: string | null): string {
  if (!venue) return '';
  return (
    venue
      .split(/[^a-zA-Z0-9\u00C0-\u024F]+/)
      .map(asciiSlug)
      .find((w) => w.length > 0 && !KEY_STOP_WORDS.has(w)) ?? ''
  );
}

export function generateCitationKeyFromTemplate(
  template: string,
  input: { authors: Author[]; year?: number | null; title: string; venue?: string | null }
): string {
  const tpl = template.trim() || DEFAULT_CITATION_KEY_TEMPLATE;
  const authLower = asciiSlug(authorSurname(input.authors[0])) || 'anon';
  const authCap = capitalizeFirst(authLower);
  const authUpper = authLower.toUpperCase();
  const auth2 =
    input.authors
      .slice(0, 2)
      .map((a) => capitalizeFirst(asciiSlug(authorSurname(a))))
      .filter(Boolean)
      .join('') || 'Anon';
  const yearPart = input.year ? String(Math.abs(Math.trunc(input.year))) : 'nd';
  const words = titleContentWords(input.title);
  const shortLower = words[0] ?? 'untitled';
  const shortCap = capitalizeFirst(shortLower);
  const titleMulti = words.length > 0 ? words.slice(0, 3).join('') : 'untitled';
  const venuePart = venueFirstWord(input.venue);

  const replaced = tpl
    .replaceAll('[auth:lower]', authLower)
    .replaceAll('[auth:upper]', authUpper)
    .replaceAll('[auth2]', auth2)
    .replaceAll('[auth]', authCap)
    .replaceAll('[year]', yearPart)
    .replaceAll('[shorttitle:cap]', shortCap)
    .replaceAll('[shorttitle]', shortLower)
    .replaceAll('[title]', titleMulti)
    .replaceAll('[venue]', venuePart);

  const sanitized = replaced.replace(/[^a-zA-Z0-9_:-]/g, '').replace(/^[_:-]+|[_:-]+$/g, '');
  return sanitized || `${authLower}${yearPart}${shortLower}`;
}

export function formatPdfFilenameFromTemplate(
  template: string,
  input: { authors: Author[]; year?: number | null; title: string; venue?: string | null }
): string {
  const tpl = template.trim() || DEFAULT_PDF_FILENAME_TEMPLATE;
  const authLower = asciiSlug(authorSurname(input.authors[0])) || 'anon';
  const authCap = capitalizeFirst(authLower);
  const yearPart = input.year ? String(Math.abs(Math.trunc(input.year))) : 'nd';
  const words = titleContentWords(input.title);
  const shortCap = capitalizeFirst(words[0] ?? 'untitled');
  const titleWords =
    words.length > 0 ? words.slice(0, 4).map(capitalizeFirst).join('_') : 'Untitled';
  const venuePart = capitalizeFirst(venueFirstWord(input.venue));

  const replaced = tpl
    .replaceAll('{year}', yearPart)
    .replaceAll('{author}', authCap)
    .replaceAll('{shorttitle}', shortCap)
    .replaceAll('{title}', titleWords)
    .replaceAll('{venue}', venuePart)
    .replaceAll('[auth:lower]', authLower)
    .replaceAll('[auth]', authCap)
    .replaceAll('[year]', yearPart)
    .replaceAll('[shorttitle]', shortCap)
    .trim()
    .replace(/\.pdf$/i, '')
    .replace(/\.\./g, '_');

  const cleaned = replaced
    .replace(/[\s_/\\:*?"<>|.]+/g, '_')
    .replace(/[^a-zA-Z0-9_-]/g, '')
    .replace(/^[_.-]+|[_.-]+$/g, '')
    .slice(0, 110)
    .replace(/[_.-]+$/g, '');

  return `${cleaned || 'reference'}.pdf`;
}

export function getItemSlr(item: Item): SlrRecord {
  const raw = item.extra_json?.slr;
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    return { decision: 'unscreened' };
  }
  const obj = raw as Record<string, unknown>;
  const dec = obj.decision;
  const decision: SlrDecision =
    dec === 'include' || dec === 'exclude' || dec === 'maybe' || dec === 'unscreened'
      ? dec
      : 'unscreened';
  return {
    decision,
    exclusion_reason: typeof obj.exclusion_reason === 'string' ? obj.exclusion_reason : '',
    method: typeof obj.method === 'string' ? obj.method : '',
    dataset: typeof obj.dataset === 'string' ? obj.dataset : '',
    metric: typeof obj.metric === 'string' ? obj.metric : '',
    findings: typeof obj.findings === 'string' ? obj.findings : '',
    gap: typeof obj.gap === 'string' ? obj.gap : '',
    sinta_quartile: typeof obj.sinta_quartile === 'string' ? obj.sinta_quartile : ''
  };
}

function escapeCsvCell(value: unknown): string {
  const str = String(value ?? '');
  if (/[",\r\n]/.test(str)) {
    return `"${str.replaceAll('"', '""')}"`;
  }
  return str;
}

export function exportSlrMatrixCsv(items: Item[]): string {
  const header = [
    'Citation Key',
    'Title',
    'Authors',
    'Year',
    'Venue',
    'DOI',
    'Tier/SINTA',
    'Decision',
    'Exclusion Reason',
    'Method',
    'Dataset',
    'Metric',
    'Findings',
    'Gap'
  ];
  const rows = items.map((item) => {
    const slr = getItemSlr(item);
    return [
      item.citation_key,
      item.title,
      formatAuthorsFull(item.authors),
      item.year ?? '',
      item.venue ?? '',
      item.doi ?? '',
      slr.sinta_quartile ?? '',
      slr.decision,
      slr.exclusion_reason ?? '',
      slr.method ?? '',
      slr.dataset ?? '',
      slr.metric ?? '',
      slr.findings ?? '',
      slr.gap ?? ''
    ]
      .map(escapeCsvCell)
      .join(',');
  });
  return [header.map(escapeCsvCell).join(','), ...rows].join('\r\n');
}

function escapeMdCell(value: unknown): string {
  return String(value ?? '').replaceAll('|', '\\|').replace(/[\r\n]+/g, ' ').trim();
}

export function exportSlrMatrixMarkdown(items: Item[]): string {
  const counts = { total: items.length, screened: 0, include: 0, maybe: 0, exclude: 0 };
  for (const item of items) {
    const d = getItemSlr(item).decision;
    if (d !== 'unscreened') counts.screened += 1;
    if (d === 'include') counts.include += 1;
    else if (d === 'maybe') counts.maybe += 1;
    else if (d === 'exclude') counts.exclude += 1;
  }

  const lines = [
    '# Systematic Literature Review (SLR) Matrix',
    '',
    `- **Identified**: ${counts.total}`,
    `- **Screened**: ${counts.screened}`,
    `- **Included**: ${counts.include}`,
    `- **Maybe / Eligibility**: ${counts.maybe}`,
    `- **Excluded**: ${counts.exclude}`,
    '',
    '| Paper | Year | Tier | Decision | Method | Dataset | Metric | Gap |',
    '| :--- | :---: | :---: | :---: | :--- | :--- | :--- | :--- |'
  ];

  for (const item of items) {
    const slr = getItemSlr(item);
    lines.push(
      `| ${escapeMdCell(item.title)} (${escapeMdCell(item.citation_key)}) | ${item.year ?? 'n.d.'} | ${escapeMdCell(slr.sinta_quartile || '—')} | ${slr.decision} | ${escapeMdCell(slr.method || '—')} | ${escapeMdCell(slr.dataset || '—')} | ${escapeMdCell(slr.metric || '—')} | ${escapeMdCell(slr.gap || '—')} |`
    );
  }

  return lines.join('\n') + '\n';
}

export function downloadTextFile(filename: string, content: string, mimeType: string): void {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}
