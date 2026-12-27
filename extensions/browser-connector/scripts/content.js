"use strict";
(() => {
  // src/browser-ext.ts
  function getRawGlobal() {
    return globalThis;
  }
  function getExtApi() {
    const g = getRawGlobal();
    if (g.browser && g.browser.runtime) {
      return g.browser;
    }
    const c = g.chrome;
    if (!c || !c.runtime) {
      throw new Error("Browser extension API is unavailable in this context.");
    }
    const checkErr = (reject) => {
      const msg = c.runtime.lastError?.message;
      if (msg) {
        reject(new Error(msg));
        return true;
      }
      return false;
    };
    return {
      storage: {
        local: {
          get: (keys) => new Promise((resolve, reject) => {
            c.storage.local.get(keys ?? null, (items) => {
              if (!checkErr(reject)) resolve(items ?? {});
            });
          }),
          set: (items) => new Promise((resolve, reject) => {
            c.storage.local.set(items, () => {
              if (!checkErr(reject)) resolve();
            });
          })
        },
        sync: c.storage.sync ? {
          get: (keys) => new Promise((resolve, reject) => {
            c.storage.sync.get(keys ?? null, (items) => {
              if (!checkErr(reject)) resolve(items ?? {});
            });
          }),
          set: (items) => new Promise((resolve, reject) => {
            c.storage.sync.set(items, () => {
              if (!checkErr(reject)) resolve();
            });
          })
        } : void 0
      },
      runtime: {
        get lastError() {
          return c.runtime.lastError;
        },
        sendMessage: (message) => new Promise((resolve, reject) => {
          c.runtime.sendMessage(message, (response) => {
            if (!checkErr(reject)) resolve(response);
          });
        }),
        onMessage: c.runtime.onMessage
      },
      tabs: {
        query: (queryInfo) => new Promise((resolve, reject) => {
          c.tabs.query(queryInfo, (tabs) => {
            if (!checkErr(reject)) resolve(tabs ?? []);
          });
        }),
        sendMessage: (tabId, message) => new Promise((resolve, reject) => {
          c.tabs.sendMessage(tabId, message, (response) => {
            if (!checkErr(reject)) resolve(response);
          });
        })
      },
      scripting: c.scripting
    };
  }

  // src/scraper.ts
  var DOI_REGEX = /\b(10\.\d{4,9}\/[^\s"'<>\]),;]+)/i;
  var ARXIV_ID_REGEX = /\b(?:arXiv:\s*)?(\d{4}\.\d{4,5}(?:v\d+)?)\b/i;
  var ARXIV_OLD_REGEX = /\b(?:arXiv:\s*)?([a-z-]+(?:\.[A-Z]{2})?\/\d{7}(?:v\d+)?)\b/i;
  var YEAR_REGEX = /\b((?:18|19|20)\d{2})\b/;
  var PMID_URL_REGEX = /pubmed\.ncbi\.nlm\.nih\.gov\/(\d{5,10})/i;
  var ISBN_REGEX = /(?:isbn(?:-1[03])?:?\s*)?((?:97[89][-\s]?)?\d{1,5}[-\s]?\d{1,7}[-\s]?\d{1,7}[-\s]?[\dX])/i;
  function cleanWhitespace(raw) {
    if (!raw) return "";
    return raw.replace(/\s+/g, " ").trim();
  }
  function nonEmpty(raw) {
    const cleaned = cleanWhitespace(raw);
    return cleaned.length > 0 ? cleaned : void 0;
  }
  function normalizeDoi(raw) {
    if (!raw) return void 0;
    let value = cleanWhitespace(raw);
    value = value.replace(/^https?:\/\/(?:dx\.)?doi\.org\//i, "");
    value = value.replace(/^doi:\s*/i, "");
    value = value.replace(/^info:doi\//i, "");
    value = value.replace(/[.,;)\]>]+$/, "");
    value = value.trim();
    const match = value.match(/^(10\.\d{4,9}\/\S+)$/i);
    return match ? match[1] : void 0;
  }
  function normalizeArxivId(raw) {
    if (!raw) return void 0;
    let value = cleanWhitespace(raw);
    value = value.replace(/^https?:\/\/(?:www\.)?arxiv\.org\/(?:abs|pdf|html)\//i, "");
    value = value.replace(/\.pdf$/i, "");
    value = value.replace(/^arXiv:\s*/i, "");
    const modern = value.match(/^(\d{4}\.\d{4,5}(?:v\d+)?)$/i);
    if (modern) return modern[1];
    const old = value.match(/^([a-z-]+(?:\.[A-Z]{2})?\/\d{7}(?:v\d+)?)$/i);
    if (old) return old[1];
    return void 0;
  }
  function extractYear(raw) {
    if (!raw) return void 0;
    const match = raw.match(YEAR_REGEX);
    if (!match) return void 0;
    const year = Number.parseInt(match[1], 10);
    const maxYear = (/* @__PURE__ */ new Date()).getUTCFullYear() + 2;
    if (year >= 1800 && year <= maxYear) return year;
    return void 0;
  }
  function normalizeAuthor(raw) {
    const cleaned = cleanWhitespace(raw).replace(/\s*\(\s*ORCID[^)]*\)/gi, "");
    if (!cleaned) return void 0;
    if (cleaned.includes(",")) {
      const [familyPart, ...rest] = cleaned.split(",");
      const family2 = nonEmpty(familyPart);
      const given2 = nonEmpty(rest.join(" "));
      if (family2 && given2) {
        return { given: given2, family: family2 };
      }
      if (family2) {
        return { family: family2 };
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
  function dedupeAuthors(authors) {
    const seen = /* @__PURE__ */ new Set();
    const out = [];
    for (const author of authors) {
      const key = [
        (author.literal ?? "").toLowerCase(),
        (author.family ?? "").toLowerCase(),
        (author.given ?? "").toLowerCase()
      ].join("|");
      if (key === "||" || seen.has(key)) continue;
      seen.add(key);
      out.push(author);
    }
    return out;
  }
  function detectSite(url, metaMap) {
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
  function collectMetaTags(doc) {
    const map = /* @__PURE__ */ new Map();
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
  function firstMeta(map, keys) {
    for (const key of keys) {
      const vals = map.get(key.toLowerCase());
      if (vals && vals.length > 0) return vals[0];
    }
    return void 0;
  }
  function allMeta(map, keys) {
    const out = [];
    for (const key of keys) {
      const vals = map.get(key.toLowerCase());
      if (vals) out.push(...vals);
    }
    return out;
  }
  function inferItemType(rawType, metaMap, arxivId, site) {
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
  var SCHOLARLY_LD_PRIORITY = {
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
    WebPage: 20
  };
  function flattenJsonLd(input) {
    const nodes = [];
    if (Array.isArray(input)) {
      for (const item of input) nodes.push(...flattenJsonLd(item));
      return nodes;
    }
    if (!input || typeof input !== "object") return nodes;
    const obj = input;
    if (Array.isArray(obj["@graph"])) {
      nodes.push(...flattenJsonLd(obj["@graph"]));
    } else {
      nodes.push(obj);
    }
    return nodes;
  }
  function ldTypeString(node) {
    const raw = node["@type"];
    if (typeof raw === "string") return raw;
    if (Array.isArray(raw)) {
      const first = raw.find((v) => typeof v === "string");
      return typeof first === "string" ? first : void 0;
    }
    return void 0;
  }
  function ldAuthors(raw) {
    const list = Array.isArray(raw) ? raw : raw ? [raw] : [];
    const out = [];
    for (const entry of list) {
      if (typeof entry === "string") {
        const a = normalizeAuthor(entry);
        if (a) out.push(a);
      } else if (entry && typeof entry === "object") {
        const obj = entry;
        const type = ldTypeString(obj);
        const given = typeof obj.givenName === "string" ? nonEmpty(obj.givenName) : void 0;
        const family = typeof obj.familyName === "string" ? nonEmpty(obj.familyName) : void 0;
        const name = typeof obj.name === "string" ? nonEmpty(obj.name) : void 0;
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
  function ldExtractDoi(node) {
    const candidates = [];
    if (node.doi) candidates.push(node.doi);
    if (node.identifier) {
      candidates.push(...Array.isArray(node.identifier) ? node.identifier : [node.identifier]);
    }
    if (node.sameAs) {
      candidates.push(...Array.isArray(node.sameAs) ? node.sameAs : [node.sameAs]);
    }
    for (const candidate of candidates) {
      if (typeof candidate === "string") {
        const doi = normalizeDoi(candidate);
        if (doi) return doi;
      } else if (candidate && typeof candidate === "object") {
        const obj = candidate;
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
    return void 0;
  }
  function extractFromJsonLd(doc) {
    const scripts = doc.querySelectorAll('script[type="application/ld+json"]');
    let bestNode;
    let bestScore = -1;
    for (let i = 0; i < scripts.length; i += 1) {
      const raw = scripts[i].textContent;
      if (!raw) continue;
      let parsed;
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
    if (!bestNode) return void 0;
    const isPartOf = bestNode.isPartOf && typeof bestNode.isPartOf === "object" ? bestNode.isPartOf : void 0;
    const publisherObj = bestNode.publisher && typeof bestNode.publisher === "object" ? bestNode.publisher : void 0;
    const pageStart = typeof bestNode.pageStart === "string" || typeof bestNode.pageStart === "number" ? String(bestNode.pageStart) : void 0;
    const pageEnd = typeof bestNode.pageEnd === "string" || typeof bestNode.pageEnd === "number" ? String(bestNode.pageEnd) : void 0;
    const pagination = typeof bestNode.pagination === "string" ? nonEmpty(bestNode.pagination) : pageStart && pageEnd ? `${pageStart}-${pageEnd}` : pageStart;
    const venue = (isPartOf && typeof isPartOf.name === "string" ? nonEmpty(isPartOf.name) : void 0) ?? (typeof bestNode.publication === "string" ? nonEmpty(bestNode.publication) : void 0);
    const volume = (typeof bestNode.volumeNumber === "string" || typeof bestNode.volumeNumber === "number" ? String(bestNode.volumeNumber) : void 0) ?? (isPartOf && (typeof isPartOf.volumeNumber === "string" || typeof isPartOf.volumeNumber === "number") ? String(isPartOf.volumeNumber) : void 0);
    const issue = typeof bestNode.issueNumber === "string" || typeof bestNode.issueNumber === "number" ? String(bestNode.issueNumber) : void 0;
    return {
      type: ldTypeString(bestNode),
      title: (typeof bestNode.headline === "string" ? nonEmpty(bestNode.headline) : void 0) ?? (typeof bestNode.name === "string" ? nonEmpty(bestNode.name) : void 0),
      authors: ldAuthors(bestNode.author),
      year: extractYear(
        (typeof bestNode.datePublished === "string" ? bestNode.datePublished : void 0) ?? (typeof bestNode.dateCreated === "string" ? bestNode.dateCreated : void 0)
      ),
      venue,
      volume: nonEmpty(volume),
      issue: nonEmpty(issue),
      pages: nonEmpty(pagination),
      publisher: publisherObj && typeof publisherObj.name === "string" ? nonEmpty(publisherObj.name) : typeof bestNode.publisher === "string" ? nonEmpty(bestNode.publisher) : void 0,
      doi: ldExtractDoi(bestNode),
      isbn: typeof bestNode.isbn === "string" ? nonEmpty(bestNode.isbn) : void 0,
      issn: typeof bestNode.issn === "string" ? nonEmpty(bestNode.issn) : isPartOf && typeof isPartOf.issn === "string" ? nonEmpty(isPartOf.issn) : void 0,
      abstract_text: (typeof bestNode.abstract === "string" ? nonEmpty(bestNode.abstract) : void 0) ?? (typeof bestNode.description === "string" ? nonEmpty(bestNode.description) : void 0),
      language: typeof bestNode.inLanguage === "string" ? nonEmpty(bestNode.inLanguage) : void 0,
      url: typeof bestNode.url === "string" ? nonEmpty(bestNode.url) : void 0
    };
  }
  function stripTitleSuffix(rawTitle) {
    return rawTitle.replace(
      /\s*[-|–—]\s*(Nature|SpringerLink|Springer|IEEE Xplore|ScienceDirect|ACM Digital Library|PubMed|arXiv\.org|Google Scholar|Garuda|SINTA)\s*$/i,
      ""
    ).trim();
  }
  function parseScholarMetaLine(line) {
    const parts = line.split(/\s+[-–—]\s+/);
    const authorChunk = parts[0] ?? "";
    const authors = authorChunk.replace(/…/g, "").split(",").map((s) => s.trim()).filter((s) => s.length > 1 && !s.includes("...")).map((s) => normalizeAuthor(s)).filter((a) => Boolean(a));
    const venueYearChunk = parts[1] ?? "";
    const year = extractYear(venueYearChunk);
    const venue = nonEmpty(
      venueYearChunk.replace(/,?\s*(?:18|19|20)\d{2}\s*$/, "").replace(/…/g, "").trim()
    );
    return { authors, venue, year };
  }
  function parseDcIdentifiers(values) {
    const out = {};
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
        out.pmid = val.match(/^pmid:\s*(\d+)/i)[1];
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
  function combinePages(direct, first, last) {
    if (direct) return direct;
    if (first && last && first !== last) return `${first}-${last}`;
    return first ?? last;
  }
  function extractMetadataFromDocument(doc, url) {
    const metaMap = collectMetaTags(doc);
    const site = detectSite(url, metaMap);
    const detectedVia = /* @__PURE__ */ new Set();
    const hwTitle = firstMeta(metaMap, ["citation_title"]);
    const hwAuthors = allMeta(metaMap, ["citation_author"]).map((a) => normalizeAuthor(a)).filter((a) => Boolean(a));
    const hwDate = firstMeta(metaMap, [
      "citation_publication_date",
      "citation_date",
      "citation_online_date",
      "citation_year"
    ]);
    const hwVenue = firstMeta(metaMap, [
      "citation_journal_title",
      "citation_conference_title",
      "citation_book_title"
    ]);
    const hwVolume = firstMeta(metaMap, ["citation_volume", "prism.volume"]);
    const hwIssue = firstMeta(metaMap, ["citation_issue", "prism.number"]);
    const hwPages = combinePages(
      firstMeta(metaMap, ["citation_pages"]),
      firstMeta(metaMap, ["citation_firstpage", "prism.startingpage"]),
      firstMeta(metaMap, ["citation_lastpage", "prism.endingpage"])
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
    const dcTitle = firstMeta(metaMap, ["dc.title", "dcterms.title"]);
    const dcAuthorsRaw = allMeta(metaMap, ["dc.creator", "dcterms.creator"]);
    const dcAuthors = dcAuthorsRaw.map((a) => normalizeAuthor(a)).filter((a) => Boolean(a));
    const dcDate = firstMeta(metaMap, [
      "dc.date",
      "dcterms.issued",
      "dc.date.issued",
      "dc.date.created"
    ]);
    const dcVenue = firstMeta(metaMap, [
      "dc.source",
      "dcterms.ispartof",
      "prism.publicationname"
    ]);
    const dcIds = parseDcIdentifiers(
      allMeta(metaMap, ["dc.identifier", "dc.identifier.doi", "dcterms.identifier"])
    );
    const dcAbstract = firstMeta(metaMap, ["dc.description", "dcterms.abstract"]);
    const dcPublisher = firstMeta(metaMap, ["dc.publisher", "dcterms.publisher"]);
    const dcLanguage = firstMeta(metaMap, ["dc.language", "dcterms.language"]);
    if (dcTitle || dcIds.doi || dcAuthors.length > 0) {
      detectedVia.add("DC.*");
    }
    const ld = extractFromJsonLd(doc);
    if (ld) {
      detectedVia.add("json-ld");
    }
    let siteTitle;
    let siteAuthors = [];
    let siteYear;
    let siteVenue;
    let siteDoi;
    let siteArxiv;
    let sitePmid;
    let siteAbstract;
    let sitePdfUrl;
    let siteUrl;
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
          idLinks[i].textContent ?? idLinks[i].getAttribute("href")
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
            titleLinkEl.textContent.replace(/^\[(?:PDF|BOOK|HTML|CITATION|DOC)\]\s*/gi, "")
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
    const ogTitle = firstMeta(metaMap, ["og:title", "twitter:title"]);
    const ogDesc = firstMeta(metaMap, ["og:description", "twitter:description", "description"]);
    const ogSite = firstMeta(metaMap, ["og:site_name"]);
    const docTitle = nonEmpty(doc.title ? stripTitleSuffix(doc.title) : void 0);
    const bodySnippet = (doc.body?.textContent ?? "").slice(0, 5e4);
    let bodyDoi;
    let bodyArxiv;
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
    const title = hwTitle ?? siteTitle ?? ld?.title ?? dcTitle ?? ogTitle ?? docTitle ?? "Untitled Paper";
    if (!hwTitle && !siteTitle && !ld?.title && !dcTitle && (ogTitle || docTitle)) {
      detectedVia.add("opengraph/title");
    }
    const authors = dedupeAuthors(
      hwAuthors.length > 0 ? hwAuthors : siteAuthors.length > 0 ? siteAuthors : ld?.authors.length ? ld.authors : dcAuthors
    );
    const year = extractYear(hwDate) ?? ld?.year ?? extractYear(dcDate) ?? siteYear;
    const venue = hwVenue ?? ld?.venue ?? siteVenue ?? dcVenue ?? (site === "Web Page" ? ogSite : void 0);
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
      detected_via: Array.from(detectedVia)
    };
  }

  // src/content.ts
  var GLOBAL_FLAG = "__sitasiaConnectorListenerRegistered";
  var win = globalThis;
  if (!win[GLOBAL_FLAG]) {
    win[GLOBAL_FLAG] = true;
    const ext = getExtApi();
    ext.runtime.onMessage.addListener((message, _sender, sendResponse) => {
      const req = message;
      if (req?.type !== "EXTRACT_METADATA") {
        return false;
      }
      const paper = extractMetadataFromDocument(document, window.location.href);
      sendResponse({ ok: true, paper });
      return false;
    });
  }
})();
