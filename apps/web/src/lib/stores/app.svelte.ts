import { createApiClient, isTauriRuntime, type SitasiaApiClient } from '$lib/api/client';
import type {
  AiConfig,
  Attachment,
  CitationStyle,
  ClaimedResearcherProfile,
  Collection,
  DuplicateCandidate,
  Item,
  ItemDraft,
  ItemType,
  Note,
  SlrDecision,
  SmartCollection,
  SyncStatus,
  Tag,
  UpdateInfo,
  UpdateItemInput,
  User,
  Workspace,
  WorkspaceType
} from '$lib/api/types';
import {
  copyToClipboard,
  DEFAULT_CITATION_KEY_TEMPLATE,
  DEFAULT_PDF_FILENAME_TEMPLATE,
  formatAuthorsShort,
  formatPdfFilenameFromTemplate,
  generateCitationKeyFromTemplate,
  getItemSlr
} from '$lib/utils/format';
import { evaluateSmartCollection, filterItemsBySmartRule } from '$lib/utils/smart-collections';
import {
  LANGUAGE_OPTIONS,
  translate,
  type Language,
  type TranslationKey
} from '$lib/i18n';

export { LANGUAGE_OPTIONS, type Language, type TranslationKey };

export type LibraryView =
  | 'all'
  | 'favorites'
  | 'unread'
  | 'my-publications'
  | 'trash'
  | 'duplicates'
  | 'collection'
  | 'tag'
  | 'smart';

export type SortField = 'added' | 'updated' | 'year' | 'title' | 'author';
export type SortDir = 'asc' | 'desc';
export type ThemeMode = 'light' | 'dark';
export type ColorTheme = 'sitasia' | 'ocean' | 'forest' | 'plum' | 'terracotta' | 'graphite';
export type SettingsTab = 'general' | 'ai' | 'plugins' | 'desktop' | 'api-keys' | 'members';

export interface ColorThemeOption {
  id: ColorTheme;
  label: string;
  description: string;
  swatch: string;
  swatchDark: string;
  secondary: string;
}

export const COLOR_THEME_OPTIONS: ColorThemeOption[] = [
  {
    id: 'sitasia',
    label: 'Sitasia V4',
    description: 'Deep teal & coral',
    swatch: '#0e5a5f',
    swatchDark: '#239ba3',
    secondary: '#d94e28'
  },
  {
    id: 'ocean',
    label: 'Ocean',
    description: 'Academic blue',
    swatch: '#1d4ed8',
    swatchDark: '#60a5fa',
    secondary: '#0284c7'
  },
  {
    id: 'forest',
    label: 'Forest',
    description: 'Emerald journal',
    swatch: '#166534',
    swatchDark: '#34d399',
    secondary: '#b45309'
  },
  {
    id: 'plum',
    label: 'Plum',
    description: 'Royal violet',
    swatch: '#6d28d9',
    swatchDark: '#a78bfa',
    secondary: '#db2777'
  },
  {
    id: 'terracotta',
    label: 'Terracotta',
    description: 'Warm coral',
    swatch: '#c2410c',
    swatchDark: '#f06b46',
    secondary: '#0e5a5f'
  },
  {
    id: 'graphite',
    label: 'Graphite',
    description: 'Calm monochrome',
    swatch: '#334155',
    swatchDark: '#94a3b8',
    secondary: '#475569'
  }
];

export interface ListFilterState {
  itemType: ItemType | '';
  yearFrom: string;
  yearTo: string;
  readStatus: 'all' | 'unread' | 'read';
  favoriteOnly: boolean;
  pdfStatus: 'all' | 'has_pdf' | 'no_pdf';
  doiStatus: 'all' | 'has_doi' | 'no_doi';
  collectionId: string;
  tagId: string;
  slrDecision: 'all' | SlrDecision;
  retractedOnly: boolean;
}

function defaultListFilters(): ListFilterState {
  return {
    itemType: '',
    yearFrom: '',
    yearTo: '',
    readStatus: 'all',
    favoriteOnly: false,
    pdfStatus: 'all',
    doiStatus: 'all',
    collectionId: '',
    tagId: '',
    slrDecision: 'all',
    retractedOnly: false
  };
}

export interface PdfTab {
  id: string;
  attachment: Attachment;
  itemId: string;
  itemTitle: string;
  initialPage?: number;
}

export interface ToastMessage {
  id: number;
  message: string;
  kind: 'info' | 'success' | 'error';
}

const THEME_STORAGE_KEY = 'sitasia.theme';
const COLOR_THEME_STORAGE_KEY = 'sitasia.colorTheme';
const LANGUAGE_STORAGE_KEY = 'sitasia.lang';
const STYLE_STORAGE_KEY = 'sitasia.citationStyle';
const CITE_KEY_TPL_STORAGE_KEY = 'sitasia.citationKeyTemplate';
const PDF_NAME_TPL_STORAGE_KEY = 'sitasia.pdfFilenameTemplate';
const AUTO_RENAME_PDF_STORAGE_KEY = 'sitasia.autoRenamePdf';
const AI_CONFIG_STORAGE_KEY = 'sitasia.aiConfig';
const S2_API_KEY_STORAGE_KEY = 'sitasia.s2ApiKey';
const INSPECTOR_OPEN_KEY = 'sitasia.inspector_open';

const DEFAULT_AI_CONFIG: AiConfig = {
  provider: 'ollama',
  base_url: 'http://127.0.0.1:11434',
  model: 'llama3.2',
  api_key: '',
  embedding_model: 'nomic-embed-text'
};

export class SitasiaStore {
  readonly api: SitasiaApiClient = createApiClient();
  readonly isTauri: boolean = isTauriRuntime();

  // Auth & initialization
  user = $state<User | null>(null);
  authReady = $state(false);
  authLoading = $state(false);
  dataLoading = $state(false);

  // Theme & preferences
  theme = $state<ThemeMode>('light');
  colorTheme = $state<ColorTheme>('sitasia');
  language = $state<Language>('en');
  isOnline = $state<boolean>(typeof navigator !== 'undefined' ? navigator.onLine : true);
  private connectivityBound = false;
  defaultCitationStyle = $state<string>('apa');
  citationKeyTemplate = $state<string>(DEFAULT_CITATION_KEY_TEMPLATE);
  pdfFilenameTemplate = $state<string>(DEFAULT_PDF_FILENAME_TEMPLATE);
  autoRenamePdf = $state<boolean>(false);
  aiConfig = $state<AiConfig>({ ...DEFAULT_AI_CONFIG });
  semanticScholarApiKey = $state<string>('');

  // Workspace entities
  workspaces = $state<Workspace[]>([]);
  activeWorkspaceId = $state<string | null>(null);
  collections = $state<Collection[]>([]);
  tags = $state<Tag[]>([]);
  items = $state<Item[]>([]);
  trashItems = $state<Item[]>([]);
  duplicateCandidates = $state<DuplicateCandidate[]>([]);
  mergingAllDuplicates = $state(false);
  citationStyles = $state<CitationStyle[]>([
    { id: 'apa', name: 'APA 7th Edition', custom: false },
    { id: 'ieee', name: 'IEEE', custom: false },
    { id: 'vancouver', name: 'Vancouver (NLM)', custom: false },
    { id: 'chicago', name: 'Chicago Author-Date (18th ed.)', custom: false },
    { id: 'harvard', name: 'Harvard (Cite Them Right)', custom: false },
    { id: 'mla', name: 'MLA', custom: false },
    { id: 'indonesia-author-date', name: 'Indonesia Author-Date (Skripsi/Tesis — dkk.)', custom: false },
    { id: 'indonesia-ieee', name: 'Indonesia Numerik (IEEE / Jurnal SINTA)', custom: false },
    { id: 'latex-bibtex', name: 'LaTeX (\\cite{} + BibTeX)', custom: false },
    { id: 'latex-bibitem', name: 'LaTeX (\\cite{} + \\bibitem)', custom: false }
  ]);

  // Scoped cache for the currently selected item
  selectedItemId = $state<string | null>(null);
  selectedIds = $state<string[]>([]);
  checkedIds = $state<string[]>([]);
  selectedAttachments = $state<Attachment[]>([]);
  selectedNotes = $state<Note[]>([]);
  workspaceNotes = $state<Note[]>([]);
  inspectorLoading = $state(false);

  // Navigation, search & sort
  view = $state<LibraryView>('all');
  activeCollectionId = $state<string | null>(null);
  activeTagId = $state<string | null>(null);
  activeSmartId = $state<string | null>(null);
  smartCollections = $state<SmartCollection[]>([]);
  claimedProfile = $state<ClaimedResearcherProfile | null>(null);
  smartTagItemIds = $state<Record<string, string[]>>({});
  smartCollectionItemIds = $state<Record<string, string[]>>({});
  pdfItemIds = $state<Set<string>>(new Set());
  scopedItemIds = $state<Set<string> | null>(null);
  searchQuery = $state('');
  searching = $state(false);
  semanticSearchEnabled = $state(false);
  semanticSearching = $state(false);
  searchHitIds = $state<Set<string> | null>(null);
  searchSourcesById = $state<Record<string, string[]>>({});
  sortBy = $state<SortField>('added');
  sortDir = $state<SortDir>('desc');
  listFilters = $state<ListFilterState>(defaultListFilters());
  filterCollectionItemIds = $state<Set<string> | null>(null);
  filterTagItemIds = $state<Set<string> | null>(null);

