import { ApiRequestError, type SitasiaApiClient } from './client';
import type {
  AiAnswer,
  AiConfig,
  Annotation,
  AnnotationPosition,
  AnnotationType,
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
  WorkspaceType
} from './types';

interface TauriInternals {
  invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
}

function getTauri(): TauriInternals {
  const win = window as unknown as { __TAURI_INTERNALS__?: TauriInternals };
  if (!win.__TAURI_INTERNALS__?.invoke) {
    throw new ApiRequestError('Tauri runtime IPC is unavailable', 500, 'tauri_unavailable');
  }
  return win.__TAURI_INTERNALS__;
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await getTauri().invoke<T>(cmd, args);
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    throw new ApiRequestError(message, 500, 'tauri_ipc_error');
  }
}

/**
 * IPC client backed by the Tauri v2 desktop Rust backend (SQLite + FTS5 + local blob store).
 * All command names match the desktop command surface wired in Phase 4.
 */
export class TauriApiClient implements SitasiaApiClient {
  private tokens: AuthTokens | null = null;

  getTokens(): AuthTokens | null {
    return this.tokens;
  }

  setTokens(tokens: AuthTokens | null): void {
    this.tokens = tokens;
  }

  logout(): void {
    this.tokens = null;
  }

  login(email: string, password: string): Promise<AuthResponse> {
    return tauriInvoke<AuthResponse>('auth_login', { email, password });
  }

  register(input: {
    email: string;
    username: string;
    password: string;
    display_name?: string;
  }): Promise<AuthResponse> {
    return tauriInvoke<AuthResponse>('auth_register', { input });
  }

  me(): Promise<User> {
    return tauriInvoke<User>('get_local_user');
  }

  listWorkspaces(): Promise<Workspace[]> {
    return tauriInvoke<Workspace[]>('list_workspaces');
  }

  createWorkspace(name: string, type: WorkspaceType = 'group'): Promise<Workspace> {
    return tauriInvoke<Workspace>('create_workspace', { name, workspace_type: type });
  }

  deleteWorkspace(wid: string): Promise<void> {
    return tauriInvoke<void>('delete_workspace', { workspace_id: wid });
  }

  listItems(wid: string, params: ListItemsParams = {}): Promise<Item[]> {
    return tauriInvoke<Item[]>('list_items', { workspace_id: wid, params });
  }

  createItem(wid: string, draft: ItemDraft): Promise<Item> {
    return tauriInvoke<Item>('create_item', { workspace_id: wid, draft });
  }

  getItem(wid: string, id: string): Promise<Item> {
    return tauriInvoke<Item>('get_item', { workspace_id: wid, id });
  }

  updateItem(wid: string, id: string, input: UpdateItemInput): Promise<Item> {
    return tauriInvoke<Item>('update_item', { workspace_id: wid, id, input });
  }

  checkItemRetraction(wid: string, itemId: string): Promise<CheckRetractionResponse> {
    return tauriInvoke<CheckRetractionResponse>('check_item_retraction', {
      workspace_id: wid,
      item_id: itemId
    });
  }

  deleteItem(wid: string, id: string): Promise<void> {
    return tauriInvoke<void>('delete_item', { workspace_id: wid, id });
  }

  importItems(
    wid: string,
    format: ReferenceFormat,
    content: string,
    collectionId?: string
  ): Promise<ImportResult> {
    return tauriInvoke<ImportResult>('import_items', {
      workspace_id: wid,
      format,
      content,
      collection_id: collectionId ?? null
    });
  }

  exportItems(wid: string, format: ReferenceFormat, collectionId?: string): Promise<string> {
    return tauriInvoke<string>('export_items', {
      workspace_id: wid,
      format,
      collection_id: collectionId ?? null
    });
  }

  findDuplicates(wid: string, threshold = 0.88): Promise<DuplicateCandidate[]> {
    return tauriInvoke<DuplicateCandidate[]>('find_duplicates', { workspace_id: wid, threshold });
  }

  mergeItems(wid: string, primaryId: string, duplicateId: string): Promise<Item> {
    return tauriInvoke<Item>('merge_items', {
      workspace_id: wid,
      primary_id: primaryId,
      duplicate_id: duplicateId
    });
  }

