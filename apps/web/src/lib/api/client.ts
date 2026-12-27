import type {
  AiAnswer,
  AiConfig,
  Annotation,
  AnnotationPosition,
  AnnotationStreamEvent,
  AnnotationType,
  ApiKeyInfo,
  Attachment,
  AuthorProfileSummary,
  AuthorWorksResponse,
  AuthResponse,
  AuthTokens,
  CheckRetractionResponse,
  CitationFormat,
  CitationGraph,
  CitationMode,
  CitationStyle,
  Collection,
  CreateApiKeyResponse,
  DesktopSettingsSnapshot,
  DuplicateCandidate,
  FormatCitationsResponse,
  GoogleDocsBundle,
  ImportResult,
  Item,
  ItemDraft,
  ListItemsParams,
  MergeAllResult,
  Note,
  PaperSearchQuery,
  PaperSearchResponse,
  PluginActionResult,
  PluginInstallStatus,
  ReferenceFormat,
  SearchParams,
  SearchResponse,
  SemanticSearchResponse,
  StructuredPaperSummary,
  SyncReport,
  SyncStatus,
  Tag,
  UpdateInfo,
  UpdateItemInput,
  UploadAttachmentResponse,
  User,
  Workspace,
  WorkspaceMember,
  WorkspaceRole,
  WorkspaceType
} from './types';
import { HttpApiClient } from './http-client';
import { TauriApiClient } from './tauri-client';

export class ApiRequestError extends Error {
  status: number;
  code: string;

  constructor(message: string, status = 500, code = 'request_error') {
    super(message);
    this.name = 'ApiRequestError';
    this.status = status;
    this.code = code;
  }
}

export interface SitasiaApiClient {
  // Auth
  login(email: string, password: string): Promise<AuthResponse>;
  register(input: {
    email: string;
    username: string;
    password: string;
    display_name?: string;
  }): Promise<AuthResponse>;
  me(): Promise<User>;
  logout(): void;
  getTokens(): AuthTokens | null;
  setTokens(tokens: AuthTokens | null): void;

  // Workspaces
  listWorkspaces(): Promise<Workspace[]>;
  createWorkspace(name: string, type?: WorkspaceType): Promise<Workspace>;
  deleteWorkspace(wid: string): Promise<void>;

  // Items
  listItems(wid: string, params?: ListItemsParams): Promise<Item[]>;
  createItem(wid: string, draft: ItemDraft): Promise<Item>;
  getItem(wid: string, id: string): Promise<Item>;
  updateItem(wid: string, id: string, input: UpdateItemInput): Promise<Item>;
  checkItemRetraction(wid: string, itemId: string): Promise<CheckRetractionResponse>;
  deleteItem(wid: string, id: string): Promise<void>;
  importItems(
    wid: string,
    format: ReferenceFormat,
    content: string,
    collectionId?: string
  ): Promise<ImportResult>;
  exportItems(wid: string, format: ReferenceFormat, collectionId?: string): Promise<string>;
  findDuplicates(wid: string, threshold?: number): Promise<DuplicateCandidate[]>;
  mergeItems(wid: string, primaryId: string, duplicateId: string): Promise<Item>;
  mergeAllDuplicates(wid: string, threshold?: number): Promise<MergeAllResult>;

  // Lookup
  lookupIdentifier(identifier: string): Promise<ItemDraft>;
  lookupByTitle(title: string): Promise<ItemDraft | null>;
  searchPapers(input: PaperSearchQuery): Promise<PaperSearchResponse>;
  searchAuthorProfiles(query: string): Promise<AuthorProfileSummary[]>;
  fetchAuthorWorks(input: {
    openalex_id?: string | null;
    orcid?: string | null;
    sinta_id?: string | null;
  }): Promise<AuthorWorksResponse>;
  fetchCitationGraph(input: {
    doi?: string | null;
    title?: string | null;
    max_per_group?: number;
  }): Promise<CitationGraph>;

  // Collections
  listCollections(wid: string): Promise<Collection[]>;
  createCollection(
    wid: string,
    input: { name: string; parent_id?: string | null; icon?: string | null }
  ): Promise<Collection>;
  updateCollection(
    wid: string,
    cid: string,
    input: { name?: string; parent_id?: string | null; icon?: string | null; sort_order?: number }
  ): Promise<Collection>;
  deleteCollection(wid: string, cid: string): Promise<void>;
  addItemToCollection(wid: string, cid: string, itemId: string): Promise<void>;
  removeItemFromCollection(wid: string, cid: string, itemId: string): Promise<void>;

  // Tags
  listTags(wid: string): Promise<Tag[]>;
  createTag(wid: string, input: { name: string; color_hex: string }): Promise<Tag>;
  updateTag(wid: string, tid: string, input: { name?: string; color_hex?: string }): Promise<Tag>;
  deleteTag(wid: string, tid: string): Promise<void>;
  addTagToItem(wid: string, tid: string, itemId: string): Promise<void>;
  removeTagFromItem(wid: string, tid: string, itemId: string): Promise<void>;

