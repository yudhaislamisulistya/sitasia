import type {
  Author,
  Collection,
  DuplicateReason,
  Item,
  ItemType,
  SlrDecision,
  SlrProtocol,
  SlrRecord,
  SlrStage
} from '../api/types';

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

const ITEM_TYPE_LABELS = ITEM_TYPE_OPTIONS.reduce(
  (acc, opt) => {
    acc[opt.value] = opt.label;
    return acc;
  },
  {} as Record<ItemType, string>
);

export function formatItemType(type: ItemType): string {
  return ITEM_TYPE_LABELS[type] ?? type;
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

const SHORT_MONTHS = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec'
] as const;

const ADDED_DATE_CACHE = new Map<string, string>();

export function formatAddedDateTime(iso: string): string {
  const cached = ADDED_DATE_CACHE.get(iso);
  if (cached !== undefined) return cached;
  const date = new Date(iso);
  const formatted = Number.isNaN(date.getTime())
    ? '—'
    : `${String(date.getDate()).padStart(2, '0')} ${SHORT_MONTHS[date.getMonth()]} ${date.getFullYear()}, ${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`;
  if (ADDED_DATE_CACHE.size > 5000) {
    ADDED_DATE_CACHE.clear();
  }
  ADDED_DATE_CACHE.set(iso, formatted);
  return formatted;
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
    return { decision: 'unscreened', stage: 'title_abstract', qa_scores: {}, custom_fields: {} };
  }
  const obj = raw as Record<string, unknown>;
  const dec = obj.decision;
  const decision: SlrDecision =
    dec === 'include' || dec === 'exclude' || dec === 'maybe' || dec === 'unscreened'
      ? dec
      : 'unscreened';
  const rawStage = obj.stage;
  const stage: SlrStage =
    rawStage === 'title_abstract' || rawStage === 'full_text' || rawStage === 'completed'
      ? rawStage
      : 'title_abstract';

  const qa_scores: Record<string, 0 | 0.5 | 1> = {};
  if (obj.qa_scores && typeof obj.qa_scores === 'object' && !Array.isArray(obj.qa_scores)) {
    for (const [k, v] of Object.entries(obj.qa_scores as Record<string, unknown>)) {
      if (v === 0 || v === 0.5 || v === 1) qa_scores[k] = v;
    }
  }

  const custom_fields: Record<string, string> = {};
  if (obj.custom_fields && typeof obj.custom_fields === 'object' && !Array.isArray(obj.custom_fields)) {
    for (const [k, v] of Object.entries(obj.custom_fields as Record<string, unknown>)) {
      if (typeof v === 'string') custom_fields[k] = v;
    }
  }

  return {
    decision,
    stage,
    exclusion_reason: typeof obj.exclusion_reason === 'string' ? obj.exclusion_reason : '',
    method: typeof obj.method === 'string' ? obj.method : '',
    dataset: typeof obj.dataset === 'string' ? obj.dataset : '',
    metric: typeof obj.metric === 'string' ? obj.metric : '',
    findings: typeof obj.findings === 'string' ? obj.findings : '',
    gap: typeof obj.gap === 'string' ? obj.gap : '',
    sinta_quartile: typeof obj.sinta_quartile === 'string' ? obj.sinta_quartile : '',
    qa_scores,
    custom_fields
  };
}

export function computeSlrQaScore(
  slr: SlrRecord,
  qaCriteria: { id: string; label: string }[]
): { score: number; max: number; percent: number } {
  const max = qaCriteria.length;
  if (max === 0) return { score: 0, max: 0, percent: 0 };
  let score = 0;
  for (const crit of qaCriteria) {
    const val = slr.qa_scores?.[crit.id];
    if (val === 0.5 || val === 1) score += val;
  }
  return { score, max, percent: Math.round((score / max) * 100) };
}