  mergeAllDuplicates(wid: string, threshold = 0.88): Promise<MergeAllResult> {
    return tauriInvoke<MergeAllResult>('merge_all_duplicates', {
      workspace_id: wid,
      threshold
    });
  }

  lookupIdentifier(identifier: string): Promise<ItemDraft> {
    return tauriInvoke<ItemDraft>('lookup_identifier', { identifier });
  }

  lookupByTitle(title: string): Promise<ItemDraft | null> {
    return tauriInvoke<ItemDraft | null>('lookup_by_title', { title });
  }

  searchPapers(input: PaperSearchQuery): Promise<PaperSearchResponse> {
    return tauriInvoke<PaperSearchResponse>('search_papers', { query: input });
  }

  searchAuthorProfiles(query: string): Promise<AuthorProfileSummary[]> {
    return tauriInvoke<AuthorProfileSummary[]>('search_author_profiles', { query });
  }

  fetchAuthorWorks(input: {
    openalex_id?: string | null;
    orcid?: string | null;
    sinta_id?: string | null;
  }): Promise<AuthorWorksResponse> {
    return tauriInvoke<AuthorWorksResponse>('fetch_author_works', {
      openalex_id: input.openalex_id || null,
      orcid: input.orcid || null,
      sinta_id: input.sinta_id || null
    });
  }

  fetchCitationGraph(input: {
    doi?: string | null;
    title?: string | null;
    max_per_group?: number;
  }): Promise<CitationGraph> {
    return tauriInvoke<CitationGraph>('fetch_citation_graph', {
      doi: input.doi || null,
      title: input.title || null,
      max_per_group: input.max_per_group ?? 14
    });
  }

  listCollections(wid: string): Promise<Collection[]> {
    return tauriInvoke<Collection[]>('list_collections', { workspace_id: wid });
  }

  createCollection(
    wid: string,
    input: { name: string; parent_id?: string | null; icon?: string | null }
  ): Promise<Collection> {
    return tauriInvoke<Collection>('create_collection', { workspace_id: wid, input });
  }

  updateCollection(
    wid: string,
    cid: string,
    input: { name?: string; parent_id?: string | null; icon?: string | null; sort_order?: number }
  ): Promise<Collection> {
    return tauriInvoke<Collection>('update_collection', { workspace_id: wid, id: cid, input });
  }

  deleteCollection(wid: string, cid: string): Promise<void> {
    return tauriInvoke<void>('delete_collection', { workspace_id: wid, id: cid });
  }

  addItemToCollection(wid: string, cid: string, itemId: string): Promise<void> {
    return tauriInvoke<void>('add_item_to_collection', {
      workspace_id: wid,
      collection_id: cid,
      item_id: itemId
    });
  }

  removeItemFromCollection(wid: string, cid: string, itemId: string): Promise<void> {
    return tauriInvoke<void>('remove_item_from_collection', {
      workspace_id: wid,
      collection_id: cid,
      item_id: itemId
    });
  }

  listTags(wid: string): Promise<Tag[]> {
    return tauriInvoke<Tag[]>('list_tags', { workspace_id: wid });
  }

  createTag(wid: string, input: { name: string; color_hex: string }): Promise<Tag> {
    return tauriInvoke<Tag>('create_tag', { workspace_id: wid, input });
  }

  updateTag(wid: string, tid: string, input: { name?: string; color_hex?: string }): Promise<Tag> {
    return tauriInvoke<Tag>('update_tag', { workspace_id: wid, id: tid, input });
  }

  deleteTag(wid: string, tid: string): Promise<void> {
    return tauriInvoke<void>('delete_tag', { workspace_id: wid, id: tid });
  }

  addTagToItem(wid: string, tid: string, itemId: string): Promise<void> {
    return tauriInvoke<void>('add_tag_to_item', {
      workspace_id: wid,
      tag_id: tid,
      item_id: itemId
    });
  }

  removeTagFromItem(wid: string, tid: string, itemId: string): Promise<void> {
    return tauriInvoke<void>('remove_tag_from_item', {
      workspace_id: wid,
      tag_id: tid,
      item_id: itemId
    });
  }

