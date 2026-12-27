export interface Author {
  given?: string;
  family?: string;
  literal?: string;
  orcid?: string;
}

export type CslItemType =
  | "article-journal"
  | "paper-conference"
  | "book"
  | "chapter"
  | "thesis"
  | "report"
  | "webpage"
  | "article"
  | "dataset"
  | "software"
  | "manuscript"
  | "misc";

export interface ScrapedPaper {
  item_type: CslItemType;
  title: string;
  authors: Author[];
  year?: number;
  venue?: string;
  volume?: string;
  issue?: string;
  pages?: string;
  publisher?: string;
  doi?: string;
  isbn?: string;
  issn?: string;
  arxiv_id?: string;
  pmid?: string;
  url?: string;
  pdf_url?: string;
  language?: string;
  abstract_text?: string;
  source_site: string;
  detected_via: string[];
}

export type ConnectorMode = "desktop" | "server";

export interface ConnectorSettings {
  mode: ConnectorMode;
  desktopUrl: string;
  serverUrl: string;
  apiKey: string;
  defaultWorkspaceId: string;
  defaultCollectionId: string;
  autoFetchOaPdf?: boolean;
}

export const DEFAULT_SETTINGS: ConnectorSettings = {
  mode: "desktop",
  desktopUrl: "http://127.0.0.1:23119",
  serverUrl: "http://localhost:8080",
  apiKey: "",
  defaultWorkspaceId: "",
  defaultCollectionId: "",
  autoFetchOaPdf: true,
};

export interface TargetWorkspace {
  id: string;
  name: string;
  slug?: string;
  type?: string;
  role?: string;
}

export interface TargetCollection {
  id: string;
  workspace_id: string;
  parent_id: string | null;
  name: string;
  icon?: string | null;
  sort_order?: number;
}

export interface PingResult {
  ok: boolean;
  mode: ConnectorMode;
  service: string;
  version?: string;
  user?: string;
  error?: string;
}

export interface TargetsResult {
  workspaces: TargetWorkspace[];
  collections: TargetCollection[];
  workspaceId: string;
}

export interface SaveResult {
  ok: boolean;
  itemId?: string;
  title?: string;
  deduplicated?: boolean;
  oaPdfFetched?: boolean;
  target: ConnectorMode;
  error?: string;
}

export interface EnrichResult {
  ok: boolean;
  draft?: Partial<ScrapedPaper>;
  error?: string;
}

export type ConnectorRequest =
  | { type: "EXTRACT_METADATA" }
  | { type: "GET_SETTINGS" }
  | { type: "SAVE_SETTINGS"; settings: Partial<ConnectorSettings> }
  | { type: "PING_TARGET"; settings?: Partial<ConnectorSettings> }
  | {
      type: "LOAD_TARGETS";
      workspaceId?: string;
      settings?: Partial<ConnectorSettings>;
    }
  | {
      type: "SAVE_PAPER";
      paper: ScrapedPaper;
      workspaceId?: string;
      collectionId?: string;
      settings?: Partial<ConnectorSettings>;
    }
  | {
      type: "ENRICH_IDENTIFIER";
      identifier: string;
      settings?: Partial<ConnectorSettings>;
    };