function escapeCsvCell(value: unknown): string {
  const str = String(value ?? '');
  if (/[",\r\n]/.test(str)) {
    return `"${str.replaceAll('"', '""')}"`;
  }
  return str;
}

export function exportSlrMatrixCsv(items: Item[], protocol?: SlrProtocol): string {
  const customCols = protocol?.custom_columns ?? [];
  const qaCriteria = protocol?.qa_criteria ?? [];
  const header = [
    'Citation Key',
    'Title',
    'Authors',
    'Year',
    'Venue',
    'DOI',
    'Stage',
    'Tier/SINTA',
    'Decision',
    'QA Score',
    'Exclusion Reason',
    'Method',
    'Dataset',
    'Metric',
    'Findings',
    'Gap',
    ...customCols.map((c) => c.label)
  ];
  const rows = items.map((item) => {
    const slr = getItemSlr(item);
    const qa = computeSlrQaScore(slr, qaCriteria);
    return [
      item.citation_key,
      item.title,
      formatAuthorsFull(item.authors),
      item.year ?? '',
      item.venue ?? '',
      item.doi ?? '',
      slr.stage ?? 'title_abstract',
      slr.sinta_quartile ?? '',
      slr.decision,
      qaCriteria.length > 0 ? `${qa.score}/${qa.max} (${qa.percent}%)` : '',
      slr.exclusion_reason ?? '',
      slr.method ?? '',
      slr.dataset ?? '',
      slr.metric ?? '',
      slr.findings ?? '',
      slr.gap ?? '',
      ...customCols.map((c) => slr.custom_fields?.[c.id] ?? '')
    ]
      .map(escapeCsvCell)
      .join(',');
  });
  return [header.map(escapeCsvCell).join(','), ...rows].join('\r\n');
}

function escapeMdCell(value: unknown): string {
  return String(value ?? '').replaceAll('|', '\\|').replace(/[\r\n]+/g, ' ').trim();
}

export function exportSlrMatrixMarkdown(items: Item[], protocol?: SlrProtocol): string {
  const customCols = protocol?.custom_columns ?? [];
  const qaCriteria = protocol?.qa_criteria ?? [];
  const counts = { total: items.length, screened: 0, include: 0, maybe: 0, exclude: 0 };
  for (const item of items) {
    const d = getItemSlr(item).decision;
    if (d !== 'unscreened') counts.screened += 1;
    if (d === 'include') counts.include += 1;
    else if (d === 'maybe') counts.maybe += 1;
    else if (d === 'exclude') counts.exclude += 1;
  }

  const headCols = ['Paper', 'Year', 'Stage', 'Tier', 'Decision', 'QA', 'Method', 'Dataset', 'Metric', 'Gap', ...customCols.map((c) => escapeMdCell(c.label))];
  const sepCols = headCols.map((_, idx) => (idx === 1 || idx === 3 || idx === 4 || idx === 5 ? ':---:' : ':---'));

  const lines = [
    `# ${protocol?.title?.trim() || 'Systematic Literature Review (SLR) Matrix'}`,
    '',
    `- **Identified**: ${counts.total}`,
    `- **Screened**: ${counts.screened}`,
    `- **Included**: ${counts.include}`,
    `- **Maybe / Eligibility**: ${counts.maybe}`,
    `- **Excluded**: ${counts.exclude}`,
    ...(protocol?.research_questions?.length
      ? ['', '## Research Questions', ...protocol.research_questions.map((rq, i) => `- **RQ${i + 1}**: ${rq}`)]
      : []),
    '',
    `| ${headCols.join(' | ')} |`,
    `| ${sepCols.join(' | ')} |`
  ];

  for (const item of items) {
    const slr = getItemSlr(item);
    const qa = computeSlrQaScore(slr, qaCriteria);
    const rowCols = [
      `${escapeMdCell(item.title)} (${escapeMdCell(item.citation_key)})`,
      item.year ?? 'n.d.',
      slr.stage ?? 'title_abstract',
      escapeMdCell(slr.sinta_quartile || '—'),
      slr.decision,
      qaCriteria.length > 0 ? `${qa.percent}%` : '—',
      escapeMdCell(slr.method || '—'),
      escapeMdCell(slr.dataset || '—'),
      escapeMdCell(slr.metric || '—'),
      escapeMdCell(slr.gap || '—'),
      ...customCols.map((c) => escapeMdCell(slr.custom_fields?.[c.id] || '—'))
    ];
    lines.push(`| ${rowCols.join(' | ')} |`);
  }

  return lines.join('\n') + '\n';
}

function escapeLatex(raw: unknown): string {
  return String(raw ?? '')
    .replaceAll('\\', '\\textbackslash{}')
    .replaceAll('&', '\\&')
    .replaceAll('%', '\\%')
    .replaceAll('$', '\\$')
    .replaceAll('#', '\\#')
    .replaceAll('_', '\\_')
    .replaceAll('{', '\\{')
    .replaceAll('}', '\\}')
    .replaceAll('~', '\\textasciitilde{}')
    .replaceAll('^', '\\textasciicircum{}')
    .replace(/[\r\n]+/g, ' ')
    .trim();
}

export function exportSlrMatrixLatex(items: Item[], protocol?: SlrProtocol): string {
  const customCols = protocol?.custom_columns ?? [];
  const qaCriteria = protocol?.qa_criteria ?? [];
  const headers = ['Study', 'Year', 'Tier', 'QA', 'Method', 'Dataset', 'Metric', 'Gap', ...customCols.map((c) => c.label)];
  const colSpec = `l c c c ${'p{2.2cm} '.repeat(4 + customCols.length).trim()}`;
  const lines = [
    '% Requires: \\usepackage{booktabs}',
    '\\begin{table*}[htbp]',
    '\\centering',
    `\\caption{${escapeLatex(protocol?.title || 'Systematic Literature Review Matrix')}}`,
    `\\begin{tabular}{${colSpec}}`,
    '\\toprule',
    `${headers.map(escapeLatex).join(' & ')} \\\\`,
    '\\midrule'
  ];

  for (const item of items) {
    const slr = getItemSlr(item);
    const qa = computeSlrQaScore(slr, qaCriteria);
    const studyLabel = `${formatAuthorsShort(item.authors)} \\cite{${item.citation_key}}`;
    const cells = [
      studyLabel,
      escapeLatex(item.year ?? 'n.d.'),
      escapeLatex(slr.sinta_quartile || '—'),
      qaCriteria.length > 0 ? `${qa.percent}\\%` : '—',
      escapeLatex(slr.method || '—'),
      escapeLatex(slr.dataset || '—'),
      escapeLatex(slr.metric || '—'),
      escapeLatex(slr.gap || '—'),
      ...customCols.map((c) => escapeLatex(slr.custom_fields?.[c.id] || '—'))
    ];
    lines.push(`${cells.join(' & ')} \\\\`);
  }

  lines.push('\\bottomrule', '\\end{tabular}', '\\end{table*}', '');
  return lines.join('\n');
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

export interface CitationCompletenessField {
  key: string;
  label: string;
  inputId: string;
  required: boolean;
  hint: string;
}

export interface CitationCompletenessReport {
  score: number;
  complete: boolean;
  missingRequired: CitationCompletenessField[];
  missingRecommended: CitationCompletenessField[];
}

export interface CitationCompletenessInput {
  item_type: ItemType;
  title: string;
  authors: Author[];
  year?: number | null;
  venue?: string | null;
  volume?: string | null;
  issue?: string | null;
  pages?: string | null;
  publisher?: string | null;
  doi?: string | null;
  isbn?: string | null;
  issn?: string | null;
  arxiv_id?: string | null;
  url?: string | null;
  abstract_text?: string | null;
}

const COMPLETENESS_SPECS: Record<
  string,
  { key: keyof CitationCompletenessInput; label: string; inputId: string; required: boolean; hint: string }[]
> = {
  'article-journal': [
    { key: 'title', label: 'Title', inputId: 'ins-title', required: true, hint: 'Full article title' },
    { key: 'authors', label: 'Authors', inputId: 'ins-new-author', required: true, hint: 'At least one author' },
    { key: 'year', label: 'Year', inputId: 'ins-year', required: true, hint: 'Publication year' },
    { key: 'venue', label: 'Journal', inputId: 'ins-venue', required: true, hint: 'Journal name' },
    { key: 'volume', label: 'Volume', inputId: 'ins-vol', required: false, hint: 'Volume number' },
    { key: 'issue', label: 'Issue', inputId: 'ins-iss', required: false, hint: 'Issue / number' },
    { key: 'pages', label: 'Pages', inputId: 'ins-pages', required: false, hint: 'Page range (e.g. 12-24)' },
    { key: 'doi', label: 'DOI', inputId: 'ins-doi', required: false, hint: 'Persistent DOI link' }
  ],
  'paper-conference': [
    { key: 'title', label: 'Title', inputId: 'ins-title', required: true, hint: 'Full paper title' },
    { key: 'authors', label: 'Authors', inputId: 'ins-new-author', required: true, hint: 'At least one author' },
    { key: 'year', label: 'Year', inputId: 'ins-year', required: true, hint: 'Conference year' },
    { key: 'venue', label: 'Conference', inputId: 'ins-venue', required: true, hint: 'Proceedings or conference name' },
    { key: 'pages', label: 'Pages', inputId: 'ins-pages', required: false, hint: 'Page range' },
    { key: 'publisher', label: 'Publisher', inputId: 'ins-publisher', required: false, hint: 'e.g. IEEE, ACM, Springer' },
    { key: 'doi', label: 'DOI', inputId: 'ins-doi', required: false, hint: 'Persistent DOI link' }
  ],
  book: [
    { key: 'title', label: 'Title', inputId: 'ins-title', required: true, hint: 'Book title' },
    { key: 'authors', label: 'Authors', inputId: 'ins-new-author', required: true, hint: 'Author(s) or editor(s)' },
    { key: 'year', label: 'Year', inputId: 'ins-year', required: true, hint: 'Publication year' },
    { key: 'publisher', label: 'Publisher', inputId: 'ins-publisher', required: true, hint: 'Publishing house' },
    { key: 'isbn', label: 'ISBN', inputId: 'ins-isbn', required: false, hint: 'ISBN-10 or ISBN-13' }
  ],
  chapter: [
    { key: 'title', label: 'Title', inputId: 'ins-title', required: true, hint: 'Chapter title' },
    { key: 'authors', label: 'Authors', inputId: 'ins-new-author', required: true, hint: 'Chapter author(s)' },
    { key: 'year', label: 'Year', inputId: 'ins-year', required: true, hint: 'Publication year' },
    { key: 'venue', label: 'Book title', inputId: 'ins-venue', required: true, hint: 'Parent book title' },
    { key: 'publisher', label: 'Publisher', inputId: 'ins-publisher', required: false, hint: 'Publishing house' },
    { key: 'pages', label: 'Pages', inputId: 'ins-pages', required: false, hint: 'Chapter page range' },
    { key: 'isbn', label: 'ISBN', inputId: 'ins-isbn', required: false, hint: 'ISBN of parent book' }
  ],
  thesis: [
    { key: 'title', label: 'Title', inputId: 'ins-title', required: true, hint: 'Thesis title' },
    { key: 'authors', label: 'Authors', inputId: 'ins-new-author', required: true, hint: 'Student / author name' },
    { key: 'year', label: 'Year', inputId: 'ins-year', required: true, hint: 'Graduation year' },
    { key: 'publisher', label: 'Institution', inputId: 'ins-publisher', required: true, hint: 'University / institution' },
    { key: 'url', label: 'URL', inputId: 'ins-url', required: false, hint: 'Repository link' }
  ],
  webpage: [
    { key: 'title', label: 'Title', inputId: 'ins-title', required: true, hint: 'Page title' },
    { key: 'url', label: 'URL', inputId: 'ins-url', required: true, hint: 'Web address' },
    { key: 'year', label: 'Year', inputId: 'ins-year', required: false, hint: 'Published year' },
    { key: 'venue', label: 'Website', inputId: 'ins-venue', required: false, hint: 'Site or organization name' }
  ]
};

const DEFAULT_COMPLETENESS_SPEC = [
  { key: 'title' as const, label: 'Title', inputId: 'ins-title', required: true, hint: 'Work title' },
  { key: 'authors' as const, label: 'Authors', inputId: 'ins-new-author', required: true, hint: 'At least one author' },
  { key: 'year' as const, label: 'Year', inputId: 'ins-year', required: true, hint: 'Publication year' },
  { key: 'venue' as const, label: 'Venue', inputId: 'ins-venue', required: false, hint: 'Source or repository' },
  { key: 'doi' as const, label: 'DOI', inputId: 'ins-doi', required: false, hint: 'Persistent DOI link' },
  { key: 'url' as const, label: 'URL', inputId: 'ins-url', required: false, hint: 'Direct URL' }
];

function isFieldFilled(input: CitationCompletenessInput, key: keyof CitationCompletenessInput): boolean {
  const val = input[key];
  if (key === 'authors') return Array.isArray(val) && val.length > 0;
  if (key === 'year') return typeof val === 'number' && Number.isFinite(val) && val > 0;
  return typeof val === 'string' && val.trim().length > 0;
}

export function analyzeCitationCompleteness(
  input: CitationCompletenessInput
): CitationCompletenessReport {
  const spec = COMPLETENESS_SPECS[input.item_type] ?? DEFAULT_COMPLETENESS_SPEC;
  const missingRequired: CitationCompletenessField[] = [];
  const missingRecommended: CitationCompletenessField[] = [];
  let filled = 0;

  for (const field of spec) {
    if (isFieldFilled(input, field.key)) {
      filled += 1;
    } else if (field.required) {
      missingRequired.push({
        key: field.key,
        label: field.label,
        inputId: field.inputId,
        required: true,
        hint: field.hint
      });
    } else {
      missingRecommended.push({
        key: field.key,
        label: field.label,
        inputId: field.inputId,
        required: false,
        hint: field.hint
      });
    }
  }

  const score = spec.length === 0 ? 100 : Math.round((filled / spec.length) * 100);
  return {
    score,
    complete: missingRequired.length === 0 && missingRecommended.length === 0,
    missingRequired,
    missingRecommended
  };
}

export type ItemTypeFieldKey =
  | 'venue'
  | 'volume'
  | 'issue'
  | 'pages'
  | 'publisher'
  | 'doi'
  | 'issn'
  | 'isbn'
  | 'arxiv_id'
  | 'date_issued'
  | 'url';

export interface ItemTypeFieldSchema {
  fields: Partial<Record<ItemTypeFieldKey, { label: string; placeholder: string }>>;
}

export function getItemTypeFieldSchema(type: ItemType): ItemTypeFieldSchema {
  switch (type) {
    case 'article-journal':
      return {
        fields: {
          venue: { label: 'Journal name', placeholder: 'Nature, IEEE Access…' },
          volume: { label: 'Volume', placeholder: '12' },
          issue: { label: 'Issue', placeholder: '3' },
          pages: { label: 'Pages', placeholder: '101-118' },
          doi: { label: 'DOI', placeholder: '10.1038/...' },
          issn: { label: 'ISSN', placeholder: '0028-0836' },
          url: { label: 'URL', placeholder: 'https://...' }
        }
      };
    case 'paper-conference':
      return {
        fields: {
          venue: { label: 'Conference / Proceedings', placeholder: 'IEEE ICC, NeurIPS…' },
          publisher: { label: 'Publisher', placeholder: 'IEEE, ACM, Springer…' },
          pages: { label: 'Pages', placeholder: '45-52' },
          doi: { label: 'DOI', placeholder: '10.1145/...' },
          url: { label: 'URL', placeholder: 'https://...' }
        }
      };
    case 'book':
      return {
        fields: {
          publisher: { label: 'Publisher', placeholder: 'MIT Press, Erlangga…' },
          isbn: { label: 'ISBN', placeholder: '978-0-262-03561-3' },
          pages: { label: 'Total pages', placeholder: '420' },
          doi: { label: 'DOI', placeholder: '10.1007/...' },
          url: { label: 'URL', placeholder: 'https://...' }
        }
      };
    case 'chapter':
      return {
        fields: {
          venue: { label: 'Book title', placeholder: 'Handbook of AI…' },
          publisher: { label: 'Publisher', placeholder: 'Springer…' },
          pages: { label: 'Pages', placeholder: '210-238' },
          isbn: { label: 'ISBN', placeholder: '978-...' },
          doi: { label: 'DOI', placeholder: '10.1007/...' },
          url: { label: 'URL', placeholder: 'https://...' }
        }
      };
    case 'thesis':
      return {
        fields: {
          publisher: { label: 'University / Institution', placeholder: 'Institut Teknologi Bandung…' },
          venue: { label: 'Department / Degree', placeholder: 'Doctoral dissertation, Informatics' },
          pages: { label: 'Total pages', placeholder: '165' },
          doi: { label: 'DOI', placeholder: '10.xxxx/...' },
          url: { label: 'Repository URL', placeholder: 'https://...' }
        }
      };
    case 'report':
      return {
        fields: {
          publisher: { label: 'Institution / Organization', placeholder: 'NIST, WHO…' },
          issue: { label: 'Report number', placeholder: 'TR-2025-01' },
          pages: { label: 'Pages', placeholder: '64' },
          doi: { label: 'DOI', placeholder: '10.xxxx/...' },
          url: { label: 'URL', placeholder: 'https://...' }
        }
      };
    case 'article':
      return {
        fields: {
          venue: { label: 'Preprint server / Repository', placeholder: 'arXiv, bioRxiv…' },
          arxiv_id: { label: 'arXiv ID', placeholder: '2401.12345' },
          doi: { label: 'DOI', placeholder: '10.48550/arXiv...' },
          url: { label: 'URL', placeholder: 'https://arxiv.org/abs/...' }
        }
      };
    case 'webpage':
      return {
        fields: {
          venue: { label: 'Website name', placeholder: 'MDN, Rust Book…' },
          date_issued: { label: 'Published / Accessed date', placeholder: '2026-12-27' },
          url: { label: 'URL', placeholder: 'https://...' }
        }
      };
    case 'dataset':
    case 'software':
      return {
        fields: {
          publisher: { label: 'Repository / Publisher', placeholder: 'Zenodo, GitHub…' },
          issue: { label: 'Version', placeholder: 'v1.2.0' },
          doi: { label: 'DOI', placeholder: '10.5281/zenodo...' },
          url: { label: 'URL', placeholder: 'https://...' }
        }
      };
    default:
      return {
        fields: {
          venue: { label: 'Source / Venue', placeholder: 'Journal, archive, or source' },
          publisher: { label: 'Publisher', placeholder: 'Publisher or institution' },
          pages: { label: 'Pages', placeholder: '1-10' },
          doi: { label: 'DOI', placeholder: '10.xxxx/...' },
          url: { label: 'URL', placeholder: 'https://...' }
        }
      };
  }
}
