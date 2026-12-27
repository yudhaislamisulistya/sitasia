import type { Author, CslItemType, ScrapedPaper } from "./types.ts";

export interface ElementLike {
  textContent: string | null;
  getAttribute(name: string): string | null;
}

export interface DocumentLike {
  title: string;
  body?: { textContent: string | null } | null;
  querySelector(selector: string): ElementLike | null;
  querySelectorAll(selector: string): ArrayLike<ElementLike>;
}

const DOI_REGEX = /\b(10\.\d{4,9}\/[^\s"'<>\]),;]+)/i;
const ARXIV_ID_REGEX = /\b(?:arXiv:\s*)?(\d{4}\.\d{4,5}(?:v\d+)?)\b/i;
const ARXIV_OLD_REGEX = /\b(?:arXiv:\s*)?([a-z-]+(?:\.[A-Z]{2})?\/\d{7}(?:v\d+)?)\b/i;
const YEAR_REGEX = /\b((?:18|19|20)\d{2})\b/;
const PMID_URL_REGEX = /pubmed\.ncbi\.nlm\.nih\.gov\/(\d{5,10})/i;
const ISBN_REGEX = /(?:isbn(?:-1[03])?:?\s*)?((?:97[89][-\s]?)?\d{1,5}[-\s]?\d{1,7}[-\s]?\d{1,7}[-\s]?[\dX])/i;

function cleanWhitespace(raw: string | null | undefined): string {
  if (!raw) return "";
  return raw.replace(/\s+/g, " ").trim();
}

function nonEmpty(raw: string | null | undefined): string | undefined {
  const cleaned = cleanWhitespace(raw);
  return cleaned.length > 0 ? cleaned : undefined;
}

/**
 * Normalize a DOI string by stripping prefixes (`https://doi.org/`, `doi:`)
 * and trailing punctuation. Returns `undefined` if it does not look like a DOI.
 */
export function normalizeDoi(raw: string | null | undefined): string | undefined {
  if (!raw) return undefined;
  let value = cleanWhitespace(raw);
  value = value.replace(/^https?:\/\/(?:dx\.)?doi\.org\//i, "");
  value = value.replace(/^doi:\s*/i, "");
  value = value.replace(/^info:doi\//i, "");
  value = value.replace(/[.,;)\]>]+$/, "");
  value = value.trim();
  const match = value.match(/^(10\.\d{4,9}\/\S+)$/i);
  return match ? match[1] : undefined;
}

export function normalizeArxivId(raw: string | null | undefined): string | undefined {
  if (!raw) return undefined;
  let value = cleanWhitespace(raw);
  value = value.replace(/^https?:\/\/(?:www\.)?arxiv\.org\/(?:abs|pdf|html)\//i, "");
  value = value.replace(/\.pdf$/i, "");
  value = value.replace(/^arXiv:\s*/i, "");
  const modern = value.match(/^(\d{4}\.\d{4,5}(?:v\d+)?)$/i);
  if (modern) return modern[1];
  const old = value.match(/^([a-z-]+(?:\.[A-Z]{2})?\/\d{7}(?:v\d+)?)$/i);
  if (old) return old[1];
  return undefined;
}

export function extractYear(raw: string | null | undefined): number | undefined {
  if (!raw) return undefined;
  const match = raw.match(YEAR_REGEX);
  if (!match) return undefined;
  const year = Number.parseInt(match[1], 10);
  const maxYear = new Date().getUTCFullYear() + 2;
  if (year >= 1800 && year <= maxYear) return year;
  return undefined;
}

export function normalizeAuthor(raw: string | null | undefined): Author | undefined {
  const cleaned = cleanWhitespace(raw).replace(/\s*\(\s*ORCID[^)]*\)/gi, "");
  if (!cleaned) return undefined;

  if (cleaned.includes(",")) {
    const [familyPart, ...rest] = cleaned.split(",");
    const family = nonEmpty(familyPart);
    const given = nonEmpty(rest.join(" "));
    if (family && given) {
      return { given, family };
    }
    if (family) {
      return { family };
    }
  }

  const tokens = cleaned.split(/\s+/).filter(Boolean);
  if (tokens.length === 1) {
    return { family: tokens[0] };
  }
  const family = tokens[tokens.length - 1];
  const given = tokens.slice(0, -1).join(" ");
  return { given, family };
}

export function formatAuthorsInput(authors: Author[]): string {
  return authors
    .map((a) => {
      if (a.literal) return a.literal.trim();
      if (a.family && a.given) return `${a.family}, ${a.given}`;
      return (a.family ?? a.given ?? "").trim();
    })
    .filter(Boolean)
    .join("; ");
}

export function parseAuthorsInput(raw: string): Author[] {
  return raw
    .split(/[;\n]+/)
    .map((part) => normalizeAuthor(part))
    .filter((a): a is Author => Boolean(a));
}

function dedupeAuthors(authors: Author[]): Author[] {
  const seen = new Set<string>();
  const out: Author[] = [];
  for (const author of authors) {
    const key = [
      (author.literal ?? "").toLowerCase(),
      (author.family ?? "").toLowerCase(),
      (author.given ?? "").toLowerCase(),
    ].join("|");
    if (key === "||" || seen.has(key)) continue;
    seen.add(key);
    out.push(author);
  }
  return out;
}

function detectSite(url: string, metaMap: Map<string, string[]>): string {
  let host = "";
  try {
    host = new URL(url).hostname.toLowerCase();
  } catch {
    host = url.toLowerCase();
  }

  if (host.includes("scholar.google.")) return "Google Scholar";
  if (host.includes("ieeexplore.ieee.org")) return "IEEE Xplore";
  if (host.includes("sciencedirect.com")) return "ScienceDirect";
  if (host.includes("springer.com") || host.includes("springeropen.com")) return "Springer";
  if (host.includes("nature.com")) return "Nature";
  if (host.includes("dl.acm.org")) return "ACM Digital Library";
  if (host.includes("arxiv.org")) return "arXiv";
  if (host.includes("pubmed.ncbi.nlm.nih.gov") || url.includes("ncbi.nlm.nih.gov/pubmed")) {
    return "PubMed";
  }
  if (host.includes("garuda.kemdikbud.go.id") || host.includes("sinta.kemdikbud.go.id")) {
    return "Garuda / SINTA";
  }

  const generators = metaMap.get("generator") ?? [];
  if (generators.some((g) => /open journal systems|\bojs\b/i.test(g))) {
    return "OJS Journal";
  }

  if (host) {
    return host.replace(/^www\./, "");
  }
  return "Web Page";
}

function collectMetaTags(doc: DocumentLike): Map<string, string[]> {
  const map = new Map<string, string[]>();
  const metas = doc.querySelectorAll("meta");
  for (let i = 0; i < metas.length; i += 1) {
    const el = metas[i];
    const rawKey = el.getAttribute("name") ?? el.getAttribute("property");
    const content = nonEmpty(el.getAttribute("content"));
    if (!rawKey || !content) continue;
    const key = rawKey.trim().toLowerCase();
    const existing = map.get(key);
    if (existing) {
      existing.push(content);
    } else {
      map.set(key, [content]);
    }
  }
  return map;
}

function firstMeta(map: Map<string, string[]>, keys: string[]): string | undefined {
  for (const key of keys) {
    const vals = map.get(key.toLowerCase());
    if (vals && vals.length > 0) return vals[0];
  }
  return undefined;
}

function allMeta(map: Map<string, string[]>, keys: string[]): string[] {
  const out: string[] = [];
  for (const key of keys) {
    const vals = map.get(key.toLowerCase());
    if (vals) out.push(...vals);
  }
  return out;
}

function inferItemType(
  rawType: string | undefined,
  metaMap: Map<string, string[]>,
  arxivId: string | undefined,
  site: string,
): CslItemType {
  if (rawType) {
    const lower = rawType.toLowerCase();
    if (lower.includes("scholarlyarticle") || lower.includes("journal")) return "article-journal";
    if (lower.includes("conference") || lower.includes("proceedings")) return "paper-conference";
    if (lower.includes("chapter")) return "chapter";
    if (lower.includes("book")) return "book";
    if (lower.includes("thesis") || lower.includes("dissertation")) return "thesis";
    if (lower.includes("report") || lower.includes("techarticle")) return "report";
    if (lower.includes("dataset")) return "dataset";
    if (lower.includes("software")) return "software";
    if (lower.includes("preprint")) return "article";
    if (lower.includes("article")) return "article-journal";
  }

  if (firstMeta(metaMap, ["citation_conference_title"])) return "paper-conference";
  if (firstMeta(metaMap, ["citation_journal_title", "prism.publicationname"])) {
    return "article-journal";
  }
  if (firstMeta(metaMap, ["citation_dissertation_institution"])) return "thesis";
  if (firstMeta(metaMap, ["citation_technical_report_institution", "citation_technical_report_number"])) {
    return "report";
  }
  if (firstMeta(metaMap, ["citation_book_title"])) return "chapter";
  if (firstMeta(metaMap, ["citation_isbn", "prism.isbn"]) && !firstMeta(metaMap, ["citation_journal_title"])) {
    return "book";
  }
  if (arxivId || site === "arXiv") return "article";
  if (site === "PubMed" || site === "Nature" || site === "ScienceDirect" || site === "Garuda / SINTA" || site === "OJS Journal") {
    return "article-journal";
  }
  return "webpage";
}

interface JsonLdResult {
  type?: string;
  title?: string;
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
  abstract_text?: string;
  language?: string;
  url?: string;
}

const SCHOLARLY_LD_PRIORITY: Record<string, number> = {
  ScholarlyArticle: 100,
  MedicalScholarlyArticle: 98,
  TechArticle: 90,
  Report: 85,
  Book: 85,
  Chapter: 85,
  Thesis: 85,
  Dataset: 80,
  SoftwareSourceCode: 80,
  Article: 75,
  NewsArticle: 50,
  WebPage: 20,
};

function flattenJsonLd(input: unknown): Record<string, unknown>[] {
  const nodes: Record<string, unknown>[] = [];
  if (Array.isArray(input)) {
    for (const item of input) nodes.push(...flattenJsonLd(item));
    return nodes;
  }
  if (!input || typeof input !== "object") return nodes;
  const obj = input as Record<string, unknown>;
  if (Array.isArray(obj["@graph"])) {
    nodes.push(...flattenJsonLd(obj["@graph"]));
  } else {
    nodes.push(obj);
  }
  return nodes;
}

function ldTypeString(node: Record<string, unknown>): string | undefined {
  const raw = node["@type"];
  if (typeof raw === "string") return raw;
  if (Array.isArray(raw)) {
    const first = raw.find((v) => typeof v === "string");
    return typeof first === "string" ? first : undefined;
  }
  return undefined;
}

function ldAuthors(raw: unknown): Author[] {
  const list = Array.isArray(raw) ? raw : raw ? [raw] : [];
  const out: Author[] = [];
  for (const entry of list) {
    if (typeof entry === "string") {
      const a = normalizeAuthor(entry);
      if (a) out.push(a);
    } else if (entry && typeof entry === "object") {
      const obj = entry as Record<string, unknown>;
      const type = ldTypeString(obj);
      const given = typeof obj.givenName === "string" ? nonEmpty(obj.givenName) : undefined;
      const family = typeof obj.familyName === "string" ? nonEmpty(obj.familyName) : undefined;
      const name = typeof obj.name === "string" ? nonEmpty(obj.name) : undefined;
      if (family && given) {
        out.push({ given, family });
      } else if (type === "Organization" && name) {
        out.push({ literal: name });
      } else if (name) {
        const a = normalizeAuthor(name);
        if (a) out.push(a);
      }
    }
  }
  return out;
}

function ldExtractDoi(node: Record<string, unknown>): string | undefined {
  const candidates: unknown[] = [];
  if (node.doi) candidates.push(node.doi);
  if (node.identifier) {
    candidates.push(...(Array.isArray(node.identifier) ? node.identifier : [node.identifier]));
  }
  if (node.sameAs) {
    candidates.push(...(Array.isArray(node.sameAs) ? node.sameAs : [node.sameAs]));
  }
  for (const candidate of candidates) {
    if (typeof candidate === "string") {
      const doi = normalizeDoi(candidate);
      if (doi) return doi;
    } else if (candidate && typeof candidate === "object") {
      const obj = candidate as Record<string, unknown>;
      if (typeof obj.value === "string") {
        const doi = normalizeDoi(obj.value);
        if (doi) return doi;
      }
      if (typeof obj.url === "string") {
        const doi = normalizeDoi(obj.url);
        if (doi) return doi;
      }
    }
  }
  return undefined;
}

function extractFromJsonLd(doc: DocumentLike): JsonLdResult | undefined {
  const scripts = doc.querySelectorAll('script[type="application/ld+json"]');
  let bestNode: Record<string, unknown> | undefined;
  let bestScore = -1;

  for (let i = 0; i < scripts.length; i += 1) {
    const raw = scripts[i].textContent;
    if (!raw) continue;
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch {
      continue;
    }
    for (const node of flattenJsonLd(parsed)) {
      const t = ldTypeString(node);
      if (!t) continue;
      const score = SCHOLARLY_LD_PRIORITY[t] ?? (node.headline || node.name ? 10 : 0);
      if (score > bestScore && (node.headline || node.name)) {
        bestScore = score;
        bestNode = node;
      }
    }
  }

  if (!bestNode) return undefined;

  const isPartOf =
    bestNode.isPartOf && typeof bestNode.isPartOf === "object"
      ? (bestNode.isPartOf as Record<string, unknown>)
      : undefined;
  const publisherObj =
    bestNode.publisher && typeof bestNode.publisher === "object"
      ? (bestNode.publisher as Record<string, unknown>)
      : undefined;

  const pageStart =
    typeof bestNode.pageStart === "string" || typeof bestNode.pageStart === "number"
      ? String(bestNode.pageStart)
      : undefined;
  const pageEnd =
    typeof bestNode.pageEnd === "string" || typeof bestNode.pageEnd === "number"
      ? String(bestNode.pageEnd)
      : undefined;
  const pagination =
    typeof bestNode.pagination === "string"
      ? nonEmpty(bestNode.pagination)
      : pageStart && pageEnd
        ? `${pageStart}-${pageEnd}`
        : pageStart;

  const venue =
    (isPartOf && typeof isPartOf.name === "string" ? nonEmpty(isPartOf.name) : undefined) ??
    (typeof bestNode.publication === "string" ? nonEmpty(bestNode.publication) : undefined);

  const volume =
    (typeof bestNode.volumeNumber === "string" || typeof bestNode.volumeNumber === "number"
      ? String(bestNode.volumeNumber)
      : undefined) ??
    (isPartOf && (typeof isPartOf.volumeNumber === "string" || typeof isPartOf.volumeNumber === "number")
      ? String(isPartOf.volumeNumber)
      : undefined);

  const issue =
    typeof bestNode.issueNumber === "string" || typeof bestNode.issueNumber === "number"
      ? String(bestNode.issueNumber)
      : undefined;

  return {
    type: ldTypeString(bestNode),
    title:
      (typeof bestNode.headline === "string" ? nonEmpty(bestNode.headline) : undefined) ??
      (typeof bestNode.name === "string" ? nonEmpty(bestNode.name) : undefined),
    authors: ldAuthors(bestNode.author),
    year: extractYear(
      (typeof bestNode.datePublished === "string" ? bestNode.datePublished : undefined) ??
        (typeof bestNode.dateCreated === "string" ? bestNode.dateCreated : undefined),
    ),
    venue,
    volume: nonEmpty(volume),
    issue: nonEmpty(issue),
    pages: nonEmpty(pagination),
    publisher:
      publisherObj && typeof publisherObj.name === "string"
        ? nonEmpty(publisherObj.name)
        : typeof bestNode.publisher === "string"
          ? nonEmpty(bestNode.publisher)
          : undefined,
    doi: ldExtractDoi(bestNode),
    isbn: typeof bestNode.isbn === "string" ? nonEmpty(bestNode.isbn) : undefined,
    issn:
      typeof bestNode.issn === "string"
        ? nonEmpty(bestNode.issn)
        : isPartOf && typeof isPartOf.issn === "string"
          ? nonEmpty(isPartOf.issn)
          : undefined,
    abstract_text:
      (typeof bestNode.abstract === "string" ? nonEmpty(bestNode.abstract) : undefined) ??
      (typeof bestNode.description === "string" ? nonEmpty(bestNode.description) : undefined),
    language:
      typeof bestNode.inLanguage === "string" ? nonEmpty(bestNode.inLanguage) : undefined,
    url: typeof bestNode.url === "string" ? nonEmpty(bestNode.url) : undefined,
  };
}

function stripTitleSuffix(rawTitle: string): string {
  return rawTitle
    .replace(
      /\s*[-|–—]\s*(Nature|SpringerLink|Springer|IEEE Xplore|ScienceDirect|ACM Digital Library|PubMed|arXiv\.org|Google Scholar|Garuda|SINTA)\s*$/i,
      "",
    )
    .trim();
}

function parseScholarMetaLine(line: string): {
  authors: Author[];
  venue?: string;
  year?: number;
} {
  // Format: "A Vaswani, N Shazeer, N Parmar… - Advances in neural …, 2017 - proceedings.neurips.cc"
  const parts = line.split(/\s+[-–—]\s+/);
  const authorChunk = parts[0] ?? "";
  const authors = authorChunk
    .replace(/…/g, "")
    .split(",")
    .map((s) => s.trim())
    .filter((s) => s.length > 1 && !s.includes("..."))
    .map((s) => normalizeAuthor(s))
    .filter((a): a is Author => Boolean(a));

  const venueYearChunk = parts[1] ?? "";
  const year = extractYear(venueYearChunk);
  const venue = nonEmpty(
    venueYearChunk
      .replace(/,?\s*(?:18|19|20)\d{2}\s*$/, "")
      .replace(/…/g, "")
      .trim(),
  );

  return { authors, venue, year };
}

function parseDcIdentifiers(values: string[]): {
  doi?: string;
  isbn?: string;
  arxiv_id?: string;
  pmid?: string;
} {
  const out: { doi?: string; isbn?: string; arxiv_id?: string; pmid?: string } = {};
  for (const val of values) {
    if (!out.doi) {
      const doi = normalizeDoi(val);
      if (doi) {
        out.doi = doi;
        continue;
      }
      const embedded = val.match(DOI_REGEX);
      if (embedded) {
        out.doi = normalizeDoi(embedded[1]);
        continue;
      }
    }
    if (!out.arxiv_id && /arxiv/i.test(val)) {
      const m = val.match(ARXIV_ID_REGEX) ?? val.match(ARXIV_OLD_REGEX);
      if (m) {
        out.arxiv_id = normalizeArxivId(m[1]);
        continue;
      }
    }
    if (!out.pmid && /^pmid:\s*(\d+)/i.test(val)) {
      out.pmid = val.match(/^pmid:\s*(\d+)/i)![1];
      continue;
    }
    if (!out.isbn && /isbn/i.test(val)) {
      const m = val.match(ISBN_REGEX);
      if (m) {
        out.isbn = nonEmpty(m[1]);
      }
    }
  }
  return out;
}

function combinePages(
  direct: string | undefined,
  first: string | undefined,
  last: string | undefined,
): string | undefined {
  if (direct) return direct;
  if (first && last && first !== last) return `${first}-${last}`;
  return first ?? last;
}

/**
 * Pure, DOM-testable bibliographic metadata extractor supporting Highwire `citation_*`,
 * Dublin Core `DC.*`/`dcterms.*`, JSON-LD (`ScholarlyArticle` etc.), arXiv, PubMed,
 * Google Scholar, Garuda/SINTA/OJS, OpenGraph, and body DOI/arXiv regex fallbacks.
 */
export function extractMetadataFromDocument(doc: DocumentLike, url: string): ScrapedPaper {
  const metaMap = collectMetaTags(doc);
  const site = detectSite(url, metaMap);
  const detectedVia = new Set<string>();

  // 1. Highwire / Google Scholar citation_* tags
  const hwTitle = firstMeta(metaMap, ["citation_title"]);
  const hwAuthors = allMeta(metaMap, ["citation_author"])
    .map((a) => normalizeAuthor(a))
    .filter((a): a is Author => Boolean(a));
  const hwDate = firstMeta(metaMap, [
    "citation_publication_date",
    "citation_date",
    "citation_online_date",
    "citation_year",
  ]);
  const hwVenue = firstMeta(metaMap, [
    "citation_journal_title",
    "citation_conference_title",
    "citation_book_title",
  ]);
  const hwVolume = firstMeta(metaMap, ["citation_volume", "prism.volume"]);
  const hwIssue = firstMeta(metaMap, ["citation_issue", "prism.number"]);
  const hwPages = combinePages(
    firstMeta(metaMap, ["citation_pages"]),
    firstMeta(metaMap, ["citation_firstpage", "prism.startingpage"]),
    firstMeta(metaMap, ["citation_lastpage", "prism.endingpage"]),
  );
  const hwDoi = normalizeDoi(firstMeta(metaMap, ["citation_doi", "prism.doi"]));
  const hwIsbn = firstMeta(metaMap, ["citation_isbn", "prism.isbn"]);
  const hwIssn = firstMeta(metaMap, ["citation_issn", "prism.issn"]);
  const hwArxiv = normalizeArxivId(firstMeta(metaMap, ["citation_arxiv_id"]));
  const hwPmid = firstMeta(metaMap, ["citation_pmid", "uid"]);
  const hwAbstract = firstMeta(metaMap, ["citation_abstract"]);
  const hwPublisher = firstMeta(metaMap, ["citation_publisher"]);
  const hwLanguage = firstMeta(metaMap, ["citation_language"]);
  const hwPdfUrl = firstMeta(metaMap, ["citation_pdf_url"]);
  const hwUrl = firstMeta(metaMap, ["citation_public_url"]);

  if (hwTitle || hwDoi || hwAuthors.length > 0 || hwVenue) {
    detectedVia.add("citation_*");
  }

  // 2. Dublin Core / dcterms tags
  const dcTitle = firstMeta(metaMap, ["dc.title", "dcterms.title"]);
  const dcAuthorsRaw = allMeta(metaMap, ["dc.creator", "dcterms.creator"]);
  const dcAuthors = dcAuthorsRaw
    .map((a) => normalizeAuthor(a))
    .filter((a): a is Author => Boolean(a));
  const dcDate = firstMeta(metaMap, [
    "dc.date",
    "dcterms.issued",
    "dc.date.issued",
    "dc.date.created",
  ]);
  const dcVenue = firstMeta(metaMap, [
    "dc.source",
    "dcterms.ispartof",
    "prism.publicationname",
  ]);
  const dcIds = parseDcIdentifiers(
    allMeta(metaMap, ["dc.identifier", "dc.identifier.doi", "dcterms.identifier"]),
  );
  const dcAbstract = firstMeta(metaMap, ["dc.description", "dcterms.abstract"]);
  const dcPublisher = firstMeta(metaMap, ["dc.publisher", "dcterms.publisher"]);
  const dcLanguage = firstMeta(metaMap, ["dc.language", "dcterms.language"]);

  if (dcTitle || dcIds.doi || dcAuthors.length > 0) {
    detectedVia.add("DC.*");
  }

  // 3. JSON-LD
  const ld = extractFromJsonLd(doc);
  if (ld) {
    detectedVia.add("json-ld");
  }

  // 4. Site-specific DOM extractors
  let siteTitle: string | undefined;
  let siteAuthors: Author[] = [];
  let siteYear: number | undefined;
  let siteVenue: string | undefined;
  let siteDoi: string | undefined;
  let siteArxiv: string | undefined;
  let sitePmid: string | undefined;
  let siteAbstract: string | undefined;
  let sitePdfUrl: string | undefined;
  let siteUrl: string | undefined;

  if (site === "arXiv") {
    siteArxiv = normalizeArxivId(url);
    const titleEl = doc.querySelector("h1.title");
    if (titleEl?.textContent) {
      siteTitle = nonEmpty(titleEl.textContent.replace(/^\s*Title:\s*/i, ""));
    }
    const authorEls = doc.querySelectorAll(".authors a");
    for (let i = 0; i < authorEls.length; i += 1) {
      const a = normalizeAuthor(authorEls[i].textContent);
      if (a) siteAuthors.push(a);
    }
    const absEl = doc.querySelector("blockquote.abstract");
    if (absEl?.textContent) {
      siteAbstract = nonEmpty(absEl.textContent.replace(/^\s*Abstract:\s*/i, ""));
    }
    const dateLine = doc.querySelector(".dateline")?.textContent;
    siteYear = extractYear(dateLine);
    const doiEl = doc.querySelector("td.doi a");
    siteDoi = normalizeDoi(doiEl?.textContent ?? doiEl?.getAttribute("href"));
    if (siteArxiv) {
      sitePdfUrl = `https://arxiv.org/pdf/${siteArxiv}.pdf`;
    }
    if (siteTitle || siteArxiv) detectedVia.add("arxiv");
  } else if (site === "PubMed") {
    const pmidMatch = url.match(PMID_URL_REGEX);
    if (pmidMatch) sitePmid = pmidMatch[1];
    siteTitle = nonEmpty(doc.querySelector("h1.heading-title")?.textContent);
    const authorEls = doc.querySelectorAll(".authors-list .full-name");
    for (let i = 0; i < authorEls.length; i += 1) {
      const a = normalizeAuthor(authorEls[i].textContent);
      if (a) siteAuthors.push(a);
    }
    siteVenue = nonEmpty(doc.querySelector("#full-view-journal-trigger")?.textContent);
    siteYear = extractYear(doc.querySelector(".cit")?.textContent);
    const idLinks = doc.querySelectorAll(".id-link");
    for (let i = 0; i < idLinks.length; i += 1) {
      const candidate = normalizeDoi(
        idLinks[i].textContent ?? idLinks[i].getAttribute("href"),
      );
      if (candidate) {
        siteDoi = candidate;
        break;
      }
    }
    siteAbstract = nonEmpty(doc.querySelector(".abstract-content")?.textContent);
    if (siteTitle || sitePmid) detectedVia.add("pubmed");
  } else if (site === "Google Scholar") {
    const card = doc.querySelector(".gs_ri");
    if (card) {
      const titleLinkEl = doc.querySelector(".gs_ri .gs_rt a") ?? doc.querySelector(".gs_ri .gs_rt");
      if (titleLinkEl?.textContent) {
        siteTitle = nonEmpty(
          titleLinkEl.textContent.replace(/^\[(?:PDF|BOOK|HTML|CITATION|DOC)\]\s*/gi, ""),
        );
      }
      const href = doc.querySelector(".gs_ri .gs_rt a")?.getAttribute("href");
      if (href) siteUrl = nonEmpty(href);

      const metaLine = doc.querySelector(".gs_ri .gs_a")?.textContent;
      if (metaLine) {
        const parsed = parseScholarMetaLine(metaLine);
        siteAuthors = parsed.authors;
        siteVenue = parsed.venue;
        siteYear = parsed.year;
      }
      siteAbstract = nonEmpty(doc.querySelector(".gs_ri .gs_rs")?.textContent);
      if (siteTitle) detectedVia.add("google-scholar");
    }
  }

  // 5. OpenGraph / generic HTML fallback
  const ogTitle = firstMeta(metaMap, ["og:title", "twitter:title"]);
  const ogDesc = firstMeta(metaMap, ["og:description", "twitter:description", "description"]);
  const ogSite = firstMeta(metaMap, ["og:site_name"]);
  const docTitle = nonEmpty(doc.title ? stripTitleSuffix(doc.title) : undefined);

  // 6. Body regex fallback for DOI / arXiv ID
  const bodySnippet = (doc.body?.textContent ?? "").slice(0, 50_000);
  let bodyDoi: string | undefined;
  let bodyArxiv: string | undefined;
  if (!hwDoi && !dcIds.doi && !ld?.doi && !siteDoi && bodySnippet) {
    const doiMatch = bodySnippet.match(DOI_REGEX);
    if (doiMatch) {
      bodyDoi = normalizeDoi(doiMatch[1]);
      if (bodyDoi) detectedVia.add("doi-regex");
    }
  }
  if (!hwArxiv && !dcIds.arxiv_id && !siteArxiv && bodySnippet) {
    const arxMatch = bodySnippet.match(/\barXiv:\s*(\d{4}\.\d{4,5}(?:v\d+)?)\b/i);
    if (arxMatch) {
      bodyArxiv = normalizeArxivId(arxMatch[1]);
      if (bodyArxiv) detectedVia.add("arxiv-regex");
    }
  }

  const title =
    hwTitle ?? siteTitle ?? ld?.title ?? dcTitle ?? ogTitle ?? docTitle ?? "Untitled Paper";

  if (!hwTitle && !siteTitle && !ld?.title && !dcTitle && (ogTitle || docTitle)) {
    detectedVia.add("opengraph/title");
  }

  const authors = dedupeAuthors(
    hwAuthors.length > 0
      ? hwAuthors
      : siteAuthors.length > 0
        ? siteAuthors
        : ld?.authors.length
          ? ld.authors
          : dcAuthors,
  );

  const year = extractYear(hwDate) ?? ld?.year ?? extractYear(dcDate) ?? siteYear;
  const venue = hwVenue ?? ld?.venue ?? siteVenue ?? dcVenue ?? (site === "Web Page" ? ogSite : undefined);
  const doi = hwDoi ?? ld?.doi ?? siteDoi ?? dcIds.doi ?? bodyDoi;
  const arxiv_id = hwArxiv ?? siteArxiv ?? dcIds.arxiv_id ?? bodyArxiv;
  const pmid = hwPmid ?? sitePmid ?? dcIds.pmid;
  const isbn = hwIsbn ?? ld?.isbn ?? dcIds.isbn;
  const issn = hwIssn ?? ld?.issn;
  const volume = hwVolume ?? ld?.volume;
  const issue = hwIssue ?? ld?.issue;
  const pages = hwPages ?? ld?.pages;
  const publisher = hwPublisher ?? ld?.publisher ?? dcPublisher;
  const language = hwLanguage ?? ld?.language ?? dcLanguage;
  const abstract_text = hwAbstract ?? siteAbstract ?? ld?.abstract_text ?? dcAbstract ?? ogDesc;
  const pdf_url = hwPdfUrl ?? sitePdfUrl;
  const finalUrl = hwUrl ?? siteUrl ?? ld?.url ?? nonEmpty(url);

  const item_type = inferItemType(ld?.type, metaMap, arxiv_id, site);

  return {
    item_type,
    title,
    authors,
    year,
    venue,
    volume,
    issue,
    pages,
    publisher,
    doi,
    isbn,
    issn,
    arxiv_id,
    pmid,
    url: finalUrl,
    pdf_url,
    language,
    abstract_text,
    source_site: site,
    detected_via: Array.from(detectedVia),
  };
}
