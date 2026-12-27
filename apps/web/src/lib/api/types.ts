export type WorkspaceType = 'personal' | 'group';
export type WorkspaceRole = 'owner' | 'editor' | 'viewer';

export interface User {
  id: string;
  email: string;
  username: string;
  display_name: string;
  created_at: string;
  updated_at: string;
}

export interface Workspace {
  id: string;
  name: string;
  slug: string;
  type: WorkspaceType;
  owner_id: string;
  role?: WorkspaceRole;
  created_at: string;
}

export interface AuthTokens {
  access_token: string;
  refresh_token: string;
}

export interface AuthResponse {
  user: User;
  workspace?: Workspace;
  access_token: string;
  refresh_token: string;
  token_type: string;
}

export interface Author {
  given?: string;
  family?: string;
  literal?: string;
  orcid?: string;
}

export type ItemType =
  | 'article-journal'
  | 'paper-conference'
  | 'book'
  | 'chapter'
  | 'thesis'
  | 'report'
  | 'webpage'
  | 'article'
  | 'dataset'
  | 'software'
  | 'manuscript'
  | 'misc';

export interface ItemDraft {
  item_type: ItemType;
  citation_key?: string | null;
  title: string;
  abstract_text?: string | null;
  authors: Author[];
  year?: number | null;
  date_issued?: string | null;
  venue?: string | null;
  volume?: string | null;
  issue?: string | null;
  pages?: string | null;
  publisher?: string | null;
  doi?: string | null;
  isbn?: string | null;
  issn?: string | null;
  arxiv_id?: string | null;
  pmid?: string | null;
  url?: string | null;
  language?: string | null;
  extra_json?: Record<string, unknown>;
}

export interface Item {
  id: string;
  workspace_id: string;
  item_type: ItemType;
  citation_key: string;
  title: string;
  abstract_text: string | null;
  authors: Author[];
  year: number | null;
  date_issued: string | null;
  venue: string | null;
  volume: string | null;
  issue: string | null;
  pages: string | null;
  publisher: string | null;
  doi: string | null;
  isbn: string | null;
  issn: string | null;
  arxiv_id: string | null;
  pmid: string | null;
  url: string | null;
  language: string | null;
  csl_json: Record<string, unknown>;
  extra_json: Record<string, unknown>;
  is_favorite: boolean;
  is_read: boolean;
  is_trashed: boolean;
  trashed_at: string | null;
  version: number;
  revision: number | null;
  created_by: string | null;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
  has_pdf?: boolean;
}

export interface UpdateItemInput {
  item_type?: ItemType;
  citation_key?: string;
  title?: string;
  abstract_text?: string | null;
  authors?: Author[];
  year?: number | null;
  date_issued?: string | null;
  venue?: string | null;
  volume?: string | null;
  issue?: string | null;
  pages?: string | null;
  publisher?: string | null;
  doi?: string | null;
  isbn?: string | null;
  issn?: string | null;
  arxiv_id?: string | null;
  pmid?: string | null;
  url?: string | null;
  language?: string | null;
  extra_json?: Record<string, unknown>;
  is_favorite?: boolean;
  is_read?: boolean;
  is_trashed?: boolean;
}

export type ReferenceFormat = 'bibtex' | 'ris' | 'csljson' | 'endnotexml' | 'latex';

export interface ImportResult {
  imported: number;
  items: Item[];
}

export type DuplicateReason =
  | { kind: 'exact_doi' }
  | { kind: 'exact_arxiv_id' }
  | { kind: 'exact_isbn' }
  | { kind: 'exact_pmid' }
  | {
      kind: 'fuzzy_title_match';
      title_similarity: number;
      year_match: boolean;
      author_overlap: number;
    };

export interface DuplicateCandidate {
  primary_id: string;
  duplicate_id: string;
  confidence: number;
  reason: DuplicateReason;
}

export interface MergeAllResult {
  merged_groups: number;
  removed_count: number;
  remaining_duplicates: number;
}

export interface Collection {
  id: string;
  workspace_id: string;
  parent_id: string | null;
  name: string;
  icon: string | null;
  sort_order: number;
  version: number;
  revision: number | null;
  updated_at: string;
  deleted_at: string | null;
}

export interface Tag {
  id: string;
  workspace_id: string;
  name: string;
  color_hex: string;
  version: number;
  revision: number | null;
  updated_at: string;
  deleted_at: string | null;
}

export interface Attachment {
  id: string;
  workspace_id: string;
  item_id: string;
  file_name: string;
  mime_type: string;
  file_size: number;
  sha256_hash: string;
  storage_key: string;
  extracted_text: string | null;
  page_count: number | null;
  version: number;
  revision: number | null;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
}

