import { ApiRequestError, type SitasiaApiClient } from './client';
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
  ReferenceFormat,
  SearchParams,
  SearchResponse,
  SemanticSearchResponse,
  StructuredPaperSummary,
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

const TOKENS_STORAGE_KEY = 'sitasia.auth.tokens';

function buildQuery(params: Record<string, string | number | boolean | undefined | null>): string {
  const sp = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && v !== '') {
      sp.set(k, String(v));
    }
  }
  const str = sp.toString();
  return str ? `?${str}` : '';
}

export class HttpApiClient implements SitasiaApiClient {
  private baseUrl: string;
  private refreshInFlight: Promise<boolean> | null = null;

  constructor(baseUrl = '/api/v1') {
    this.baseUrl = baseUrl.replace(/\/+$/, '');
  }

  getTokens(): AuthTokens | null {
    try {
      const raw = localStorage.getItem(TOKENS_STORAGE_KEY);
      if (!raw) return null;
      const parsed = JSON.parse(raw) as Partial<AuthTokens>;
      if (typeof parsed.access_token === 'string' && typeof parsed.refresh_token === 'string') {
        return { access_token: parsed.access_token, refresh_token: parsed.refresh_token };
      }
      return null;
    } catch {
      return null;
    }
  }

  setTokens(tokens: AuthTokens | null): void {
    try {
      if (tokens) {
        localStorage.setItem(TOKENS_STORAGE_KEY, JSON.stringify(tokens));
      } else {
        localStorage.removeItem(TOKENS_STORAGE_KEY);
      }
    } catch {
      // ignore storage quota errors
    }
  }

  logout(): void {
    this.setTokens(null);
  }