  // Multi-tab PDF Reader
  openTabs = $state<PdfTab[]>([]);
  activeTabId = $state<string>('library');
  openingPdfItemId = $state<string | null>(null);

  // Modals & drawers
  commandPaletteOpen = $state(false);
  addIdentifierOpen = $state(false);
  newItemOpen = $state(false);
  importExportOpen = $state(false);
  citationModalOpen = $state(false);
  citationGraphOpen = $state(false);
  settingsOpen = $state(false);
  settingsTab = $state<SettingsTab>('general');
  aboutOpen = $state(false);
  smartCollectionModalOpen = $state(false);
  editingSmartCollection = $state<SmartCollection | null>(null);
  mobileSidebarOpen = $state(false);
  mobileInspectorOpen = $state(false);
  inspectorOpen = $state(true);

  // Desktop Sync & Updater state
  syncStatus = $state<SyncStatus | null>(null);
  syncing = $state(false);
  availableUpdate = $state<UpdateInfo | null>(null);
  checkingUpdates = $state(false);

  // Toasts
  toasts = $state<ToastMessage[]>([]);
  private nextToastId = 1;
  private searchTimer: ReturnType<typeof setTimeout> | null = null;

  // Derived selectors
  activeWorkspace = $derived(
    this.workspaces.find((w) => w.id === this.activeWorkspaceId) ?? null
  );

  personalWorkspaces = $derived(this.workspaces.filter((w) => w.type === 'personal'));
  groupWorkspaces = $derived(this.workspaces.filter((w) => w.type === 'group'));
  myPublicationItems = $derived(
    this.items.filter((i) => i.extra_json?.my_publication === true)
  );

  smartCollectionMatches = $derived.by(() => {
    const map = new Map<string, Item[]>();
    if (this.smartCollections.length === 0) return map;
    const ctx = {
      pdfItemIds: this.pdfItemIds,
      tagItemIds: this.smartTagItemIds,
      collectionItemIds: this.smartCollectionItemIds
    };
    for (const sc of this.smartCollections) {
      map.set(sc.id, filterItemsBySmartRule(this.items, sc, ctx));
    }
    return map;
  });

  smartCollectionCounts = $derived.by(() => {
    const counts: Record<string, number> = {};
    for (const [id, matched] of this.smartCollectionMatches) {
      counts[id] = matched.length;
    }
    return counts;
  });

  itemsById = $derived.by(() => {
    const map = new Map<string, Item>();
    for (const item of this.items) map.set(item.id, item);
    for (const item of this.trashItems) map.set(item.id, item);
    return map;
  });

  selectedItem = $derived(
    this.selectedItemId ? (this.itemsById.get(this.selectedItemId) ?? null) : null
  );

  activePdfTab = $derived(
    this.openTabs.find((t) => t.id === this.activeTabId) ?? null
  );

  activeFilterCount = $derived.by(() => {
    const f = this.listFilters;
    let count = 0;
    if (f.itemType) count += 1;
    if (f.yearFrom.trim()) count += 1;
    if (f.yearTo.trim()) count += 1;
    if (f.readStatus !== 'all') count += 1;
    if (f.favoriteOnly) count += 1;
    if (f.pdfStatus !== 'all') count += 1;
    if (f.doiStatus !== 'all') count += 1;
    if (f.collectionId) count += 1;
    if (f.tagId) count += 1;
    if (f.slrDecision !== 'all') count += 1;
    if (f.retractedOnly) count += 1;
    return count;
  });