export interface UploadAttachmentResponse {
  attachment: Attachment;
  deduplicated: boolean;
  detected_doi?: string;
  detected_arxiv_id?: string;
  title_hint?: string | null;
  author_hint?: string | null;
  year_hint?: number | null;
  venue_hint?: string | null;
  grobid_tei_xml?: string;
  oa_source?: string;
  oa_url?: string;
}

export interface RetractionStatus {
  retracted: boolean;
  reason?: string;
  notice_doi?: string;
  updated_at?: string;
  source: string;
  checked_at: string;
}

export interface CheckRetractionResponse {
  item: Item;
  status: RetractionStatus;
}

export type AnnotationType = 'highlight' | 'note' | 'area';

export interface AnnotationRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface AnnotationPosition {
  rects?: AnnotationRect[];
  x?: number;
  y?: number;
}

export interface Annotation {
  id: string;
  workspace_id: string;
  attachment_id: string;
  annotation_type: AnnotationType;
  page_number: number;
  color_hex: string;
  position_json: AnnotationPosition;
  selected_text: string | null;
  comment: string | null;
  created_by: string | null;
  version: number;
  revision: number | null;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
}

export interface AnnotationStreamEvent {
  workspace_id: string;
  attachment_id: string;
  event_type: 'created' | 'updated' | 'deleted';
  annotation?: Annotation;
  deleted_id?: string;
  actor_id: string;
}

export interface Note {
  id: string;
  workspace_id: string;
  item_id: string | null;
  title: string;
  content_md: string;
  version: number;
  revision: number | null;
  created_by: string | null;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
}

export interface CitationStyle {
  id: string;
  name: string;
  custom: boolean;
}

export type CitationMode = 'in-text' | 'bibliography';
export type CitationFormat = 'plain' | 'html';

export interface FormatCitationsResponse {
  style: string;
  mode?: CitationMode;
  in_text: string[];
  bibliography: string[];
}

export interface SearchHit {
  item: Item;
  rank: number;
  matched_sources: string[];
}

export interface SearchResponse {
  query: string;
  hits: SearchHit[];
}

export interface ListItemsParams {
  collection_id?: string;
  tag_id?: string;
  is_favorite?: boolean;
  is_read?: boolean;
  is_trashed?: boolean;
  has_pdf?: boolean;
  limit?: number;
  offset?: number;
}

export interface SearchParams {
  q: string;
  collection_id?: string;
  tag_id?: string;
  year_from?: number;
  year_to?: number;
  limit?: number;
  offset?: number;
}

export interface ApiKeyInfo {
  id: string;
  name: string;
  key_prefix: string;
  last_used_at: string | null;
  expires_at: string | null;
  created_at: string;
}

export interface CreateApiKeyResponse {
  api_key: string;
  key: ApiKeyInfo;
}

export interface WorkspaceMember {
  workspace_id: string;
  user_id: string;
  email: string;
  username: string;
  display_name: string;
  role: WorkspaceRole;
  joined_at: string;
}

export interface DesktopSettingsSnapshot {
  watch_folder: string | null;
  auto_export_bib: string | null;
  obsidian_vault?: string | null;
  sync_server_url: string | null;
  sync_configured: boolean;
}

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_url: string;
  download_url?: string;
  asset_name?: string;
  release_notes?: string;
  published_at?: string;
}

export interface SyncStatus {
  configured: boolean;
  server_url: string | null;
  last_revision: number;
  pending_outbox: number;
  last_synced_at: string | null;
  last_error: string | null;
}

export interface SyncReport {
  pulled: number;
  pushed: number;
  conflicts_resolved: number;
  latest_revision: number;
}

export interface GraphCluster {
  id: number;
  label: string;
  count: number;
}

export interface GraphPaper {
  id: string;
  openalex_id: string;
  doi?: string;
  title: string;
  authors: string[];
  year?: number;
  venue?: string;
  cited_by_count: number;
  relation: 'seed' | 'reference' | 'cited_by' | 'related' | string;
  cluster_id?: number;
  topic?: string;
  degree?: number;
}

export interface GraphEdge {
  source: string;
  target: string;
  kind: 'cites' | 'related' | 'co_cited' | 'shared_author' | 'shared_topic' | string;
  weight?: number;
}

export interface JournalMetrics {
  source_name?: string;
  issn?: string;
  cited_by_count: number;
  works_count: number;
  h_index?: number;
  two_yr_mean_citedness?: number;
  estimated_quartile?: string;
  is_oa?: boolean;
  is_doaj?: boolean;
  country_code?: string;
}

export interface CitationGraph {
  seed: GraphPaper;
  nodes: GraphPaper[];
  edges: GraphEdge[];
  clusters?: GraphCluster[];
  journal_metrics?: JournalMetrics;
}

export type SlrDecision = 'unscreened' | 'include' | 'exclude' | 'maybe';
export type SlrStage = 'title_abstract' | 'full_text' | 'completed';