  private async tryRefresh(): Promise<boolean> {
    if (this.refreshInFlight) {
      return this.refreshInFlight;
    }
    const tokens = this.getTokens();
    if (!tokens?.refresh_token) return false;

    this.refreshInFlight = (async () => {
      try {
        const res = await fetch(`${this.baseUrl}/auth/refresh`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ refresh_token: tokens.refresh_token })
        });
        if (!res.ok) {
          this.setTokens(null);
          return false;
        }
        const data = (await res.json()) as AuthTokens;
        this.setTokens({
          access_token: data.access_token,
          refresh_token: data.refresh_token
        });
        return true;
      } catch {
        return false;
      } finally {
        this.refreshInFlight = null;
      }
    })();

    return this.refreshInFlight;
  }

  private async rawFetch(
    path: string,
    init: RequestInit = {},
    allowRefresh = true
  ): Promise<Response> {
    const headers = new Headers(init.headers);
    const tokens = this.getTokens();
    if (tokens?.access_token && !headers.has('Authorization')) {
      headers.set('Authorization', `Bearer ${tokens.access_token}`);
    }

    const res = await fetch(`${this.baseUrl}${path}`, { ...init, headers });
    if (res.status === 401 && allowRefresh && !path.startsWith('/auth/')) {
      const refreshed = await this.tryRefresh();
      if (refreshed) {
        const retryHeaders = new Headers(init.headers);
        const nextTokens = this.getTokens();
        if (nextTokens?.access_token) {
          retryHeaders.set('Authorization', `Bearer ${nextTokens.access_token}`);
        }
        return fetch(`${this.baseUrl}${path}`, { ...init, headers: retryHeaders });
      }
    }
    return res;
  }

  private async parseError(res: Response): Promise<ApiRequestError> {
    try {
      const body = (await res.json()) as { error?: { code?: string; message?: string } };
      return new ApiRequestError(
        body?.error?.message ?? `Request failed (${res.status})`,
        res.status,
        body?.error?.code ?? 'http_error'
      );
    } catch {
      return new ApiRequestError(`Request failed (${res.status})`, res.status, 'http_error');
    }
  }

  private async requestJson<T>(
    path: string,
    init: RequestInit = {},
    allowRefresh = true
  ): Promise<T> {
    const headers = new Headers(init.headers);
    if (init.body && !(init.body instanceof FormData) && !headers.has('Content-Type')) {
      headers.set('Content-Type', 'application/json');
    }
    const res = await this.rawFetch(path, { ...init, headers }, allowRefresh);
    if (!res.ok) {
      throw await this.parseError(res);
    }
    if (res.status === 204) {
      return undefined as T;
    }
    return (await res.json()) as T;
  }

  private async requestText(path: string, init: RequestInit = {}): Promise<string> {
    const res = await this.rawFetch(path, init);
    if (!res.ok) {
      throw await this.parseError(res);
    }
    return res.text();
  }

  // Auth
  async login(email: string, password: string): Promise<AuthResponse> {
    const res = await this.requestJson<AuthResponse>(
      '/auth/login',
      { method: 'POST', body: JSON.stringify({ email, password }) },
      false
    );
    this.setTokens({ access_token: res.access_token, refresh_token: res.refresh_token });
    return res;
  }

  async register(input: {
    email: string;
    username: string;
    password: string;
    display_name?: string;
  }): Promise<AuthResponse> {
    const res = await this.requestJson<AuthResponse>(
      '/auth/register',
      { method: 'POST', body: JSON.stringify(input) },
      false
    );
    this.setTokens({ access_token: res.access_token, refresh_token: res.refresh_token });
    return res;
  }

  me(): Promise<User> {
    return this.requestJson<User>('/auth/me');
  }

  // Workspaces
  listWorkspaces(): Promise<Workspace[]> {
    return this.requestJson<Workspace[]>('/workspaces');
  }

  createWorkspace(name: string, type: WorkspaceType = 'group'): Promise<Workspace> {
    return this.requestJson<Workspace>('/workspaces', {
      method: 'POST',
      body: JSON.stringify({ name, type })
    });
  }

  deleteWorkspace(wid: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}`, { method: 'DELETE' });
  }

  // Items
  listItems(wid: string, params: ListItemsParams = {}): Promise<Item[]> {
    const q = buildQuery({
      collection_id: params.collection_id,
      tag_id: params.tag_id,
      is_favorite: params.is_favorite,
      is_read: params.is_read,
      is_trashed: params.is_trashed,
      has_pdf: params.has_pdf,
      limit: params.limit ?? 500,
      offset: params.offset ?? 0
    });
    return this.requestJson<Item[]>(`/workspaces/${wid}/items${q}`);
  }

  createItem(wid: string, draft: ItemDraft): Promise<Item> {
    return this.requestJson<Item>(`/workspaces/${wid}/items`, {
      method: 'POST',
      body: JSON.stringify(draft)
    });
  }

  getItem(wid: string, id: string): Promise<Item> {
    return this.requestJson<Item>(`/workspaces/${wid}/items/${id}`);
  }

  updateItem(wid: string, id: string, input: UpdateItemInput): Promise<Item> {
    return this.requestJson<Item>(`/workspaces/${wid}/items/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(input)
    });
  }

  checkItemRetraction(wid: string, itemId: string): Promise<CheckRetractionResponse> {
    return this.requestJson<CheckRetractionResponse>(
      `/workspaces/${wid}/items/${itemId}/check-retraction`,
      { method: 'POST' }
    );
  }

  deleteItem(wid: string, id: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/items/${id}`, { method: 'DELETE' });
  }

  importItems(
    wid: string,
    format: ReferenceFormat,
    content: string,
    collectionId?: string
  ): Promise<ImportResult> {
    return this.requestJson<ImportResult>(`/workspaces/${wid}/items/import`, {
      method: 'POST',
      body: JSON.stringify({ format, content, collection_id: collectionId || undefined })
    });
  }

  exportItems(wid: string, format: ReferenceFormat, collectionId?: string): Promise<string> {
    const q = buildQuery({ format, collection_id: collectionId });
    return this.requestText(`/workspaces/${wid}/items/export${q}`);
  }

  findDuplicates(wid: string, threshold = 0.88): Promise<DuplicateCandidate[]> {
    return this.requestJson<DuplicateCandidate[]>(
      `/workspaces/${wid}/items/duplicates${buildQuery({ threshold })}`
    );
  }

  mergeItems(wid: string, primaryId: string, duplicateId: string): Promise<Item> {
    return this.requestJson<Item>(`/workspaces/${wid}/items/merge`, {
      method: 'POST',
      body: JSON.stringify({ primary_id: primaryId, duplicate_id: duplicateId })
    });
  }

  mergeAllDuplicates(wid: string, threshold = 0.88): Promise<MergeAllResult> {
    return this.requestJson<MergeAllResult>(`/workspaces/${wid}/items/duplicates/merge-all`, {
      method: 'POST',
      body: JSON.stringify({ threshold })
    });
  }

  // Lookup
  lookupIdentifier(identifier: string): Promise<ItemDraft> {
    return this.requestJson<ItemDraft>('/lookup/identifier', {
      method: 'POST',
      body: JSON.stringify({ identifier })
    });
  }

  lookupByTitle(title: string): Promise<ItemDraft | null> {
    return this.requestJson<ItemDraft | null>('/lookup/title', {
      method: 'POST',
      body: JSON.stringify({ title })
    });
  }

  searchPapers(input: PaperSearchQuery): Promise<PaperSearchResponse> {
    return this.requestJson<PaperSearchResponse>('/lookup/search', {
      method: 'POST',
      body: JSON.stringify(input)
    });
  }

  searchAuthorProfiles(query: string): Promise<AuthorProfileSummary[]> {
    return this.requestJson<AuthorProfileSummary[]>('/lookup/authors/search', {
      method: 'POST',
      body: JSON.stringify({ query })
    });
  }

  fetchAuthorWorks(input: {
    openalex_id?: string | null;
    orcid?: string | null;
    sinta_id?: string | null;
  }): Promise<AuthorWorksResponse> {
    return this.requestJson<AuthorWorksResponse>('/lookup/authors/works', {
      method: 'POST',
      body: JSON.stringify(input)
    });
  }

  fetchCitationGraph(input: {
    doi?: string | null;
    title?: string | null;
    max_per_group?: number;
  }): Promise<CitationGraph> {
    return this.requestJson<CitationGraph>('/lookup/citation-graph', {
      method: 'POST',
      body: JSON.stringify({
        doi: input.doi || undefined,
        title: input.title || undefined,
        max_per_group: input.max_per_group ?? 6
      })
    });
  }

  // Collections
  listCollections(wid: string): Promise<Collection[]> {
    return this.requestJson<Collection[]>(`/workspaces/${wid}/collections`);
  }

  createCollection(
    wid: string,
    input: { name: string; parent_id?: string | null; icon?: string | null }
  ): Promise<Collection> {
    return this.requestJson<Collection>(`/workspaces/${wid}/collections`, {
      method: 'POST',
      body: JSON.stringify(input)
    });
  }

  updateCollection(
    wid: string,
    cid: string,
    input: { name?: string; parent_id?: string | null; icon?: string | null; sort_order?: number }
  ): Promise<Collection> {
    return this.requestJson<Collection>(`/workspaces/${wid}/collections/${cid}`, {
      method: 'PATCH',
      body: JSON.stringify(input)
    });
  }

  deleteCollection(wid: string, cid: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/collections/${cid}`, { method: 'DELETE' });
  }

  addItemToCollection(wid: string, cid: string, itemId: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/collections/${cid}/items/${itemId}`, {
      method: 'POST'
    });
  }

  removeItemFromCollection(wid: string, cid: string, itemId: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/collections/${cid}/items/${itemId}`, {
      method: 'DELETE'
    });
  }

  // Tags
  listTags(wid: string): Promise<Tag[]> {
    return this.requestJson<Tag[]>(`/workspaces/${wid}/tags`);
  }

  createTag(wid: string, input: { name: string; color_hex: string }): Promise<Tag> {
    return this.requestJson<Tag>(`/workspaces/${wid}/tags`, {
      method: 'POST',
      body: JSON.stringify(input)
    });
  }

  updateTag(wid: string, tid: string, input: { name?: string; color_hex?: string }): Promise<Tag> {
    return this.requestJson<Tag>(`/workspaces/${wid}/tags/${tid}`, {
      method: 'PATCH',
      body: JSON.stringify(input)
    });
  }

  deleteTag(wid: string, tid: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/tags/${tid}`, { method: 'DELETE' });
  }

  addTagToItem(wid: string, tid: string, itemId: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/tags/${tid}/items/${itemId}`, {
      method: 'POST'
    });
  }

  removeTagFromItem(wid: string, tid: string, itemId: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/tags/${tid}/items/${itemId}`, {
      method: 'DELETE'
    });
  }

  // Attachments
  listAttachments(wid: string, itemId: string): Promise<Attachment[]> {
    return this.requestJson<Attachment[]>(`/workspaces/${wid}/items/${itemId}/attachments`);
  }

  uploadAttachment(wid: string, itemId: string, file: File): Promise<UploadAttachmentResponse> {
    const form = new FormData();
    form.append('file', file, file.name);
    return this.requestJson<UploadAttachmentResponse>(
      `/workspaces/${wid}/items/${itemId}/attachments`,
      { method: 'POST', body: form }
    );
  }

  fetchOpenAccessPdf(wid: string, itemId: string): Promise<UploadAttachmentResponse> {
    return this.requestJson<UploadAttachmentResponse>(
      `/workspaces/${wid}/items/${itemId}/attachments/fetch-oa`,
      { method: 'POST' }
    );
  }

  renameAttachment(wid: string, id: string, fileName: string): Promise<Attachment> {
    return this.requestJson<Attachment>(`/workspaces/${wid}/attachments/${id}`, {
      method: 'PATCH',
      body: JSON.stringify({ file_name: fileName })
    });
  }

  deleteAttachment(wid: string, id: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/attachments/${id}`, { method: 'DELETE' });
  }

  async fetchAttachmentBytes(wid: string, id: string): Promise<Uint8Array> {
    const res = await this.rawFetch(`/workspaces/${wid}/attachments/${id}/file`);
    if (!res.ok) {
      throw await this.parseError(res);
    }
    const buf = await res.arrayBuffer();
    return new Uint8Array(buf);
  }

  // Annotations
  listAnnotations(wid: string, attachmentId: string): Promise<Annotation[]> {
    return this.requestJson<Annotation[]>(
      `/workspaces/${wid}/attachments/${attachmentId}/annotations`
    );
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
    return this.requestJson<Annotation>(
      `/workspaces/${wid}/attachments/${attachmentId}/annotations`,
      { method: 'POST', body: JSON.stringify(input) }
    );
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
    return this.requestJson<Annotation>(`/workspaces/${wid}/annotations/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(input)
    });
  }

  deleteAnnotation(wid: string, id: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/annotations/${id}`, { method: 'DELETE' });
  }

  subscribeAnnotations(
    wid: string,
    attachmentId: string,
    onEvent: (ev: AnnotationStreamEvent) => void,
    onStatus?: (connected: boolean) => void
  ): () => void {
    const controller = new AbortController();
    let stopped = false;

    const connect = async () => {
      let retryMs = 1500;
      while (!stopped) {
        try {
          const tokens = this.getTokens();
          const headers: Record<string, string> = { Accept: 'text/event-stream' };
          if (tokens?.access_token) {
            headers['Authorization'] = `Bearer ${tokens.access_token}`;
          }
          const resp = await fetch(
            `${this.baseUrl}/workspaces/${wid}/attachments/${attachmentId}/annotations/stream`,
            { headers, signal: controller.signal }
          );
          if (!resp.ok || !resp.body) {
            onStatus?.(false);
            throw new Error(`SSE HTTP ${resp.status}`);
          }
          onStatus?.(true);
          retryMs = 1500;

          const reader = resp.body.getReader();
          const decoder = new TextDecoder();
          let buffer = '';
          while (!stopped) {
            const { value, done } = await reader.read();
            if (done) break;
            buffer += decoder.decode(value, { stream: true });
            const blocks = buffer.split(/\r?\n\r?\n/);
            buffer = blocks.pop() ?? '';
            for (const block of blocks) {
              const dataLines = block
                .split(/\r?\n/)
                .filter((line) => line.startsWith('data:'))
                .map((line) => line.slice(5).trimStart());
              if (dataLines.length === 0) continue;
              const raw = dataLines.join('\n');
              try {
                const ev = JSON.parse(raw) as AnnotationStreamEvent;
                onEvent(ev);
              } catch {
                // ignore malformed keep-alive/event frame
              }
            }
          }
        } catch {
          if (stopped) break;
          onStatus?.(false);
        }

        if (stopped) break;
        await new Promise((resolve) => setTimeout(resolve, retryMs));
        retryMs = Math.min(retryMs * 2, 15000);
      }
      onStatus?.(false);
    };

    void connect();

    return () => {
      stopped = true;
      controller.abort();
      onStatus?.(false);
    };
  }

  exportAnnotationsMarkdown(wid: string, attachmentId: string): Promise<string> {
    return this.requestText(`/workspaces/${wid}/attachments/${attachmentId}/annotations/markdown`);
  }

  // Notes
  listNotes(wid: string, itemId?: string): Promise<Note[]> {
    const q = buildQuery({ item_id: itemId });
    return this.requestJson<Note[]>(`/workspaces/${wid}/notes${q}`);
  }

  createNote(
    wid: string,
    input: { item_id?: string | null; title: string; content_md: string }
  ): Promise<Note> {
    return this.requestJson<Note>(`/workspaces/${wid}/notes`, {
      method: 'POST',
      body: JSON.stringify(input)
    });
  }

  updateNote(
    wid: string,
    id: string,
    input: { item_id?: string | null; title?: string; content_md?: string }
  ): Promise<Note> {
    return this.requestJson<Note>(`/workspaces/${wid}/notes/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(input)
    });
  }

  deleteNote(wid: string, id: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/notes/${id}`, { method: 'DELETE' });
  }

  // Citations
  listStyles(workspaceId?: string): Promise<CitationStyle[]> {
    return this.requestJson<CitationStyle[]>(
      `/citations/styles${buildQuery({ workspace_id: workspaceId })}`
    );
  }

  uploadCustomStyle(
    wid: string,
    input: { name: string; csl_id?: string; csl_xml: string }
  ): Promise<{ id: string; workspace_id: string; name: string; created_at: string }> {
    return this.requestJson(`/workspaces/${wid}/citations/styles`, {
      method: 'POST',
      body: JSON.stringify(input)
    });
  }

  formatCitations(input: {
    workspace_id?: string;
    item_ids: string[];
    style: string;
    mode?: CitationMode;
    format?: CitationFormat;
  }): Promise<FormatCitationsResponse> {
    return this.requestJson<FormatCitationsResponse>('/citations/format', {
      method: 'POST',
      body: JSON.stringify(input)
    });
  }

  // Search
  search(wid: string, params: SearchParams): Promise<SearchResponse> {
    const q = buildQuery({
      q: params.q,
      collection_id: params.collection_id,
      tag_id: params.tag_id,
      year_from: params.year_from,
      year_to: params.year_to,
      limit: params.limit ?? 100,
      offset: params.offset ?? 0
    });
    return this.requestJson<SearchResponse>(`/workspaces/${wid}/search${q}`);
  }

  // AI Research Assistant
  askPaperAi(
    wid: string,
    itemId: string,
    question: string,
    config: AiConfig
  ): Promise<AiAnswer> {
    return this.requestJson<AiAnswer>(`/workspaces/${wid}/items/${itemId}/ai/ask`, {
      method: 'POST',
      body: JSON.stringify({ question, config })
    });
  }

  summarizePaperAi(
    wid: string,
    itemId: string,
    config: AiConfig,
    saveAsNote = false
  ): Promise<StructuredPaperSummary> {
    return this.requestJson<StructuredPaperSummary>(
      `/workspaces/${wid}/items/${itemId}/ai/summarize`,
      {
        method: 'POST',
        body: JSON.stringify({ config, save_as_note: saveAsNote })
      }
    );
  }

  semanticSearch(
    wid: string,
    query: string,
    config?: AiConfig,
    limit = 40
  ): Promise<SemanticSearchResponse> {
    return this.requestJson<SemanticSearchResponse>(
      `/workspaces/${wid}/ai/semantic-search`,
      {
        method: 'POST',
        body: JSON.stringify({ query, config, limit })
      }
    );
  }

  // Server API Keys
  listApiKeys(): Promise<ApiKeyInfo[]> {
    return this.requestJson<ApiKeyInfo[]>('/auth/api-keys');
  }

  createApiKey(name: string, expiresInDays?: number): Promise<CreateApiKeyResponse> {
    return this.requestJson<CreateApiKeyResponse>('/auth/api-keys', {
      method: 'POST',
      body: JSON.stringify({
        name,
        expires_in_days: expiresInDays && expiresInDays > 0 ? expiresInDays : null
      })
    });
  }

  deleteApiKey(id: string): Promise<void> {
    return this.requestJson<void>(`/auth/api-keys/${id}`, { method: 'DELETE' });
  }

  // Workspace Members
  listWorkspaceMembers(wid: string): Promise<WorkspaceMember[]> {
    return this.requestJson<WorkspaceMember[]>(`/workspaces/${wid}/members`);
  }

  addWorkspaceMember(wid: string, email: string, role: WorkspaceRole): Promise<WorkspaceMember> {
    return this.requestJson<WorkspaceMember>(`/workspaces/${wid}/members`, {
      method: 'POST',
      body: JSON.stringify({ email, role })
    });
  }

  removeWorkspaceMember(wid: string, userId: string): Promise<void> {
    return this.requestJson<void>(`/workspaces/${wid}/members/${userId}`, {
      method: 'DELETE'
    });
  }

  // Office Plugins & Hosted Downloads
  getGoogleDocsBundle(): Promise<GoogleDocsBundle> {
    return this.requestJson<GoogleDocsBundle>('/plugins/google-docs');
  }

  async checkForUpdates(): Promise<UpdateInfo> {
    try {
      const resp = await fetch(`${this.baseUrl}/updates/check`, {
        method: 'GET',
        cache: 'no-store',
        headers: { Accept: 'application/json' }
      });
      if (resp.ok) {
        return (await resp.json()) as UpdateInfo;
      }
    } catch {
      // fall through to direct GitHub Releases check
    }

    const currentVersion = '0.5.1';
    const parseSemver = (raw: string): [number, number, number] | null => {
      const clean = raw.trim().replace(/^[vV]/, '').split(/[-+]/)[0] ?? '';
      const parts = clean.split('.').map((p) => Number.parseInt(p, 10));
      if (parts.length < 3 || parts.slice(0, 3).some((n) => Number.isNaN(n))) return null;
      return [parts[0], parts[1], parts[2]];
    };
    const isNewer = (cur: string, lat: string): boolean => {
      const a = parseSemver(cur);
      const b = parseSemver(lat);
      if (!a || !b) return false;
      return b[0] > a[0] || (b[0] === a[0] && (b[1] > a[1] || (b[1] === a[1] && b[2] > a[2])));
    };

    const headers = { Accept: 'application/vnd.github+json' };
    let releaseResp = await fetch(
      'https://api.github.com/repos/yudhaislamisulistya/sitasia/releases/latest',
      { headers, cache: 'no-store' }
    );
    let release: Record<string, unknown> | null = null;
    if (releaseResp.ok) {
      release = (await releaseResp.json()) as Record<string, unknown>;
    } else {
      const listResp = await fetch(
        'https://api.github.com/repos/yudhaislamisulistya/sitasia/releases?per_page=1',
        { headers, cache: 'no-store' }
      );
      if (!listResp.ok) {
        throw new Error(`GitHub Releases returned HTTP ${releaseResp.status} (fallback HTTP ${listResp.status})`);
      }
      const list = (await listResp.json()) as Record<string, unknown>[];
      release = list[0] ?? null;
    }

    if (!release || typeof release.tag_name !== 'string') {
      throw new Error('No published GitHub releases found yet');
    }
    const latestVersion = release.tag_name.trim().replace(/^[vV]/, '');
    const body = typeof release.body === 'string' ? release.body.trim() : '';
    return {
      current_version: currentVersion,
      latest_version: latestVersion,
      update_available: isNewer(currentVersion, latestVersion),
      release_url:
        typeof release.html_url === 'string' && release.html_url.startsWith('https://github.com/')
          ? release.html_url
          : 'https://github.com/yudhaislamisulistya/sitasia/releases',
      release_notes: body ? (body.length > 500 ? `${body.slice(0, 499)}…` : body) : undefined,
      published_at: typeof release.published_at === 'string' ? release.published_at : undefined
    };
  }

  async openExternalUrl(url: string): Promise<void> {
    if (typeof window !== 'undefined') {
      window.open(url, '_blank', 'noopener,noreferrer');
    }
  }

  async saveAttachmentToDownloads(wid: string, id: string, fileName: string): Promise<string> {
    const bytes = await this.fetchAttachmentBytes(wid, id);
    const copy = new Uint8Array(bytes.byteLength);
    copy.set(bytes);
    const blob = new Blob([copy], { type: 'application/pdf' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = fileName || 'paper.pdf';
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    return fileName || 'paper.pdf';
  }

  getWordManifestDownloadUrl(origin?: string | null): string {
    const trimmed = origin?.trim();
    const qs = trimmed ? `?origin=${encodeURIComponent(trimmed)}` : '';
    return `${this.baseUrl}/plugins/word/manifest.xml${qs}`;
  }

  getLibreOfficeOxtDownloadUrl(): string {
    return `${this.baseUrl}/plugins/libreoffice/sitasia-writer.oxt`;
  }
}