  listAttachments(wid: string, itemId: string): Promise<Attachment[]> {
    return tauriInvoke<Attachment[]>('list_attachments', { workspace_id: wid, item_id: itemId });
  }

  async uploadAttachment(wid: string, itemId: string, file: File): Promise<UploadAttachmentResponse> {
    const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
    return tauriInvoke<UploadAttachmentResponse>('upload_attachment', {
      workspace_id: wid,
      item_id: itemId,
      file_name: file.name,
      mime_type: file.type || 'application/pdf',
      bytes
    });
  }

  fetchOpenAccessPdf(wid: string, itemId: string): Promise<UploadAttachmentResponse> {
    return tauriInvoke<UploadAttachmentResponse>('fetch_open_access_pdf', {
      workspace_id: wid,
      item_id: itemId
    });
  }

  renameAttachment(wid: string, id: string, fileName: string): Promise<Attachment> {
    return tauriInvoke<Attachment>('rename_attachment', {
      workspace_id: wid,
      id,
      file_name: fileName
    });
  }

  deleteAttachment(wid: string, id: string): Promise<void> {
    return tauriInvoke<void>('delete_attachment', { workspace_id: wid, id });
  }

  async fetchAttachmentBytes(wid: string, id: string): Promise<Uint8Array> {
    const data = await tauriInvoke<number[]>('read_attachment_bytes', { workspace_id: wid, id });
    return new Uint8Array(data);
  }

  saveAttachmentToDownloads(wid: string, id: string, fileName: string): Promise<string> {
    return tauriInvoke<string>('save_attachment_to_downloads', {
      workspace_id: wid,
      id,
      file_name: fileName
    });
  }