export interface SlrRecord {
  decision: SlrDecision;
  stage?: SlrStage;
  exclusion_reason?: string;
  method?: string;
  dataset?: string;
  metric?: string;
  findings?: string;
  gap?: string;
  sinta_quartile?: string;
  qa_scores?: Record<string, 0 | 0.5 | 1>;
  custom_fields?: Record<string, string>;
}

export interface SlrNamedItem {
  id: string;
  label: string;
}

export interface SlrProtocol {
  title: string;
  research_questions: string[];
  inclusion_criteria: string[];
  exclusion_criteria: string[];
  qa_criteria: SlrNamedItem[];
  custom_columns: SlrNamedItem[];
}

export type AiProvider = 'ollama' | 'openai_compatible' | 'gemini' | 'custom';

export interface AiConfig {
  provider: AiProvider;
  provider_name?: string;
  base_url?: string;
  chat_path?: string;
  embeddings_path?: string;
  api_key_header?: string;
  model: string;
  api_key?: string;
  embedding_model?: string;
}

export interface SemanticSearchHit {
  item_id: string;
  score: number;
  mode: string;
  snippet?: string;
}

export interface SemanticSearchResponse {
  query: string;
  mode: string;
  hits: SemanticSearchHit[];
  warning?: string;
}

export interface ContextChunk {
  source: string;
  page_number?: number;
  text: string;
  score: number;
}

export interface AiAnswer {
  answer: string;
  citations: ContextChunk[];
  model: string;
  provider: AiProvider;
}

export interface StructuredPaperSummary {
  problem: string;
  method: string;
  dataset: string;
  results: string;
  limitations: string;
  markdown: string;
}

export interface SmartCollection {
  id: string;
  name: string;
  query?: string;
  match_mode?: 'phrase' | 'all_words' | 'any_word';
  search_scope?: 'title_abstract' | 'title_only' | 'all_metadata';
  item_type?: ItemType | '';
  year_from?: number | null;
  year_to?: number | null;
  tag_id?: string | null;
  collection_id?: string | null;
  is_favorite?: boolean;
  unread_only?: boolean;
  has_doi?: boolean;
  has_pdf?: boolean;
}

export interface PluginInstallStatus {
  os: string;
  bridge_word_url: string;
  word_manifest_path: string;
  word_installed: boolean;
  word_source_url: string | null;
  word_auto_sideload_supported: boolean;
  libreoffice_oxt_path: string;
  libreoffice_oxt_saved: boolean;
  libreoffice_unopkg_path: string | null;
  libreoffice_installed: boolean;
}

export interface PluginActionResult {
  ok: boolean;
  installed: boolean;
  path: string;
  source_url: string | null;
  message: string;
  next_step: string;
}

export interface GoogleDocsBundle {
  appsscript_json: string;
  code_gs: string;
  sidebar_html: string;
}

export interface PaperSearchQuery {
  query: string;
  sources?: string[];
  year_from?: number | null;
  year_to?: number | null;
  oa_only?: boolean;
  page?: number;
  limit?: number;
  refresh?: boolean;
  s2_api_key?: string;
}

export interface PaperSearchResult {
  id: string;
  item_type: ItemType;
  title: string;
  authors: Author[];
  year?: number | null;
  venue?: string | null;
  publisher?: string | null;
  doi?: string | null;
  arxiv_id?: string | null;
  url?: string | null;
  abstract_text?: string | null;
  citation_count?: number | null;
  oa_pdf_url?: string | null;
  sources: string[];
}

export interface PaperSearchResponse {
  query: string;
  results: PaperSearchResult[];
  sources_queried: string[];
  warnings: string[];
  cached: boolean;
  page?: number;
  per_page?: number;
  total_estimate?: number | null;
  has_more?: boolean;
}

export interface AuthorProfileSummary {
  id: string;
  display_name: string;
  affiliation?: string | null;
  orcid?: string | null;
  sinta_id?: string | null;
  works_count: number;
  cited_by_count: number;
  h_index?: number | null;
  i10_index?: number | null;
  source: string;
  profile_url?: string | null;
}

export interface SintaProfileSummary {
  sinta_id: string;
  name?: string | null;
  affiliation?: string | null;
  sinta_score_overall?: string | null;
  sinta_score_3yr?: string | null;
  profile_url: string;
}

export interface AuthorWorksResponse {
  profile: AuthorProfileSummary;
  sinta?: SintaProfileSummary | null;
  works: PaperSearchResult[];
  warnings: string[];
}

export interface ClaimedResearcherProfile {
  openalex_id?: string | null;
  display_name: string;
  affiliation?: string | null;
  orcid?: string | null;
  sinta_id?: string | null;
  scholar_url?: string | null;
  cited_by_count?: number;
  h_index?: number | null;
  i10_index?: number | null;
  sinta_score_overall?: string | null;
  sinta_score_3yr?: string | null;
  last_synced_at?: string | null;
}