  filteredItems = $derived.by(() => {
    let list: Item[];
    if (this.view === 'trash') {
      list = [...this.trashItems];
    } else if (this.view === 'smart' && this.activeSmartId) {
      list = [...(this.smartCollectionMatches.get(this.activeSmartId) ?? [])];
    } else {
      list = [...this.items];
    }

    if (this.view === 'favorites') {
      list = list.filter((i) => i.is_favorite);
    } else if (this.view === 'unread') {
      list = list.filter((i) => !i.is_read);
    } else if (this.view === 'my-publications') {
      list = list.filter((i) => i.extra_json?.my_publication === true);
    } else if ((this.view === 'collection' || this.view === 'tag') && this.scopedItemIds) {
      list = list.filter((i) => this.scopedItemIds!.has(i.id));
    }

    if (this.searchQuery.trim() && this.searchHitIds !== null && this.view !== 'trash') {
      list = list.filter((i) => this.searchHitIds!.has(i.id));
    } else if (this.searchQuery.trim() && this.view === 'trash') {
      const q = this.searchQuery.trim().toLowerCase();
      list = list.filter(
        (i) =>
          i.title.toLowerCase().includes(q) ||
          formatAuthorsShort(i.authors).toLowerCase().includes(q) ||
          (i.venue?.toLowerCase().includes(q) ?? false)
      );
    }

    if (this.view !== 'duplicates') {
      const f = this.listFilters;
      if (f.itemType) list = list.filter((i) => i.item_type === f.itemType);
      const yFrom = f.yearFrom.trim() ? Number.parseInt(f.yearFrom, 10) : NaN;
      if (Number.isFinite(yFrom)) list = list.filter((i) => i.year != null && i.year >= yFrom);
      const yTo = f.yearTo.trim() ? Number.parseInt(f.yearTo, 10) : NaN;
      if (Number.isFinite(yTo)) list = list.filter((i) => i.year != null && i.year <= yTo);
      if (f.readStatus === 'unread') list = list.filter((i) => !i.is_read);
      else if (f.readStatus === 'read') list = list.filter((i) => i.is_read);
      if (f.favoriteOnly) list = list.filter((i) => i.is_favorite);
      if (f.pdfStatus === 'has_pdf') list = list.filter((i) => this.pdfItemIds.has(i.id));
      else if (f.pdfStatus === 'no_pdf') list = list.filter((i) => !this.pdfItemIds.has(i.id));
      if (f.doiStatus === 'has_doi') list = list.filter((i) => Boolean(i.doi?.trim()));
      else if (f.doiStatus === 'no_doi') list = list.filter((i) => !i.doi?.trim());
      if (f.collectionId && this.filterCollectionItemIds) {
        list = list.filter((i) => this.filterCollectionItemIds!.has(i.id));
      }
      if (f.tagId && this.filterTagItemIds) {
        list = list.filter((i) => this.filterTagItemIds!.has(i.id));
      }
      if (f.slrDecision !== 'all') {
        list = list.filter((i) => getItemSlr(i).decision === f.slrDecision);
      }
      if (f.retractedOnly) {
        list = list.filter((i) => i.extra_json?.retracted === true);
      }
    }

    const dir = this.sortDir === 'asc' ? 1 : -1;
    switch (this.sortBy) {
      case 'year':
        list.sort((a, b) => ((a.year ?? 0) - (b.year ?? 0)) * dir);
        break;
      case 'title': {
        // Schwartzian transform avoids repeated lowercasing across 10k+ items.
        const keyed = list.map((item) => ({ item, key: item.title.toLowerCase() }));
        keyed.sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0) * dir);
        list = keyed.map((entry) => entry.item);
        break;
      }
      case 'author': {
        const keyed = list.map((item) => ({
          item,
          key: formatAuthorsShort(item.authors).toLowerCase()
        }));
        keyed.sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0) * dir);
        list = keyed.map((entry) => entry.item);
        break;
      }
      case 'added':
        // ISO-8601 UTC timestamps sort chronologically with direct string comparison.
        list.sort(
          (a, b) =>
            (a.created_at < b.created_at ? -1 : a.created_at > b.created_at ? 1 : 0) * dir
        );
        break;
      case 'updated':
      default:
        // ISO-8601 UTC timestamps sort chronologically with direct string comparison.
        list.sort(
          (a, b) =>
            (a.updated_at < b.updated_at ? -1 : a.updated_at > b.updated_at ? 1 : 0) * dir
        );
        break;
    }

    return list;
  });

  notify(message: string, kind: 'info' | 'success' | 'error' = 'info'): void {
    const id = this.nextToastId++;
    this.toasts = [...this.toasts, { id, message, kind }];
    setTimeout(() => {
      this.toasts = this.toasts.filter((t) => t.id !== id);
    }, 3600);
  }

  dismissToast(id: number): void {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  setTheme(mode: ThemeMode): void {
    this.theme = mode;
    if (typeof document !== 'undefined') {
      document.documentElement.classList.toggle('dark', mode === 'dark');
    }
    try {
      localStorage.setItem(THEME_STORAGE_KEY, mode);
    } catch {
      // ignore
    }
  }

  toggleTheme(): void {
    this.setTheme(this.theme === 'dark' ? 'light' : 'dark');
  }

  setColorTheme(themeId: ColorTheme): void {
    this.colorTheme = themeId;
    if (typeof document !== 'undefined') {
      document.documentElement.dataset.colorTheme = themeId;
    }
    try {
      localStorage.setItem(COLOR_THEME_STORAGE_KEY, themeId);
    } catch {
      // ignore
    }
  }

  setLanguage(lang: Language): void {
    this.language = lang;
    if (typeof document !== 'undefined') {
      document.documentElement.lang = lang;
    }
    try {
      localStorage.setItem(LANGUAGE_STORAGE_KEY, lang);
    } catch {
      // ignore
    }
  }

  t(key: TranslationKey): string {
    return translate(this.language, key);
  }

  setDefaultCitationStyle(styleId: string): void {
    this.defaultCitationStyle = styleId;
    try {
      localStorage.setItem(STYLE_STORAGE_KEY, styleId);
    } catch {
      // ignore
    }
  }

  setCitationKeyTemplate(template: string): void {
    this.citationKeyTemplate = template.trim() || DEFAULT_CITATION_KEY_TEMPLATE;
    try {
      localStorage.setItem(CITE_KEY_TPL_STORAGE_KEY, this.citationKeyTemplate);
    } catch {
      // ignore
    }
  }

  setPdfFilenameTemplate(template: string): void {
    this.pdfFilenameTemplate = template.trim() || DEFAULT_PDF_FILENAME_TEMPLATE;
    try {
      localStorage.setItem(PDF_NAME_TPL_STORAGE_KEY, this.pdfFilenameTemplate);
    } catch {
      // ignore
    }
  }

  setAutoRenamePdf(enabled: boolean): void {
    this.autoRenamePdf = enabled;
    try {
      localStorage.setItem(AUTO_RENAME_PDF_STORAGE_KEY, enabled ? '1' : '0');
    } catch {
      // ignore
    }
  }

  setAiConfig(next: AiConfig): void {
    this.aiConfig = {
      provider: next.provider,
      provider_name: next.provider_name?.trim() || undefined,
      base_url: next.base_url?.trim() || undefined,
      chat_path: next.chat_path?.trim() || undefined,
      embeddings_path: next.embeddings_path?.trim() || undefined,
      api_key_header: next.api_key_header?.trim() || undefined,
      model: next.model.trim() || 'llama3.2',
      api_key: next.api_key?.trim() || '',
      embedding_model: next.embedding_model?.trim() || undefined
    };
    try {
      localStorage.setItem(AI_CONFIG_STORAGE_KEY, JSON.stringify(this.aiConfig));
    } catch {
      // ignore
    }
  }

  setSemanticScholarApiKey(key: string): void {
    this.semanticScholarApiKey = key.trim();
    try {
      if (this.semanticScholarApiKey) {
        localStorage.setItem(S2_API_KEY_STORAGE_KEY, this.semanticScholarApiKey);
      } else {
        localStorage.removeItem(S2_API_KEY_STORAGE_KEY);
      }
    } catch {
      // ignore
    }
  }

  toggleSemanticSearch(): void {
    this.semanticSearchEnabled = !this.semanticSearchEnabled;
    if (this.searchQuery.trim()) {
      this.setSearchQuery(this.searchQuery);
    }
    this.notify(
      this.semanticSearchEnabled
        ? 'Hybrid Semantic Search enabled (with BM25 fallback)'
        : 'Switched to instant keyword search (FTS5 / GIN)',
      'info'
    );
  }

  requireOnline(featureLabel: string): boolean {
    if (this.isOnline) return true;
    this.notify(`You are offline — ${featureLabel} requires an active internet connection`, 'info');
    return false;
  }

  async triggerSync(): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid || !this.isTauri || !this.api.triggerSyncNow || this.syncing) return;
    if (!this.requireOnline('server sync')) return;
    this.syncing = true;
    try {
      const report = await this.api.triggerSyncNow(wid);
      if (this.api.getSyncStatus) {
        this.syncStatus = await this.api.getSyncStatus(wid);
      }
      await this.refreshWorkspaceData();
      this.notify(
        `Synced (↓${report.pulled} ↑${report.pushed}${report.conflicts_resolved ? ` · ${report.conflicts_resolved} merged` : ''})`,
        'success'
      );
    } catch (err) {
      if (this.api.getSyncStatus) {
        this.syncStatus = await this.api.getSyncStatus(wid).catch(() => this.syncStatus);
      }
      this.notify(err instanceof Error ? err.message : 'Sync failed', 'error');
    } finally {
      this.syncing = false;
    }
  }

  async checkForUpdates(silent = false): Promise<UpdateInfo | null> {
    if (!this.api.checkForUpdates || this.checkingUpdates) return null;
    if (!this.isOnline) {
      if (!silent) {
        this.notify('You are offline — update check requires an active internet connection', 'info');
      }
      return null;
    }
    this.checkingUpdates = true;
    try {
      const info = await this.api.checkForUpdates();
      this.availableUpdate = info;
      if (!silent) {
        if (info.update_available) {
          this.notify(`Update available: Sitasia v${info.latest_version}`, 'info');
        } else {
          this.notify(`Sitasia v${info.current_version} is up to date`, 'success');
        }
      }
      return info;
    } catch (err) {
      if (!silent) {
        this.notify(err instanceof Error ? err.message : 'Unable to check updates', 'error');
      }
      return null;
    } finally {
      this.checkingUpdates = false;
    }
  }

  async init(): Promise<void> {
    if (typeof document !== 'undefined') {
      this.theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
      try {
        const savedColorTheme = localStorage.getItem(COLOR_THEME_STORAGE_KEY) as ColorTheme | null;
        if (savedColorTheme && COLOR_THEME_OPTIONS.some((o) => o.id === savedColorTheme)) {
          this.colorTheme = savedColorTheme;
        }
        const savedLang = localStorage.getItem(LANGUAGE_STORAGE_KEY) as Language | null;
        if (savedLang === 'en' || savedLang === 'id') {
          this.language = savedLang;
        }
      } catch {
        // ignore
      }
      document.documentElement.dataset.colorTheme = this.colorTheme;
      document.documentElement.lang = this.language;
    }
    if (typeof window !== 'undefined' && !this.connectivityBound) {
      this.connectivityBound = true;
      this.isOnline = navigator.onLine;
      window.addEventListener('online', () => {
        this.isOnline = true;
      });
      window.addEventListener('offline', () => {
        this.isOnline = false;
      });
    }
    try {
      const savedStyle = localStorage.getItem(STYLE_STORAGE_KEY);
      if (savedStyle) this.defaultCitationStyle = savedStyle;
      const savedKeyTpl = localStorage.getItem(CITE_KEY_TPL_STORAGE_KEY);
      if (savedKeyTpl) this.citationKeyTemplate = savedKeyTpl;
      const savedPdfTpl = localStorage.getItem(PDF_NAME_TPL_STORAGE_KEY);
      if (savedPdfTpl) this.pdfFilenameTemplate = savedPdfTpl;
      const savedAutoRename = localStorage.getItem(AUTO_RENAME_PDF_STORAGE_KEY);
      if (savedAutoRename === '1') this.autoRenamePdf = true;
      const savedInspector = localStorage.getItem(INSPECTOR_OPEN_KEY);
      if (savedInspector === 'false') this.inspectorOpen = false;
      const savedS2Key = localStorage.getItem(S2_API_KEY_STORAGE_KEY);
      if (savedS2Key) this.semanticScholarApiKey = savedS2Key;
      const savedAi = localStorage.getItem(AI_CONFIG_STORAGE_KEY);
      if (savedAi) {
        const parsed = JSON.parse(savedAi) as Partial<AiConfig>;
        if (parsed.provider && parsed.model) {
          this.aiConfig = {
            provider: parsed.provider,
            provider_name: parsed.provider_name,
            base_url: parsed.base_url,
            chat_path: parsed.chat_path,
            embeddings_path: parsed.embeddings_path,
            api_key_header: parsed.api_key_header,
            model: parsed.model,
            api_key: parsed.api_key ?? '',
            embedding_model: parsed.embedding_model
          };
        }
      }
    } catch {
      // ignore
    }

    if (this.isTauri) {
      try {
        this.user = await this.api.me();
        await this.loadWorkspaces();
        void this.checkForUpdates(true);
      } catch (err) {
        this.notify(err instanceof Error ? err.message : 'Failed to initialize desktop library', 'error');
      } finally {
        this.authReady = true;
      }
      return;
    }

    const tokens = this.api.getTokens();
    if (!tokens) {
      this.authReady = true;
      return;
    }

    try {
      this.user = await this.api.me();
      await this.loadWorkspaces();
      void this.checkForUpdates(true);
    } catch {
      this.api.logout();
      this.user = null;
    } finally {
      this.authReady = true;
    }
  }

  async login(email: string, password: string): Promise<void> {
    this.authLoading = true;
    try {
      const res = await this.api.login(email, password);
      this.user = res.user;
      await this.loadWorkspaces();
      this.notify(`Signed in as ${res.user.display_name}`, 'success');
    } finally {
      this.authLoading = false;
    }
  }

  async register(input: {
    email: string;
    username: string;
    password: string;
    display_name?: string;
  }): Promise<void> {
    this.authLoading = true;
    try {
      const res = await this.api.register(input);
      this.user = res.user;
      await this.loadWorkspaces(res.workspace?.id);
      this.notify(`Welcome, ${res.user.display_name}`, 'success');
    } finally {
      this.authLoading = false;
    }
  }

  logout(): void {
    this.api.logout();
    this.user = null;
    this.workspaces = [];
    this.activeWorkspaceId = null;
    this.items = [];
    this.trashItems = [];
    this.collections = [];
    this.tags = [];
    this.openTabs = [];
    this.activeTabId = 'library';
    this.selectedItemId = null;
    this.selectedIds = [];
    this.checkedIds = [];
  }

  private normalizeWorkspace(raw: Workspace & { workspace_type?: WorkspaceType }): Workspace {
    return {
      ...raw,
      type: raw.type ?? raw.workspace_type ?? 'personal'
    };
  }

  async loadWorkspaces(preferredId?: string): Promise<void> {
    const raw = (await this.api.listWorkspaces()) as (Workspace & { workspace_type?: WorkspaceType })[];
    this.workspaces = raw.map((w) => this.normalizeWorkspace(w));
    if (this.workspaces.length === 0) return;
    const nextId =
      preferredId && this.workspaces.some((w) => w.id === preferredId)
        ? preferredId
        : this.workspaces[0].id;
    await this.selectWorkspace(nextId);
  }

  hideInspector(): void {
    this.inspectorOpen = false;
    this.mobileInspectorOpen = false;
    try {
      localStorage.setItem(INSPECTOR_OPEN_KEY, 'false');
    } catch {
      // ignore storage errors
    }
  }

  showInspector(): void {
    this.inspectorOpen = true;
    try {
      localStorage.setItem(INSPECTOR_OPEN_KEY, 'true');
    } catch {
      // ignore storage errors
    }
    if (typeof window !== 'undefined' && window.innerWidth < 1024) {
      this.mobileInspectorOpen = true;
    }
  }

  toggleInspector(): void {
    if (typeof window !== 'undefined' && window.innerWidth < 1024) {
      this.mobileInspectorOpen = !this.mobileInspectorOpen;
      return;
    }
    if (this.inspectorOpen) {
      this.hideInspector();
    } else {
      this.showInspector();
    }
  }

  openSettings(tab?: SettingsTab): void {
    if (tab) this.settingsTab = tab;
    this.settingsOpen = true;
  }

  async createWorkspace(name: string): Promise<void> {
    const raw = (await this.api.createWorkspace(name, 'group')) as Workspace & {
      workspace_type?: WorkspaceType;
    };
    const ws = this.normalizeWorkspace({ ...raw, type: raw.type ?? raw.workspace_type ?? 'group' });
    this.workspaces = [...this.workspaces.filter((w) => w.id !== ws.id), ws];
    await this.selectWorkspace(ws.id);
    this.notify(`Created group "${ws.name}"`, 'success');
  }

  async deleteWorkspace(wid: string): Promise<void> {
    const ws = this.workspaces.find((w) => w.id === wid);
    if (!ws) return;
    if (ws.type !== 'group') {
      this.notify('Personal workspace cannot be deleted', 'error');
      return;
    }
    await this.api.deleteWorkspace(wid);
    this.workspaces = this.workspaces.filter((w) => w.id !== wid);
    try {
      localStorage.removeItem(this.smartStorageKey(wid));
      localStorage.removeItem(this.claimedProfileStorageKey(wid));
    } catch {
      // ignore storage errors
    }
    if (this.activeWorkspaceId === wid) {
      const fallback = this.personalWorkspaces[0] ?? this.workspaces[0] ?? null;
      if (fallback) {
        await this.selectWorkspace(fallback.id);
      } else {
        this.activeWorkspaceId = null;
        this.items = [];
        this.trashItems = [];
        this.collections = [];
        this.tags = [];
      }
    }
    this.notify(`Group "${ws.name}" deleted`, 'info');
  }

  private claimedProfileStorageKey(wid: string): string {
    return `sitasia.claimedProfile.${wid}`;
  }

  private loadClaimedProfile(wid: string): void {
    try {
      const raw = localStorage.getItem(this.claimedProfileStorageKey(wid));
      this.claimedProfile = raw ? (JSON.parse(raw) as ClaimedResearcherProfile) : null;
    } catch {
      this.claimedProfile = null;
    }
  }

  setClaimedProfile(profile: ClaimedResearcherProfile | null): void {
    this.claimedProfile = profile;
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    try {
      if (profile) {
        localStorage.setItem(this.claimedProfileStorageKey(wid), JSON.stringify(profile));
      } else {
        localStorage.removeItem(this.claimedProfileStorageKey(wid));
      }
    } catch {
      // ignore
    }
  }

  async toggleMyPublication(itemId: string): Promise<void> {
    const item = this.itemsById.get(itemId);
    if (!item) return;
    const nextFlag = item.extra_json?.my_publication !== true;
    await this.updateItem(itemId, {
      extra_json: {
        ...item.extra_json,
        my_publication: nextFlag
      }
    });
    this.notify(
      nextFlag ? 'Marked as My Publication' : 'Removed from My Publications',
      'success'
    );
  }

  private smartStorageKey(wid: string): string {
    return `sitasia.smartCollections.${wid}`;
  }

  private loadSmartCollections(wid: string): void {
    try {
      const raw = localStorage.getItem(this.smartStorageKey(wid));
      this.smartCollections = raw ? (JSON.parse(raw) as SmartCollection[]) : [];
    } catch {
      this.smartCollections = [];
    }
    void this.refreshSmartTagCaches(wid);
  }

  private persistSmartCollections(): void {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    try {
      localStorage.setItem(this.smartStorageKey(wid), JSON.stringify(this.smartCollections));
    } catch {
      // ignore storage errors
    }
  }

  private async refreshSmartTagCaches(wid: string): Promise<void> {
    const tagIds = Array.from(
      new Set(
        this.smartCollections
          .map((s) => s.tag_id)
          .filter((id): id is string => Boolean(id))
      )
    );
    const colIds = Array.from(
      new Set(
        this.smartCollections
          .map((s) => s.collection_id)
          .filter((id): id is string => Boolean(id))
      )
    );

    if (tagIds.length === 0) {
      if (Object.keys(this.smartTagItemIds).length > 0) {
        this.smartTagItemIds = {};
      }
    } else {
      const entries = await Promise.all(
        tagIds.map(async (tid) => {
          try {
            const rows = await this.api.listItems(wid, { tag_id: tid, is_trashed: false, limit: 500 });
            return [tid, rows.map((r) => r.id)] as const;
          } catch {
            return [tid, [] as string[]] as const;
          }
        })
      );
      this.smartTagItemIds = Object.fromEntries(entries);
    }

    if (colIds.length === 0) {
      if (Object.keys(this.smartCollectionItemIds).length > 0) {
        this.smartCollectionItemIds = {};
      }
    } else {
      const entries = await Promise.all(
        colIds.map(async (cid) => {
          try {
            const rows = await this.api.listItems(wid, {
              collection_id: cid,
              is_trashed: false,
              limit: 500
            });
            return [cid, rows.map((r) => r.id)] as const;
          } catch {
            return [cid, [] as string[]] as const;
          }
        })
      );
      this.smartCollectionItemIds = Object.fromEntries(entries);
    }
  }

  matchesSmartCollection(item: Item, rule: Omit<SmartCollection, 'id'>): boolean {
    return evaluateSmartCollection(item, rule, {
      pdfItemIds: this.pdfItemIds,
      tagItemIds: this.smartTagItemIds,
      collectionItemIds: this.smartCollectionItemIds
    });
  }

  countSmartCollection(rule: Omit<SmartCollection, 'id'>): number {
    return filterItemsBySmartRule(this.items, rule, {
      pdfItemIds: this.pdfItemIds,
      tagItemIds: this.smartTagItemIds,
      collectionItemIds: this.smartCollectionItemIds
    }).length;
  }

  openCreateSmartCollection(): void {
    this.editingSmartCollection = null;
    this.smartCollectionModalOpen = true;
  }

  openCitationGraph(): void {
    if (!this.selectedItem) {
      this.notify('Select a reference first to explore its citation graph', 'info');
      return;
    }
    this.citationGraphOpen = true;
  }

  async selectItemByCitationKey(citationKey: string): Promise<boolean> {
    const target = citationKey.trim().toLowerCase();
    if (!target) return false;
    const match = this.items.find((i) => i.citation_key.toLowerCase() === target);
    if (!match) {
      this.notify(`No reference found with citation key "${citationKey}"`, 'info');
      return false;
    }
    this.activeTabId = 'library';
    await this.selectItem(match.id, { openDrawer: true });
    return true;
  }

  openEditSmartCollection(rule: SmartCollection): void {
    this.editingSmartCollection = rule;
    this.smartCollectionModalOpen = true;
  }

  async saveSmartCollection(input: Omit<SmartCollection, 'id'>, existingId?: string): Promise<void> {
    if (existingId) {
      this.smartCollections = this.smartCollections.map((sc) =>
        sc.id === existingId ? { ...input, id: existingId } : sc
      );
    } else {
      const id =
        typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
          ? crypto.randomUUID()
          : `smart-${Date.now()}`;
      this.smartCollections = [...this.smartCollections, { ...input, id }];
    }
    this.persistSmartCollections();
    if (this.activeWorkspaceId) {
      await this.refreshSmartTagCaches(this.activeWorkspaceId);
    }
    this.notify(existingId ? 'Smart collection updated' : 'Smart collection created', 'success');
  }

  deleteSmartCollection(id: string): void {
    this.smartCollections = this.smartCollections.filter((sc) => sc.id !== id);
    this.persistSmartCollections();
    if (this.view === 'smart' && this.activeSmartId === id) {
      void this.setView('all');
    }
    this.notify('Smart collection deleted', 'info');
  }

  async setFilterCollection(collectionId: string): Promise<void> {
    this.listFilters.collectionId = collectionId;
    if (!collectionId || !this.activeWorkspaceId) {
      this.filterCollectionItemIds = null;
      return;
    }
    try {
      const rows = await this.api.listItems(this.activeWorkspaceId, {
        collection_id: collectionId,
        is_trashed: false,
        limit: 500
      });
      this.filterCollectionItemIds = new Set(rows.map((r) => r.id));
    } catch {
      this.filterCollectionItemIds = new Set();
    }
  }

  async setFilterTag(tagId: string): Promise<void> {
    this.listFilters.tagId = tagId;
    if (!tagId || !this.activeWorkspaceId) {
      this.filterTagItemIds = null;
      return;
    }
    try {
      const rows = await this.api.listItems(this.activeWorkspaceId, {
        tag_id: tagId,
        is_trashed: false,
        limit: 500
      });
      this.filterTagItemIds = new Set(rows.map((r) => r.id));
    } catch {
      this.filterTagItemIds = new Set();
    }
  }

  resetListFilters(): void {
    this.listFilters = defaultListFilters();
    this.filterCollectionItemIds = null;
    this.filterTagItemIds = null;
  }

  async selectWorkspace(wid: string): Promise<void> {
    this.activeWorkspaceId = wid;
    this.view = 'all';
    this.activeCollectionId = null;
    this.activeTagId = null;
    this.activeSmartId = null;
    this.scopedItemIds = null;
    this.searchQuery = '';
    this.searchHitIds = null;
    this.resetListFilters();
    this.openTabs = [];
    this.activeTabId = 'library';
    this.selectedItemId = null;
    this.selectedIds = [];
    this.checkedIds = [];
    this.loadSmartCollections(wid);
    this.loadClaimedProfile(wid);
    await this.refreshWorkspaceData();
  }

  private async fetchAllItems(wid: string, isTrashed: boolean): Promise<Item[]> {
    const pageSize = 500;
    const maxTotal = 10_000;
    const out: Item[] = [];
    for (let offset = 0; offset < maxTotal; offset += pageSize) {
      const batch = await this.api.listItems(wid, {
        is_trashed: isTrashed,
        limit: pageSize,
        offset
      });
      out.push(...batch);
      if (batch.length < pageSize) break;
    }
    return out;
  }

  async refreshWorkspaceData(): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    this.dataLoading = true;
    try {
      const [items, trash, collections, tags, styles, duplicates, allNotes] = await Promise.all([
        this.fetchAllItems(wid, false),
        this.fetchAllItems(wid, true),
        this.api.listCollections(wid),
        this.api.listTags(wid),
        this.api.listStyles(wid).catch(() => this.citationStyles),
        this.api.findDuplicates(wid).catch(() => [] as DuplicateCandidate[]),
        this.api.listNotes(wid).catch(() => [] as Note[])
      ]);
      let pdfIds: Set<string>;
      if (items.length === 0 || items.some((i) => typeof i.has_pdf === 'boolean')) {
        pdfIds = new Set(items.filter((i) => i.has_pdf === true).map((i) => i.id));
      } else {
        const withPdf = await this.api
          .listItems(wid, { is_trashed: false, has_pdf: true, limit: 500 })
          .catch(() => [] as Item[]);
        pdfIds = new Set(withPdf.map((i) => i.id));
      }
      this.items = items;
      this.trashItems = trash;
      this.collections = collections;
      this.tags = tags;
      this.citationStyles = styles;
      this.duplicateCandidates = duplicates;
      this.workspaceNotes = allNotes;
      this.pdfItemIds = pdfIds;
      await this.refreshSmartTagCaches(wid);

      if (this.selectedItemId && !this.itemsById.has(this.selectedItemId)) {
        this.selectedItemId = null;
        this.selectedAttachments = [];
        this.selectedNotes = [];
      } else if (this.selectedItemId) {
        await this.loadSelectedDetails(this.selectedItemId);
      }
    } catch (err) {
      this.notify(err instanceof Error ? err.message : 'Failed to load workspace data', 'error');
    } finally {
      this.dataLoading = false;
    }
  }

  async setView(view: LibraryView, id?: string): Promise<void> {
    this.view = view;
    this.activeTabId = 'library';
    this.mobileSidebarOpen = false;
    this.activeCollectionId = view === 'collection' ? (id ?? null) : null;
    this.activeTagId = view === 'tag' ? (id ?? null) : null;
    this.activeSmartId = view === 'smart' ? (id ?? null) : null;
    this.scopedItemIds = null;

    const wid = this.activeWorkspaceId;
    if (!wid) return;

    if (view === 'collection' && id) {
      const scoped = await this.api.listItems(wid, { collection_id: id, is_trashed: false, limit: 500 });
      this.scopedItemIds = new Set(scoped.map((i) => i.id));
    } else if (view === 'tag' && id) {
      const scoped = await this.api.listItems(wid, { tag_id: id, is_trashed: false, limit: 500 });
      this.scopedItemIds = new Set(scoped.map((i) => i.id));
    } else if (view === 'smart' && id) {
      const rule = this.smartCollections.find((s) => s.id === id);
      const missingTag = Boolean(rule?.tag_id && !(rule.tag_id in this.smartTagItemIds));
      const missingCol = Boolean(
        rule?.collection_id && !(rule.collection_id in this.smartCollectionItemIds)
      );
      if (missingTag || missingCol) {
        await this.refreshSmartTagCaches(wid);
      }
    } else if (view === 'duplicates') {
      this.duplicateCandidates = await this.api.findDuplicates(wid);
    }
  }

  setSearchQuery(query: string): void {
    this.searchQuery = query;
    if (this.searchTimer) clearTimeout(this.searchTimer);
    const trimmed = query.trim();
    if (!trimmed) {
      this.searching = false;
      this.searchHitIds = null;
      this.searchSourcesById = {};
      return;
    }
    this.searching = true;
    this.searchTimer = setTimeout(async () => {
      const wid = this.activeWorkspaceId;
      if (!wid) {
        this.searching = false;
        return;
      }
      try {
        if (this.semanticSearchEnabled) {
          this.semanticSearching = true;
          const res = await this.api.semanticSearch(wid, trimmed, this.aiConfig, 40);
          const hitIds = new Set<string>();
          const sources: Record<string, string[]> = {};
          for (const hit of res.hits) {
            hitIds.add(hit.item_id);
            sources[hit.item_id] = [`${hit.mode === 'hybrid' ? 'semantic' : 'bm25'} ${Math.round(hit.score * 100)}%`];
          }
          this.searchHitIds = hitIds;
          this.searchSourcesById = sources;
          if (res.warning) {
            this.notify(res.warning, 'info');
          }
        } else {
          const res = await this.api.search(wid, {
            q: trimmed,
            collection_id: this.activeCollectionId ?? undefined,
            tag_id: this.activeTagId ?? undefined,
            limit: 200
          });
          const hitIds = new Set<string>();
          const sources: Record<string, string[]> = {};
          for (const hit of res.hits) {
            hitIds.add(hit.item.id);
            sources[hit.item.id] = hit.matched_sources;
          }
          this.searchHitIds = hitIds;
          this.searchSourcesById = sources;
        }
      } catch (err) {
        this.notify(err instanceof Error ? err.message : 'Search failed', 'error');
      } finally {
        this.searching = false;
        this.semanticSearching = false;
      }
    }, this.semanticSearchEnabled ? 350 : 180);
  }

  toggleChecked(itemId: string): void {
    if (this.checkedIds.includes(itemId)) {
      this.checkedIds = this.checkedIds.filter((id) => id !== itemId);
    } else {
      this.checkedIds = [...this.checkedIds, itemId];
    }
  }

  setCheckedIds(ids: string[]): void {
    this.checkedIds = Array.from(new Set(ids));
  }

  toggleCheckAll(visibleIds: string[]): void {
    if (visibleIds.length === 0) return;
    const allChecked = visibleIds.every((id) => this.checkedIds.includes(id));
    if (allChecked) {
      const drop = new Set(visibleIds);
      this.checkedIds = this.checkedIds.filter((id) => !drop.has(id));
    } else {
      this.checkedIds = Array.from(new Set([...this.checkedIds, ...visibleIds]));
    }
  }

  clearChecked(): void {
    this.checkedIds = [];
  }

  async selectItem(itemId: string | null, opts: { multi?: boolean; openDrawer?: boolean } = {}): Promise<void> {
    if (!itemId) {
      this.selectedItemId = null;
      this.selectedIds = [];
      this.selectedAttachments = [];
      this.selectedNotes = [];
      return;
    }

    if (opts.multi) {
      const set = new Set(this.selectedIds);
      if (set.has(itemId)) {
        set.delete(itemId);
      } else {
        set.add(itemId);
      }
      this.selectedIds = Array.from(set);
    } else {
      this.selectedIds = [itemId];
    }

    this.selectedItemId = itemId;
    if (opts.openDrawer && typeof window !== 'undefined' && window.innerWidth < 1024) {
      this.mobileInspectorOpen = true;
    }
    await this.loadSelectedDetails(itemId);
  }

  async loadSelectedDetails(itemId: string): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    this.inspectorLoading = true;
    try {
      const [attachments, notes] = await Promise.all([
        this.api.listAttachments(wid, itemId),
        this.api.listNotes(wid, itemId)
      ]);
      if (this.selectedItemId === itemId) {
        this.selectedAttachments = attachments;
        this.selectedNotes = notes;
      }
    } catch {
      // non-fatal detail load failure
    } finally {
      if (this.selectedItemId === itemId) {
        this.inspectorLoading = false;
      }
    }
  }

  async createItem(draft: ItemDraft, collectionId?: string | null): Promise<Item | null> {
    const wid = this.activeWorkspaceId;
    if (!wid) return null;
    const item = await this.api.createItem(wid, draft);
    this.items = [item, ...this.items];
    if (collectionId) {
      await this.api.addItemToCollection(wid, collectionId, item.id);
      if (this.activeCollectionId === collectionId && this.scopedItemIds) {
        const next = new Set(this.scopedItemIds);
        next.add(item.id);
        this.scopedItemIds = next;
      }
    }
    await this.selectItem(item.id);
    this.duplicateCandidates = await this.api.findDuplicates(wid).catch(() => this.duplicateCandidates);
    this.notify('Reference added to library', 'success');
    return item;
  }

  async updateItem(itemId: string, patch: UpdateItemInput): Promise<Item | null> {
    const wid = this.activeWorkspaceId;
    if (!wid) return null;
    const updated = await this.api.updateItem(wid, itemId, patch);
    if (updated.is_trashed) {
      this.items = this.items.filter((i) => i.id !== itemId);
      this.trashItems = [updated, ...this.trashItems.filter((i) => i.id !== itemId)];
    } else {
      this.trashItems = this.trashItems.filter((i) => i.id !== itemId);
      const exists = this.items.some((i) => i.id === itemId);
      this.items = exists
        ? this.items.map((i) => (i.id === itemId ? updated : i))
        : [updated, ...this.items];
    }
    return updated;
  }

  async deleteItemPermanently(itemId: string): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    await this.api.deleteItem(wid, itemId);
    this.items = this.items.filter((i) => i.id !== itemId);
    this.trashItems = this.trashItems.filter((i) => i.id !== itemId);
    if (this.selectedItemId === itemId) {
      this.selectedItemId = null;
      this.selectedAttachments = [];
      this.selectedNotes = [];
    }
    this.notify('Reference deleted', 'info');
  }

  async uploadPdfFiles(files: File[], targetItemId?: string | null): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid || files.length === 0) return;

    const parseHintAuthors = (raw?: string | null) => {
      if (!raw?.trim()) return [];
      return raw
        .split(/[;]|,\s+(?=[A-Z][a-z]+\s+[A-Z])/)
        .map((s) => s.trim())
        .filter(Boolean)
        .map((entry) => {
          const parts = entry.split(/\s+/);
          return {
            family: parts[parts.length - 1],
            given: parts.length > 1 ? parts.slice(0, -1).join(' ') : undefined
          };
        });
    };

    const isCrypticPdfFilename = (fileName: string): boolean => {
      const stem = fileName.replace(/\.pdf$/i, '').trim();
      if (stem.length < 5) return true;
      const lower = stem.toLowerCase();
      if (/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(stem)) return true;
      if (/^\d+$/.test(stem)) return true;
      if (/^1-s2\.0-/i.test(stem)) return true;
      if (/^s\d{5}-\d{3}-\d{5}-[0-9a-z]$/i.test(stem)) return true;
      if (/^pii[_-]/i.test(stem)) return true;
      if (/^(download|document|untitled|paper|article|manuscript|fulltext|main|export|view|file|scan|img)[_-]?\d*$/i.test(lower)) {
        return true;
      }
      if (/^[0-9a-f_-]{12,}$/i.test(stem)) return true;
      const compact = stem.replace(/[_\-\s]+/g, '');
      const digitRatio = (compact.match(/\d/g)?.length ?? 0) / Math.max(1, compact.length);
      if (digitRatio > 0.55) return true;
      const alphaWords = stem.split(/[^a-zA-Z]+/).filter((w) => w.length >= 3);
      return alphaWords.length < 2 && !/\s/.test(stem);
    };

    const titleTokenOverlap = (a: string, b: string): number => {
      const norm = (s: string) =>
        new Set(
          s
            .toLowerCase()
            .replace(/[^a-z0-9\s]/g, ' ')
            .split(/\s+/)
            .filter((t) => t.length >= 3)
        );
      const sa = norm(a);
      const sb = norm(b);
      if (sa.size === 0 || sb.size === 0) return 0;
      let shared = 0;
      for (const token of sa) {
        if (sb.has(token)) shared += 1;
      }
      return shared / Math.min(sa.size, sb.size);
    };

    if (files.length > 1 && !targetItemId) {
      this.notify(`Importing ${files.length} PDF files & extracting metadata…`, 'info');
    }

    for (const file of files) {
      try {
        let itemId = targetItemId ?? null;
        const originalCryptic = isCrypticPdfFilename(file.name);
        const cleanTitle =
          file.name.replace(/\.pdf$/i, '').replace(/[_-]+/g, ' ').trim() || 'Untitled PDF';
        if (!itemId) {
          const created = await this.api.createItem(wid, {
            item_type: 'article-journal',
            title: cleanTitle,
            authors: []
          });
          this.items = [created, ...this.items];
          itemId = created.id;
          if (this.activeCollectionId) {
            await this.api.addItemToCollection(wid, this.activeCollectionId, itemId);
            if (this.scopedItemIds) {
              const nextScope = new Set(this.scopedItemIds);
              nextScope.add(itemId);
              this.scopedItemIds = nextScope;
            }
          }
        }

        const targetItem = targetItemId ? this.itemsById.get(targetItemId) : undefined;
        const uploadFile =
          this.autoRenamePdf && targetItem
            ? new File(
                [file],
                formatPdfFilenameFromTemplate(this.pdfFilenameTemplate, {
                  authors: targetItem.authors,
                  year: targetItem.year,
                  title: targetItem.title,
                  venue: targetItem.venue
                }),
                { type: file.type || 'application/pdf' }
              )
            : file;

        const res = await this.api.uploadAttachment(wid, itemId, uploadFile);
        const nextPdfIds = new Set(this.pdfItemIds);
        nextPdfIds.add(itemId);
        this.pdfItemIds = nextPdfIds;

        if (!targetItemId) {
          let enriched: ItemDraft | null = null;
          let sourceLabel = '';
          const titleHint = res.title_hint?.trim() || '';
          const searchCandidate = titleHint || (!originalCryptic ? cleanTitle : '');

          if (this.isOnline) {
            if (res.detected_doi) {
              try {
                enriched = await this.api.lookupIdentifier(res.detected_doi);
                sourceLabel = `DOI ${res.detected_doi}`;
              } catch {
                enriched = null;
              }
            }
            if (!enriched && res.detected_arxiv_id) {
              try {
                enriched = await this.api.lookupIdentifier(`arxiv:${res.detected_arxiv_id}`);
                sourceLabel = `arXiv:${res.detected_arxiv_id}`;
              } catch {
                enriched = null;
              }
            }
            if (!enriched && searchCandidate.length >= 8) {
              try {
                enriched = await this.api.lookupByTitle(searchCandidate);
                if (enriched) sourceLabel = 'Crossref title match';
              } catch {
                enriched = null;
              }
            }
            if (!enriched && searchCandidate.length >= 8) {
              try {
                const searchRes = await this.api.searchPapers({
                  query: searchCandidate,
                  sources: ['openalex', 'crossref', 'semantic_scholar'],
                  limit: 3,
                  s2_api_key: this.semanticScholarApiKey || undefined
                });
                const best = searchRes.results.find(
                  (r) => titleTokenOverlap(searchCandidate, r.title) >= 0.55
                );
                if (best) {
                  enriched = {
                    item_type: best.item_type,
                    title: best.title,
                    authors: best.authors,
                    year: best.year ?? undefined,
                    venue: best.venue ?? undefined,
                    publisher: best.publisher ?? undefined,
                    doi: best.doi ?? undefined,
                    arxiv_id: best.arxiv_id ?? undefined,
                    url: best.url ?? undefined,
                    abstract_text: best.abstract_text ?? undefined
                  };
                  sourceLabel = `${best.sources[0] ?? 'scholarly'} search match`;
                }
              } catch {
                enriched = null;
              }
            }
          }

          const hintAuthors = parseHintAuthors(res.author_hint);
          let finalItem: Item | null = null;
          let renamedNotice = '';

          if (enriched) {
            const mergedTitle = enriched.title || titleHint || cleanTitle;
            const mergedAuthors = enriched.authors.length > 0 ? enriched.authors : hintAuthors;
            const mergedYear = enriched.year ?? res.year_hint ?? undefined;
            const mergedVenue = enriched.venue ?? res.venue_hint ?? undefined;
            const nextKey = generateCitationKeyFromTemplate(this.citationKeyTemplate, {
              authors: mergedAuthors,
              year: mergedYear,
              title: mergedTitle,
              venue: mergedVenue
            });
            finalItem = await this.api.updateItem(wid, itemId, {
              item_type: enriched.item_type,
              title: mergedTitle,
              authors: mergedAuthors,
              year: mergedYear,
              date_issued: enriched.date_issued ?? undefined,
              venue: mergedVenue,
              volume: enriched.volume ?? undefined,
              issue: enriched.issue ?? undefined,
              pages: enriched.pages ?? undefined,
              publisher: enriched.publisher ?? undefined,
              doi: enriched.doi ?? res.detected_doi ?? undefined,
              isbn: enriched.isbn ?? undefined,
              issn: enriched.issn ?? undefined,
              arxiv_id: enriched.arxiv_id ?? res.detected_arxiv_id ?? undefined,
              url: enriched.url ?? undefined,
              abstract_text: enriched.abstract_text ?? undefined,
              citation_key: nextKey
            });
            this.items = this.items.map((i) => (i.id === itemId ? finalItem! : i));
          } else if (
            titleHint ||
            hintAuthors.length > 0 ||
            res.year_hint ||
            res.venue_hint ||
            res.detected_doi ||
            res.detected_arxiv_id
          ) {
            const mergedTitle = titleHint || cleanTitle;
            const nextKey = generateCitationKeyFromTemplate(this.citationKeyTemplate, {
              authors: hintAuthors,
              year: res.year_hint ?? undefined,
              title: mergedTitle,
              venue: res.venue_hint ?? undefined
            });
            finalItem = await this.api.updateItem(wid, itemId, {
              title: mergedTitle,
              authors: hintAuthors.length > 0 ? hintAuthors : undefined,
              year: res.year_hint ?? undefined,
              venue: res.venue_hint ?? undefined,
              doi: res.detected_doi ?? undefined,
              arxiv_id: res.detected_arxiv_id ?? undefined,
              citation_key: nextKey
            });
            this.items = this.items.map((i) => (i.id === itemId ? finalItem! : i));
          }

          if (
            finalItem &&
            (this.autoRenamePdf || originalCryptic) &&
            !isCrypticPdfFilename(`${finalItem.title}.pdf`)
          ) {
            const newFilename = formatPdfFilenameFromTemplate(this.pdfFilenameTemplate, {
              authors: finalItem.authors,
              year: finalItem.year,
              title: finalItem.title,
              venue: finalItem.venue
            });
            if (newFilename && newFilename !== res.attachment.file_name) {
              try {
                const renamed = await this.api.renameAttachment(wid, res.attachment.id, newFilename);
                if (this.selectedItemId === itemId) {
                  this.selectedAttachments = this.selectedAttachments.map((a) =>
                    a.id === renamed.id ? renamed : a
                  );
                }
                renamedNotice = ` · renamed to ${renamed.file_name}`;
              } catch {
                // Keep original filename if rename fails
              }
            }
          }

          if (finalItem && enriched) {
            this.notify(
              `Imported & extracted "${finalItem.title}" (${sourceLabel})${renamedNotice}`,
              'success'
            );
          } else if (finalItem) {
            this.notify(
              `Imported "${finalItem.title}" using PDF metadata hints${res.deduplicated ? ' · deduplicated' : ''}${renamedNotice}`,
              'success'
            );
          } else {
            this.notify(
              res.deduplicated
                ? `Attached "${file.name}" (deduplicated via SHA-256)`
                : `Uploaded "${file.name}"`,
              'success'
            );
          }
        } else {
          this.notify(
            res.deduplicated
              ? `Attached "${file.name}" (deduplicated via SHA-256)`
              : `Uploaded "${file.name}"`,
            'success'
          );
        }

        await this.selectItem(itemId);
      } catch (err) {
        this.notify(err instanceof Error ? err.message : `Failed to upload ${file.name}`, 'error');
      }
    }
  }

  openPdfTab(attachment: Attachment, itemTitle: string, initialPage?: number): void {
    const existing = this.openTabs.find((t) => t.attachment.id === attachment.id);
    if (existing) {
      if (initialPage) existing.initialPage = initialPage;
      this.activeTabId = existing.id;
      return;
    }
    const tab: PdfTab = {
      id: `pdf-${attachment.id}`,
      attachment,
      itemId: attachment.item_id,
      itemTitle,
      initialPage
    };
    this.openTabs = [...this.openTabs, tab];
    this.activeTabId = tab.id;
  }

  async openPrimaryPdfForItem(itemId: string): Promise<void> {
    const wid = this.activeWorkspaceId;
    const item = this.itemsById.get(itemId);
    if (!wid || !item || this.openingPdfItemId === itemId) return;

    this.openingPdfItemId = itemId;
    try {
      const attachments =
        this.selectedItemId === itemId && this.selectedAttachments.length > 0
          ? this.selectedAttachments
          : await this.api.listAttachments(wid, itemId);

      const pdf =
        attachments.find(
          (a) =>
            a.mime_type === 'application/pdf' ||
            a.file_name.toLowerCase().endsWith('.pdf')
        ) ?? attachments[0];

      if (!pdf) {
        const next = new Set(this.pdfItemIds);
        next.delete(itemId);
        this.pdfItemIds = next;
        this.notify('No attached PDF found for this reference', 'info');
        return;
      }

      this.openPdfTab(pdf, item.title);
    } catch (err) {
      this.notify(err instanceof Error ? err.message : 'Failed to open PDF', 'error');
    } finally {
      this.openingPdfItemId = null;
    }
  }

  closePdfTab(tabId: string): void {
    const idx = this.openTabs.findIndex((t) => t.id === tabId);
    if (idx === -1) return;
    this.openTabs = this.openTabs.filter((t) => t.id !== tabId);
    if (this.activeTabId === tabId) {
      this.activeTabId = this.openTabs[idx - 1]?.id ?? this.openTabs[0]?.id ?? 'library';
    }
  }

  async quickCopyCitation(itemIds?: string[]): Promise<void> {
    const ids = itemIds && itemIds.length > 0
      ? itemIds
      : this.checkedIds.length > 0
        ? this.checkedIds
        : this.selectedIds.length > 0
          ? this.selectedIds
          : this.selectedItemId
            ? [this.selectedItemId]
            : [];
    if (ids.length === 0) {
      this.notify('Select a reference first to copy a citation', 'info');
      return;
    }
    try {
      const res = await this.api.formatCitations({
        workspace_id: this.activeWorkspaceId ?? undefined,
        item_ids: ids,
        style: this.defaultCitationStyle,
        format: 'plain'
      });
      const text = res.bibliography.join('\n\n') || res.in_text.join('; ');
      const ok = await copyToClipboard(text);
      if (ok) {
        this.notify(`Copied ${this.defaultCitationStyle.toUpperCase()} citation`, 'success');
      } else {
        this.notify('Clipboard unavailable', 'error');
      }
    } catch (err) {
      this.notify(err instanceof Error ? err.message : 'Failed to format citation', 'error');
    }
  }

  async mergeDuplicate(primaryId: string, duplicateId: string): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    const merged = await this.api.mergeItems(wid, primaryId, duplicateId);
    this.items = this.items
      .filter((i) => i.id !== duplicateId)
      .map((i) => (i.id === primaryId ? merged : i));
    this.duplicateCandidates = await this.api.findDuplicates(wid);
    this.notify(`Merged into "${merged.title}"`, 'success');
  }

  async mergeAllDuplicates(threshold = 0.88): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid || this.mergingAllDuplicates) return;
    this.mergingAllDuplicates = true;
    const startedAt = performance.now();
    try {
      const res = await this.api.mergeAllDuplicates(wid, threshold);
      const tookSec = ((performance.now() - startedAt) / 1000).toFixed(2);
      await this.refreshWorkspaceData();
      if (res.removed_count === 0) {
        this.notify('No duplicates needed merging', 'info');
      } else {
        this.notify(
          `Merged ${res.merged_groups} group(s), removed ${res.removed_count} duplicate(s) in ${tookSec}s`,
          'success'
        );
      }
    } catch (err) {
      this.notify(err instanceof Error ? err.message : 'Merge all failed', 'error');
    } finally {
      this.mergingAllDuplicates = false;
    }
  }

  async createCollection(name: string, parentId: string | null = null): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    const col = await this.api.createCollection(wid, { name, parent_id: parentId });
    this.collections = [...this.collections, col];
    this.notify(`Created collection "${col.name}"`, 'success');
  }

  async bulkAddToCollection(itemIds: string[], collectionId: string): Promise<number> {
    const wid = this.activeWorkspaceId;
    if (!wid || !collectionId || itemIds.length === 0) return 0;
    let added = 0;
    for (const itemId of itemIds) {
      try {
        await this.api.addItemToCollection(wid, collectionId, itemId);
        added += 1;
      } catch {
        // continue adding remaining items
      }
    }
    if (this.activeCollectionId === collectionId && this.scopedItemIds) {
      const next = new Set(this.scopedItemIds);
      for (const id of itemIds) next.add(id);
      this.scopedItemIds = next;
    }
    const colName = this.collections.find((c) => c.id === collectionId)?.name ?? 'collection';
    this.notify(`Added ${added} paper(s) to "${colName}"`, 'success');
    return added;
  }

  async bulkAddToTag(itemIds: string[], tagId: string): Promise<number> {
    const wid = this.activeWorkspaceId;
    if (!wid || !tagId || itemIds.length === 0) return 0;
    let added = 0;
    for (const itemId of itemIds) {
      try {
        await this.api.addTagToItem(wid, tagId, itemId);
        added += 1;
      } catch {
        // continue tagging remaining items
      }
    }
    await this.refreshSmartTagCaches(wid);
    const tagName = this.tags.find((t) => t.id === tagId)?.name ?? 'tag';
    this.notify(`Tagged ${added} paper(s) with "${tagName}"`, 'success');
    return added;
  }

  async bulkAddToGroup(
    itemIds: string[],
    targetWorkspaceId: string
  ): Promise<{ added: number; skipped: number }> {
    const sourceWid = this.activeWorkspaceId;
    if (!sourceWid || !targetWorkspaceId || sourceWid === targetWorkspaceId || itemIds.length === 0) {
      return { added: 0, skipped: 0 };
    }
    const groupName = this.workspaces.find((w) => w.id === targetWorkspaceId)?.name ?? 'group';
    let existingDois = new Set<string>();
    let existingTitles = new Set<string>();
    try {
      const existing = await this.api.listItems(targetWorkspaceId, {
        is_trashed: false,
        limit: 500
      });
      existingDois = new Set(
        existing
          .map((e) => e.doi?.trim().toLowerCase())
          .filter((d): d is string => Boolean(d))
      );
      existingTitles = new Set(existing.map((e) => e.title.trim().toLowerCase()));
    } catch {
      // proceed without pre-dedup if list fails
    }

    let added = 0;
    let skipped = 0;
    for (const itemId of itemIds) {
      const item = this.itemsById.get(itemId);
      if (!item) continue;
      const doiKey = item.doi?.trim().toLowerCase() ?? '';
      const titleKey = item.title.trim().toLowerCase();
      if ((doiKey && existingDois.has(doiKey)) || (titleKey && existingTitles.has(titleKey))) {
        skipped += 1;
        continue;
      }
      try {
        const created = await this.api.createItem(targetWorkspaceId, {
          item_type: item.item_type,
          citation_key: item.citation_key,
          title: item.title,
          abstract_text: item.abstract_text ?? undefined,
          authors: item.authors,
          year: item.year ?? undefined,
          date_issued: item.date_issued ?? undefined,
          venue: item.venue ?? undefined,
          volume: item.volume ?? undefined,
          issue: item.issue ?? undefined,
          pages: item.pages ?? undefined,
          publisher: item.publisher ?? undefined,
          doi: item.doi ?? undefined,
          isbn: item.isbn ?? undefined,
          issn: item.issn ?? undefined,
          arxiv_id: item.arxiv_id ?? undefined,
          pmid: item.pmid ?? undefined,
          url: item.url ?? undefined,
          language: item.language ?? undefined,
          extra_json: item.extra_json
        });
        if (doiKey) existingDois.add(doiKey);
        if (titleKey) existingTitles.add(titleKey);

        // Copy attached PDFs (server deduplicates storage automatically via SHA-256)
        if (this.pdfItemIds.has(item.id)) {
          try {
            const atts = await this.api.listAttachments(sourceWid, item.id);
            for (const att of atts) {
              const bytes = await this.api.fetchAttachmentBytes(sourceWid, att.id);
              const file = new File([bytes as BlobPart], att.file_name, {
                type: att.mime_type || 'application/pdf'
              });
              await this.api.uploadAttachment(targetWorkspaceId, created.id, file);
            }
          } catch {
            // metadata copy succeeded even if attachment transfer failed
          }
        }
        added += 1;
      } catch {
        skipped += 1;
      }
    }

    this.notify(
      `Added ${added} paper(s) to group "${groupName}"${skipped > 0 ? ` (${skipped} skipped/duplicate)` : ''}`,
      added > 0 ? 'success' : 'info'
    );
    return { added, skipped };
  }

  async bulkUpdateItems(itemIds: string[], patch: UpdateItemInput): Promise<void> {
    if (itemIds.length === 0) return;
    for (const id of itemIds) {
      try {
        await this.updateItem(id, patch);
      } catch {
        // continue updating remaining selected items
      }
    }
    if (patch.is_trashed === true) {
      this.clearChecked();
      this.notify(`Moved ${itemIds.length} paper(s) to trash`, 'info');
    } else if (patch.is_trashed === false) {
      this.clearChecked();
      this.notify(`Restored ${itemIds.length} paper(s) from trash`, 'success');
    } else if (patch.is_read === true) {
      this.notify(`Marked ${itemIds.length} paper(s) as read`, 'success');
    } else if (patch.is_favorite === true) {
      this.notify(`Starred ${itemIds.length} paper(s)`, 'success');
    }
  }

  async bulkDeletePermanently(itemIds: string[]): Promise<{ deleted: number; failed: number }> {
    const wid = this.activeWorkspaceId;
    if (!wid || itemIds.length === 0) return { deleted: 0, failed: 0 };
    let deleted = 0;
    let failed = 0;
    const deletedSet = new Set<string>();
    for (const id of itemIds) {
      try {
        await this.api.deleteItem(wid, id);
        deletedSet.add(id);
        deleted += 1;
      } catch {
        failed += 1;
      }
    }
    if (deletedSet.size > 0) {
      this.items = this.items.filter((i) => !deletedSet.has(i.id));
      this.trashItems = this.trashItems.filter((i) => !deletedSet.has(i.id));
      this.checkedIds = this.checkedIds.filter((id) => !deletedSet.has(id));
      this.selectedIds = this.selectedIds.filter((id) => !deletedSet.has(id));
      if (this.selectedItemId && deletedSet.has(this.selectedItemId)) {
        this.selectedItemId = null;
        this.selectedAttachments = [];
        this.selectedNotes = [];
      }
    }
    if (failed > 0) {
      this.notify(`Deleted ${deleted} paper(s) forever (${failed} failed)`, 'error');
    } else if (deleted > 0) {
      this.notify(`Deleted ${deleted} paper(s) forever`, 'info');
    }
    return { deleted, failed };
  }

  async emptyTrash(): Promise<{ deleted: number; failed: number }> {
    const ids = this.trashItems.map((i) => i.id);
    if (ids.length === 0) return { deleted: 0, failed: 0 };
    return this.bulkDeletePermanently(ids);
  }

  async deleteCollection(cid: string): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    await this.api.deleteCollection(wid, cid);
    this.collections = this.collections.filter((c) => c.id !== cid);
    if (this.activeCollectionId === cid) {
      await this.setView('all');
    }
    this.notify('Collection removed', 'info');
  }

  async createTag(name: string, colorHex: string): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    const tag = await this.api.createTag(wid, { name, color_hex: colorHex });
    this.tags = [...this.tags, tag];
    this.notify(`Created tag "${tag.name}"`, 'success');
  }

  async updateTag(tid: string, input: { name?: string; color_hex?: string }): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    const updated = await this.api.updateTag(wid, tid, input);
    this.tags = this.tags.map((t) => (t.id === updated.id ? updated : t));
    this.notify(`Updated tag "${updated.name}"`, 'success');
  }

  async openExternalUrl(rawUrl: string): Promise<void> {
    const trimmed = rawUrl.trim();
    if (!/^(https?:\/\/|mailto:)/i.test(trimmed)) {
      this.notify('Blocked unsupported link scheme', 'error');
      return;
    }
    try {
      if (this.api.openExternalUrl) {
        await this.api.openExternalUrl(trimmed);
      } else if (typeof window !== 'undefined') {
        window.open(trimmed, '_blank', 'noopener,noreferrer');
      }
    } catch (err) {
      this.notify(
        err instanceof Error ? `Failed to open link: ${err.message}` : 'Failed to open link',
        'error'
      );
    }
  }

  async deleteTag(tid: string): Promise<void> {
    const wid = this.activeWorkspaceId;
    if (!wid) return;
    await this.api.deleteTag(wid, tid);
    this.tags = this.tags.filter((t) => t.id !== tid);
    if (this.activeTagId === tid) {
      await this.setView('all');
    }
    this.notify('Tag removed', 'info');
  }
}

export const app = new SitasiaStore();