  // Attachments
  listAttachments(wid: string, itemId: string): Promise<Attachment[]>;
  uploadAttachment(wid: string, itemId: string, file: File): Promise<UploadAttachmentResponse>;
  fetchOpenAccessPdf(wid: string, itemId: string): Promise<UploadAttachmentResponse>;
  renameAttachment(wid: string, id: string, fileName: string): Promise<Attachment>;
  deleteAttachment(wid: string, id: string): Promise<void>;
  fetchAttachmentBytes(wid: string, id: string): Promise<Uint8Array>;
  saveAttachmentToDownloads?(wid: string, id: string, fileName: string): Promise<string>;

  // Annotations
  listAnnotations(wid: string, attachmentId: string): Promise<Annotation[]>;
  createAnnotation(
    wid: string,
    attachmentId: string,
    input: {
      annotation_type: AnnotationType;
      page_number: number;
      color_hex: string;
      position_json: AnnotationPosition;
      selected_text?: string | null;
      comment?: string | null;
    }
  ): Promise<Annotation>;
  updateAnnotation(
    wid: string,
    id: string,
    input: {
      color_hex?: string;
      position_json?: AnnotationPosition;
      selected_text?: string | null;
      comment?: string | null;
    }
  ): Promise<Annotation>;
  deleteAnnotation(wid: string, id: string): Promise<void>;
  exportAnnotationsMarkdown(wid: string, attachmentId: string): Promise<string>;
  subscribeAnnotations?(
    wid: string,
    attachmentId: string,
    onEvent: (ev: AnnotationStreamEvent) => void,
    onStatus?: (connected: boolean) => void
  ): () => void;

  // Notes
  listNotes(wid: string, itemId?: string): Promise<Note[]>;
  createNote(
    wid: string,
    input: { item_id?: string | null; title: string; content_md: string }
  ): Promise<Note>;
  updateNote(
    wid: string,
    id: string,
    input: { item_id?: string | null; title?: string; content_md?: string }
  ): Promise<Note>;
  deleteNote(wid: string, id: string): Promise<void>;

  // Citations
  listStyles(workspaceId?: string): Promise<CitationStyle[]>;
  uploadCustomStyle(
    wid: string,
    input: { name: string; csl_id?: string; csl_xml: string }
  ): Promise<{ id: string; workspace_id: string; name: string; created_at: string }>;
  formatCitations(input: {
    workspace_id?: string;
    item_ids: string[];
    style: string;
    mode?: CitationMode;
    format?: CitationFormat;
  }): Promise<FormatCitationsResponse>;

  // Search
  search(wid: string, params: SearchParams): Promise<SearchResponse>;

  // AI Research Assistant (Local Ollama / BYOK)
  askPaperAi(
    wid: string,
    itemId: string,
    question: string,
    config: AiConfig
  ): Promise<AiAnswer>;
  summarizePaperAi(
    wid: string,
    itemId: string,
    config: AiConfig,
    saveAsNote?: boolean
  ): Promise<StructuredPaperSummary>;
  semanticSearch(
    wid: string,
    query: string,
    config?: AiConfig,
    limit?: number
  ): Promise<SemanticSearchResponse>;

  // Server API Keys & Members
  listApiKeys?(): Promise<ApiKeyInfo[]>;
  createApiKey?(name: string, expiresInDays?: number): Promise<CreateApiKeyResponse>;
  deleteApiKey?(id: string): Promise<void>;
  listWorkspaceMembers?(wid: string): Promise<WorkspaceMember[]>;
  addWorkspaceMember?(wid: string, email: string, role: WorkspaceRole): Promise<WorkspaceMember>;
  removeWorkspaceMember?(wid: string, userId: string): Promise<void>;

  // Desktop Automation & Sync
  openExternalUrl?(url: string): Promise<void>;
  getDesktopSettings?(wid: string): Promise<DesktopSettingsSnapshot>;
  checkForUpdates?(): Promise<UpdateInfo>;
  configureWatchFolder?(wid: string, folderPath: string | null): Promise<void>;
  configureAutoExportBib?(wid: string, outputPath: string | null): Promise<number>;
  exportObsidianVault?(wid: string, vaultDir: string): Promise<number>;
  configureSyncServer?(serverUrl: string, token: string): Promise<void>;
  triggerSyncNow?(wid: string): Promise<SyncReport>;
  getSyncStatus?(wid: string): Promise<SyncStatus>;

  // Office Plugins & 1-Click Installer
  getPluginInstallStatus?(): Promise<PluginInstallStatus>;
  installWordPlugin?(serverOrigin?: string | null): Promise<PluginActionResult>;
  uninstallWordPlugin?(): Promise<PluginActionResult>;
  installLibreOfficePlugin?(): Promise<PluginActionResult>;
  getGoogleDocsBundle?(): Promise<GoogleDocsBundle>;
  getWordManifestDownloadUrl?(origin?: string | null): string;
  getLibreOfficeOxtDownloadUrl?(): string;
}

/** Detect whether the frontend is executing inside the Tauri v2 desktop shell. */
export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/** Automatically pick the desktop IPC adapter or HTTP REST adapter based on runtime. */
export function createApiClient(): SitasiaApiClient {
  if (isTauriRuntime()) {
    return new TauriApiClient();
  }
  return new HttpApiClient();
}