  listAnnotations(wid: string, attachmentId: string): Promise<Annotation[]> {
    return tauriInvoke<Annotation[]>('list_annotations', {
      workspace_id: wid,
      attachment_id: attachmentId
    });
  }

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
  ): Promise<Annotation> {
    return tauriInvoke<Annotation>('create_annotation', {
      workspace_id: wid,
      attachment_id: attachmentId,
      input
    });
  }

  updateAnnotation(
    wid: string,
    id: string,
    input: {
      color_hex?: string;
      position_json?: AnnotationPosition;
      selected_text?: string | null;
      comment?: string | null;
    }
  ): Promise<Annotation> {
    return tauriInvoke<Annotation>('update_annotation', { workspace_id: wid, id, input });
  }

  deleteAnnotation(wid: string, id: string): Promise<void> {
    return tauriInvoke<void>('delete_annotation', { workspace_id: wid, id });
  }

  exportAnnotationsMarkdown(wid: string, attachmentId: string): Promise<string> {
    return tauriInvoke<string>('export_annotations_markdown', {
      workspace_id: wid,
      attachment_id: attachmentId
    });
  }

  listNotes(wid: string, itemId?: string): Promise<Note[]> {
    return tauriInvoke<Note[]>('list_notes', { workspace_id: wid, item_id: itemId ?? null });
  }

  createNote(
    wid: string,
    input: { item_id?: string | null; title: string; content_md: string }
  ): Promise<Note> {
    return tauriInvoke<Note>('create_note', { workspace_id: wid, input });
  }

  updateNote(
    wid: string,
    id: string,
    input: { item_id?: string | null; title?: string; content_md?: string }
  ): Promise<Note> {
    return tauriInvoke<Note>('update_note', { workspace_id: wid, id, input });
  }

  deleteNote(wid: string, id: string): Promise<void> {
    return tauriInvoke<void>('delete_note', { workspace_id: wid, id });
  }

  listStyles(workspaceId?: string): Promise<CitationStyle[]> {
    return tauriInvoke<CitationStyle[]>('list_citation_styles', {
      workspace_id: workspaceId ?? null
    });
  }

  uploadCustomStyle(
    wid: string,
    input: { name: string; csl_id?: string; csl_xml: string }
  ): Promise<{ id: string; workspace_id: string; name: string; created_at: string }> {
    return tauriInvoke('upload_custom_csl_style', { workspace_id: wid, input });
  }

  formatCitations(input: {
    workspace_id?: string;
    item_ids: string[];
    style: string;
    mode?: CitationMode;
    format?: CitationFormat;
  }): Promise<FormatCitationsResponse> {
    return tauriInvoke<FormatCitationsResponse>('format_citations', { input });
  }

  search(wid: string, params: SearchParams): Promise<SearchResponse> {
    return tauriInvoke<SearchResponse>('search_items', { workspace_id: wid, params });
  }

  askPaperAi(
    wid: string,
    itemId: string,
    question: string,
    config: AiConfig
  ): Promise<AiAnswer> {
    return tauriInvoke<AiAnswer>('ai_ask_paper', {
      workspace_id: wid,
      item_id: itemId,
      question,
      config
    });
  }

  summarizePaperAi(
    wid: string,
    itemId: string,
    config: AiConfig,
    saveAsNote = false
  ): Promise<StructuredPaperSummary> {
    return tauriInvoke<StructuredPaperSummary>('ai_summarize_paper', {
      workspace_id: wid,
      item_id: itemId,
      config,
      save_as_note: saveAsNote
    });
  }

  semanticSearch(
    wid: string,
    query: string,
    config?: AiConfig,
    limit = 40
  ): Promise<SemanticSearchResponse> {
    return tauriInvoke<SemanticSearchResponse>('ai_semantic_search', {
      workspace_id: wid,
      query,
      config: config ?? null,
      limit
    });
  }

  // Desktop Automation & Sync
  getDesktopSettings(wid: string): Promise<DesktopSettingsSnapshot> {
    return tauriInvoke<DesktopSettingsSnapshot>('get_desktop_settings', { workspace_id: wid });
  }

  openExternalUrl(url: string): Promise<void> {
    return tauriInvoke<void>('open_external_url', { url });
  }

  checkForUpdates(): Promise<UpdateInfo> {
    return tauriInvoke<UpdateInfo>('check_for_updates');
  }

  configureWatchFolder(wid: string, folderPath: string | null): Promise<void> {
    return tauriInvoke<void>('configure_watch_folder', {
      workspace_id: wid,
      folder_path: folderPath
    });
  }

  configureAutoExportBib(wid: string, outputPath: string | null): Promise<number> {
    return tauriInvoke<number>('configure_auto_export_bib', {
      workspace_id: wid,
      output_path: outputPath
    });
  }

  exportObsidianVault(wid: string, vaultDir: string): Promise<number> {
    return tauriInvoke<number>('export_obsidian_vault', {
      workspace_id: wid,
      vault_dir: vaultDir
    });
  }

  configureSyncServer(serverUrl: string, token: string): Promise<void> {
    return tauriInvoke<void>('configure_sync_server', { server_url: serverUrl, token });
  }

  triggerSyncNow(wid: string): Promise<SyncReport> {
    return tauriInvoke<SyncReport>('trigger_sync_now', { workspace_id: wid });
  }

  getSyncStatus(wid: string): Promise<SyncStatus> {
    return tauriInvoke<SyncStatus>('get_sync_status', { workspace_id: wid });
  }

  // Office Plugins & 1-Click Installer
  getPluginInstallStatus(): Promise<PluginInstallStatus> {
    return tauriInvoke<PluginInstallStatus>('get_plugin_install_status');
  }

  installWordPlugin(serverOrigin?: string | null): Promise<PluginActionResult> {
    return tauriInvoke<PluginActionResult>('install_word_plugin', {
      server_origin: serverOrigin?.trim() || null
    });
  }

  uninstallWordPlugin(): Promise<PluginActionResult> {
    return tauriInvoke<PluginActionResult>('uninstall_word_plugin');
  }

  installLibreOfficePlugin(): Promise<PluginActionResult> {
    return tauriInvoke<PluginActionResult>('install_libreoffice_plugin');
  }

  getGoogleDocsBundle(): Promise<GoogleDocsBundle> {
    return tauriInvoke<GoogleDocsBundle>('get_google_docs_bundle');
  }

  getWordManifestDownloadUrl(origin?: string | null): string {
    const trimmed = origin?.trim();
    const qs = trimmed ? `?origin=${encodeURIComponent(trimmed)}` : '';
    return `http://127.0.0.1:23119/word-addin/manifest.xml${qs}`;
  }

  getLibreOfficeOxtDownloadUrl(): string {
    return 'http://127.0.0.1:23119/plugins/sitasia-writer.oxt';
  }
}
