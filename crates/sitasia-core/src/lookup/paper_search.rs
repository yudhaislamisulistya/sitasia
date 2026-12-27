//! Multi-source scholarly paper discovery (OpenAlex, Semantic Scholar, Crossref, arXiv).

use std::collections::HashMap;

use quick_xml::events::Event;
use quick_xml::Reader;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::lookup::crossref::parse_crossref_json;
use crate::models::{normalize_doi, normalize_title, Author, ItemType};

/// Query parameters for multi-source paper discovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperSearchQuery {
    pub query: String,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub year_from: Option<i32>,
    #[serde(default)]
    pub year_to: Option<i32>,
    #[serde(default)]
    pub oa_only: bool,
    #[serde(default = "default_search_page")]
    pub page: usize,
    #[serde(default = "default_search_limit")]
    pub limit: usize,
    #[serde(default)]
    pub refresh: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s2_api_key: Option<String>,
}

fn default_search_page() -> usize {
    1
}

fn default_search_limit() -> usize {
    10
}

/// Paginated results returned by a single scholarly provider.
#[derive(Debug, Clone)]
pub struct SourcePageResult {
    pub items: Vec<PaperSearchResult>,
    pub total: Option<u64>,
    pub has_more: bool,
}

/// Outcome of a Semantic Scholar search request, separating HTTP 429 rate limiting from hard errors.
#[derive(Debug, Clone)]
pub enum SemanticScholarOutcome {
    Ok(SourcePageResult),
    RateLimited { retry_after_secs: u64 },
}

/// Normalized search result item merged across scholarly APIs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperSearchResult {
    pub id: String,
    pub item_type: ItemType,
    pub title: String,
    pub authors: Vec<Author>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub venue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arxiv_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abstract_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub citation_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_pdf_url: Option<String>,
    pub sources: Vec<String>,
}

/// Aggregated response from multi-source paper discovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperSearchResponse {
    pub query: String,
    pub results: Vec<PaperSearchResult>,
    pub sources_queried: Vec<String>,
    pub warnings: Vec<String>,
    pub cached: bool,
    #[serde(default = "default_search_page")]
    pub page: usize,
    #[serde(default = "default_search_limit")]
    pub per_page: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_estimate: Option<u64>,
    #[serde(default)]
    pub has_more: bool,
}

fn clean_opt_string(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Reconstruct abstract plain text from OpenAlex's `abstract_inverted_index`.
pub fn reconstruct_openalex_abstract(val: Option<&Value>) -> Option<String> {
    let obj = val?.as_object()?;
    let mut positions: Vec<(usize, &str)> = Vec::new();
    for (word, idxs) in obj {
        if let Some(arr) = idxs.as_array() {
            for pos in arr {
                if let Some(i) = pos.as_u64() {
                    positions.push((i as usize, word.as_str()));
                }
            }
        }
    }
    if positions.is_empty() {
        return None;
    }
    positions.sort_unstable_by_key(|(i, _)| *i);
    let text = positions
        .into_iter()
        .map(|(_, w)| w)
        .collect::<Vec<_>>()
        .join(" ");
    (!text.trim().is_empty()).then_some(text)
}

fn map_openalex_type(raw: Option<&str>) -> ItemType {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "article" | "journal-article" => ItemType::ArticleJournal,
        "proceedings-article" => ItemType::PaperConference,
        "book" => ItemType::Book,
        "book-chapter" => ItemType::Chapter,
        "dissertation" => ItemType::Thesis,
        "report" => ItemType::Report,
        "preprint" => ItemType::Article,
        "dataset" => ItemType::Dataset,
        _ => ItemType::ArticleJournal,
    }
}

/// Parse an OpenAlex `/works` search JSON response.
pub fn parse_openalex_search_json(body: &str) -> CoreResult<Vec<PaperSearchResult>> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| CoreError::Lookup(format!("OpenAlex JSON: {e}")))?;
    let Some(items) = root.get("results").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::with_capacity(items.len());
    for w in items {
        let Some(title) = clean_opt_string(w.get("title")) else {
            continue;
        };
        let doi = clean_opt_string(w.get("doi"))
            .map(|d| normalize_doi(&d))
            .filter(|d| !d.is_empty());
        let id = clean_opt_string(w.get("id"))
            .or_else(|| doi.clone())
            .unwrap_or_else(|| normalize_title(&title));
        let authors = w
            .get("authorships")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        let name = a
                            .get("author")
                            .and_then(|au| au.get("display_name"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())?;
                        Some(Author::from_full_name(name))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let year = w
            .get("publication_year")
            .and_then(Value::as_i64)
            .map(|y| y as i32);
        let venue = w
            .get("primary_location")
            .and_then(|l| l.get("source"))
            .and_then(|s| s.get("display_name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let publisher = w
            .get("primary_location")
            .and_then(|l| l.get("source"))
            .and_then(|s| s.get("host_organization_name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let oa_pdf_url = w
            .get("open_access")
            .and_then(|oa| oa.get("oa_url"))
            .and_then(Value::as_str)
            .or_else(|| {
                w.get("primary_location")
                    .and_then(|l| l.get("pdf_url"))
                    .and_then(Value::as_str)
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let url = doi
            .as_ref()
            .map(|d| format!("https://doi.org/{d}"))
            .or_else(|| {
                w.get("primary_location")
                    .and_then(|l| l.get("landing_page_url"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .or_else(|| clean_opt_string(w.get("id")));
        let citation_count = w.get("cited_by_count").and_then(Value::as_u64);
        let abstract_text = reconstruct_openalex_abstract(w.get("abstract_inverted_index"));

        out.push(PaperSearchResult {
            id,
            item_type: map_openalex_type(w.get("type").and_then(Value::as_str)),
            title,
            authors,
            year,
            venue,
            publisher,
            doi,
            arxiv_id: None,
            url,
            abstract_text,
            citation_count,
            oa_pdf_url,
            sources: vec!["openalex".to_string()],
        });
    }

    Ok(out)
}

/// Parse a Semantic Scholar Graph API `/paper/search` JSON response.
pub fn parse_semantic_scholar_search_json(body: &str) -> CoreResult<Vec<PaperSearchResult>> {
    let root: Value = serde_json::from_str(body)
        .map_err(|e| CoreError::Lookup(format!("Semantic Scholar JSON: {e}")))?;
    let Some(items) = root.get("data").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::with_capacity(items.len());
    for p in items {
        let Some(title) = clean_opt_string(p.get("title")) else {
            continue;
        };
        let ext = p.get("externalIds");
        let doi = ext
            .and_then(|e| e.get("DOI"))
            .and_then(Value::as_str)
            .map(normalize_doi)
            .filter(|d| !d.is_empty());
        let arxiv_id = ext
            .and_then(|e| e.get("ArXiv"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let id = clean_opt_string(p.get("paperId"))
            .or_else(|| doi.clone())
            .unwrap_or_else(|| normalize_title(&title));
        let authors = p
            .get("authors")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        let name = a
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())?;
                        Some(Author::from_full_name(name))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let year = p.get("year").and_then(Value::as_i64).map(|y| y as i32);
        let venue = clean_opt_string(p.get("venue"));
        let abstract_text = clean_opt_string(p.get("abstract"));
        let citation_count = p.get("citationCount").and_then(Value::as_u64);
        let oa_pdf_url = p
            .get("openAccessPdf")
            .and_then(|oa| oa.get("url"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let url = clean_opt_string(p.get("url"))
            .or_else(|| doi.as_ref().map(|d| format!("https://doi.org/{d}")));

        out.push(PaperSearchResult {
            id,
            item_type: ItemType::ArticleJournal,
            title,
            authors,
            year,
            venue,
            publisher: None,
            doi,
            arxiv_id,
            url,
            abstract_text,
            citation_count,
            oa_pdf_url,
            sources: vec!["semantic_scholar".to_string()],
        });
    }

    Ok(out)
}

/// Parse a Crossref `/works?query=...` search JSON response.
pub fn parse_crossref_works_search_json(body: &str) -> CoreResult<Vec<PaperSearchResult>> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| CoreError::Lookup(format!("Crossref JSON: {e}")))?;
    let Some(items) = root
        .get("message")
        .and_then(|m| m.get("items"))
        .and_then(Value::as_array)
    else {
        return Ok(Vec::new());
    };

    let mut out = Vec::with_capacity(items.len());
    for entry in items {
        let wrapped = serde_json::json!({ "message": entry });
        let Ok(draft) = parse_crossref_json(&wrapped.to_string()) else {
            continue;
        };
        let citation_count = entry.get("is-referenced-by-count").and_then(Value::as_u64);
        let id = draft
            .doi
            .clone()
            .unwrap_or_else(|| normalize_title(&draft.title));
        out.push(PaperSearchResult {
            id,
            item_type: draft.item_type,
            title: draft.title,
            authors: draft.authors,
            year: draft.year,
            venue: draft.venue,
            publisher: draft.publisher,
            doi: draft.doi,
            arxiv_id: None,
            url: draft.url,
            abstract_text: draft.abstract_text,
            citation_count,
            oa_pdf_url: None,
            sources: vec!["crossref".to_string()],
        });
    }
    Ok(out)
}

/// Parse multiple `<entry>` records from an arXiv Atom search XML response.
pub fn parse_arxiv_search_atom(xml: &str) -> CoreResult<Vec<PaperSearchResult>> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut results = Vec::new();

    let mut in_entry = false;
    let mut in_author = false;
    let mut tag = String::new();
    let mut title = String::new();
    let mut summary = String::new();
    let mut published = String::new();
    let mut id_url = String::new();
    let mut doi: Option<String> = None;
    let mut authors: Vec<Author> = Vec::new();
    let mut cur_author = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if name == "entry" {
                    in_entry = true;
                    in_author = false;
                    title.clear();
                    summary.clear();
                    published.clear();
                    id_url.clear();
                    doi = None;
                    authors.clear();
                } else if in_entry && name == "author" {
                    in_author = true;
                    cur_author.clear();
                }
                tag = name;
            }
            Ok(Event::Text(e)) => {
                if !in_entry {
                    continue;
                }
                let text = e
                    .unescape()
                    .map_err(|err| CoreError::Lookup(format!("arXiv XML text: {err}")))?;
                match (in_author, tag.as_str()) {
                    (true, "name") => cur_author.push_str(&text),
                    (false, "title") => {
                        if !title.is_empty() {
                            title.push(' ');
                        }
                        title.push_str(&text);
                    }
                    (false, "summary") => {
                        if !summary.is_empty() {
                            summary.push(' ');
                        }
                        summary.push_str(&text);
                    }
                    (false, "published") => published.push_str(&text),
                    (false, "id") => id_url.push_str(&text),
                    (false, "doi") => {
                        let d = normalize_doi(&text);
                        if !d.is_empty() {
                            doi = Some(d);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if in_entry && name == "author" {
                    let trimmed = cur_author.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !trimmed.is_empty() {
                        authors.push(Author::from_full_name(&trimmed));
                    }
                    in_author = false;
                } else if name == "entry" && in_entry {
                    let clean_title = title.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !clean_title.is_empty() {
                        let arxiv_id = id_url
                            .trim()
                            .rsplit('/')
                            .next()
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                        let year = published
                            .trim()
                            .get(0..4)
                            .and_then(|s| s.parse::<i32>().ok());
                        let oa_pdf_url = arxiv_id
                            .as_deref()
                            .map(|id| format!("https://arxiv.org/pdf/{id}.pdf"));
                        let clean_summary =
                            summary.split_whitespace().collect::<Vec<_>>().join(" ");
                        results.push(PaperSearchResult {
                            id: arxiv_id
                                .clone()
                                .or_else(|| doi.clone())
                                .unwrap_or_else(|| normalize_title(&clean_title)),
                            item_type: ItemType::Article,
                            title: clean_title,
                            authors: std::mem::take(&mut authors),
                            year,
                            venue: Some("arXiv".to_string()),
                            publisher: Some("arXiv".to_string()),
                            doi: doi.take(),
                            arxiv_id,
                            url: (!id_url.trim().is_empty()).then(|| id_url.trim().to_string()),
                            abstract_text: (!clean_summary.is_empty()).then_some(clean_summary),
                            citation_count: None,
                            oa_pdf_url,
                            sources: vec!["arxiv".to_string()],
                        });
                    }
                    in_entry = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(CoreError::Lookup(format!("arXiv XML parse: {err}"))),
            _ => {}
        }
        buf.clear();
    }

    Ok(results)
}

/// Deduplicate and merge search results across providers by normalized DOI then normalized title.
pub fn merge_and_deduplicate_paper_results(
    lists: Vec<Vec<PaperSearchResult>>,
    year_from: Option<i32>,
    year_to: Option<i32>,
    oa_only: bool,
    limit: usize,
) -> Vec<PaperSearchResult> {
    let mut merged: Vec<PaperSearchResult> = Vec::new();
    let mut doi_idx: HashMap<String, usize> = HashMap::new();
    let mut title_idx: HashMap<String, usize> = HashMap::new();

    for list in lists {
        for item in list {
            if let Some(yf) = year_from {
                if item.year.is_some_and(|y| y < yf) || item.year.is_none() {
                    continue;
                }
            }
            if let Some(yt) = year_to {
                if item.year.is_some_and(|y| y > yt) || item.year.is_none() {
                    continue;
                }
            }
            let doi_key = item
                .doi
                .as_deref()
                .map(normalize_doi)
                .filter(|s| !s.is_empty());
            let title_key = normalize_title(&item.title);

            let existing = doi_key
                .as_ref()
                .and_then(|d| doi_idx.get(d).copied())
                .or_else(|| {
                    (!title_key.is_empty())
                        .then(|| title_idx.get(&title_key).copied())
                        .flatten()
                });

            if let Some(idx) = existing {
                let target = &mut merged[idx];
                for s in item.sources {
                    if !target.sources.contains(&s) {
                        target.sources.push(s);
                    }
                }
                if target.doi.is_none() {
                    target.doi = item.doi;
                }
                if target.arxiv_id.is_none() {
                    target.arxiv_id = item.arxiv_id;
                }
                if target.venue.is_none() {
                    target.venue = item.venue;
                }
                if target.publisher.is_none() {
                    target.publisher = item.publisher;
                }
                if target.url.is_none() {
                    target.url = item.url;
                }
                if target.oa_pdf_url.is_none() {
                    target.oa_pdf_url = item.oa_pdf_url;
                }
                if target.year.is_none() {
                    target.year = item.year;
                }
                if target.authors.is_empty() && !item.authors.is_empty() {
                    target.authors = item.authors;
                }
                if item.abstract_text.as_ref().map(String::len).unwrap_or(0)
                    > target.abstract_text.as_ref().map(String::len).unwrap_or(0)
                {
                    target.abstract_text = item.abstract_text;
                }
                target.citation_count = match (target.citation_count, item.citation_count) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                };
            } else {
                let idx = merged.len();
                if let Some(d) = doi_key {
                    doi_idx.insert(d, idx);
                }
                if !title_key.is_empty() {
                    title_idx.insert(title_key, idx);
                }
                merged.push(item);
            }
        }
    }

    if oa_only {
        merged.retain(|r| r.oa_pdf_url.is_some());
    }

    merged.sort_by(|a, b| {
        b.sources
            .len()
            .cmp(&a.sources.len())
            .then_with(|| b.citation_count.unwrap_or(0).cmp(&a.citation_count.unwrap_or(0)))
    });
    merged.truncate(limit.clamp(1, 100));
    merged
}

/// Build a paginated OpenAlex `/works` search URL.
pub fn build_openalex_search_url(
    query: &str,
    year_from: Option<i32>,
    year_to: Option<i32>,
    page: usize,
    per_page: usize,
) -> String {
    let safe_page = page.max(1);
    let safe_per_page = per_page.clamp(1, 25);
    let mut url = format!(
        "https://api.openalex.org/works?search={}&per-page={}&page={}",
        urlencoding::encode(query.trim()),
        safe_per_page,
        safe_page
    );
    let mut filters = Vec::new();
    if let Some(yf) = year_from {
        filters.push(format!("publication_year:>={yf}"));
    }
    if let Some(yt) = year_to {
        filters.push(format!("publication_year:<={yt}"));
    }
    if !filters.is_empty() {
        url.push_str("&filter=");
        url.push_str(&urlencoding::encode(&filters.join(",")));
    }
    url
}

/// Build a paginated Semantic Scholar Graph API `/paper/search` URL.
/// Caps `limit` to 10 without an API key (15 with a key) and `offset` to 990.
pub fn build_semantic_scholar_search_url(
    query: &str,
    year_from: Option<i32>,
    year_to: Option<i32>,
    page: usize,
    per_page: usize,
    has_api_key: bool,
) -> String {
    let cap = if has_api_key { 15 } else { 10 };
    let s2_limit = per_page.clamp(1, cap);
    let offset = page.max(1).saturating_sub(1).saturating_mul(s2_limit).min(990);
    let mut url = format!(
        "https://api.semanticscholar.org/graph/v1/paper/search?query={}&offset={}&limit={}&fields=paperId,title,authors,year,venue,abstract,citationCount,externalIds,openAccessPdf,url",
        urlencoding::encode(query.trim()),
        offset,
        s2_limit
    );
    match (year_from, year_to) {
        (Some(yf), Some(yt)) => url.push_str(&format!("&year={yf}-{yt}")),
        (Some(yf), None) => url.push_str(&format!("&year={yf}-")),
        (None, Some(yt)) => url.push_str(&format!("&year=-{yt}")),
        (None, None) => {}
    }
    url
}

/// Build a paginated Crossref `/works` search URL.
pub fn build_crossref_search_url(query: &str, page: usize, per_page: usize) -> String {
    let rows = per_page.clamp(1, 25);
    let offset = page.max(1).saturating_sub(1).saturating_mul(rows);
    format!(
        "https://api.crossref.org/works?query={}&rows={}&offset={}",
        urlencoding::encode(query.trim()),
        rows,
        offset
    )
}

/// Build a paginated arXiv Atom search URL.
pub fn build_arxiv_search_url(query: &str, page: usize, per_page: usize) -> String {
    let max_results = per_page.clamp(1, 20);
    let start = page.max(1).saturating_sub(1).saturating_mul(max_results);
    format!(
        "https://export.arxiv.org/api/query?search_query=all:{}&start={}&max_results={}",
        urlencoding::encode(query.trim()),
        start,
        max_results
    )
}

/// Format a concise, user-friendly Semantic Scholar HTTP 429 warning without exposing raw URLs.
pub fn format_s2_rate_limit_warning(retry_after_secs: u64, has_api_key: bool) -> String {
    let secs = retry_after_secs.max(1);
    if has_api_key {
        format!(
            "Semantic Scholar is temporarily rate-limited (HTTP 429). Showing results from other sources; retrying in ~{secs}s."
        )
    } else {
        format!(
            "Semantic Scholar is rate-limited (HTTP 429). Showing results from other sources; add a Semantic Scholar API key in Settings or wait ~{secs}s before retrying."
        )
    }
}

/// Parse an OpenAlex `/works` search JSON response along with pagination metadata.
pub fn parse_openalex_search_page(
    body: &str,
    page: usize,
    per_page: usize,
) -> CoreResult<SourcePageResult> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| CoreError::Lookup(format!("OpenAlex JSON: {e}")))?;
    let total = root
        .get("meta")
        .and_then(|m| m.get("count"))
        .and_then(Value::as_u64);
    let items = parse_openalex_search_json(body)?;
    let safe_per_page = per_page.clamp(1, 25);
    let seen = page.max(1).saturating_mul(safe_per_page) as u64;
    let has_more = match total {
        Some(t) => seen < t && !items.is_empty(),
        None => items.len() >= safe_per_page,
    };
    Ok(SourcePageResult {
        items,
        total,
        has_more,
    })
}

/// Parse a Semantic Scholar `/paper/search` JSON response along with pagination metadata.
pub fn parse_semantic_scholar_search_page(
    body: &str,
    offset: usize,
) -> CoreResult<SourcePageResult> {
    let root: Value = serde_json::from_str(body)
        .map_err(|e| CoreError::Lookup(format!("Semantic Scholar JSON: {e}")))?;
    let total = root.get("total").and_then(Value::as_u64);
    let next = root.get("next").and_then(Value::as_u64);
    let items = parse_semantic_scholar_search_json(body)?;
    let has_more = next.is_some()
        || match total {
            Some(t) => ((offset + items.len()) as u64) < t && !items.is_empty(),
            None => false,
        };
    Ok(SourcePageResult {
        items,
        total,
        has_more,
    })
}

/// Parse a Crossref `/works` search JSON response along with pagination metadata.
pub fn parse_crossref_works_search_page(
    body: &str,
    offset: usize,
    rows: usize,
) -> CoreResult<SourcePageResult> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| CoreError::Lookup(format!("Crossref JSON: {e}")))?;
    let total = root
        .get("message")
        .and_then(|m| m.get("total-results"))
        .and_then(Value::as_u64);
    let items = parse_crossref_works_search_json(body)?;
    let has_more = match total {
        Some(t) => ((offset + items.len()) as u64) < t && !items.is_empty(),
        None => items.len() >= rows.max(1),
    };
    Ok(SourcePageResult {
        items,
        total,
        has_more,
    })
}

/// Parse an arXiv Atom search XML response along with `<opensearch:totalResults>` metadata.
pub fn parse_arxiv_search_page(
    xml: &str,
    start: usize,
    max_results: usize,
) -> CoreResult<SourcePageResult> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut in_total = false;
    let mut total: Option<u64> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                in_total = local == "totalResults";
            }
            Ok(Event::Text(e)) if in_total => {
                if let Ok(text) = e.unescape() {
                    if let Ok(parsed) = text.trim().parse::<u64>() {
                        total = Some(parsed);
                    }
                }
            }
            Ok(Event::End(_)) => {
                in_total = false;
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let items = parse_arxiv_search_atom(xml)?;
    let has_more = match total {
        Some(t) => ((start + items.len()) as u64) < t && !items.is_empty(),
        None => items.len() >= max_results.max(1),
    };
    Ok(SourcePageResult {
        items,
        total,
        has_more,
    })
}

pub async fn search_openalex_works(
    client: &Client,
    query: &str,
    year_from: Option<i32>,
    year_to: Option<i32>,
    page: usize,
    limit: usize,
) -> CoreResult<SourcePageResult> {
    let safe_limit = limit.clamp(1, 25);
    let safe_page = page.max(1);
    let url = build_openalex_search_url(query, year_from, year_to, safe_page, safe_limit);
    let resp = client.get(url).send().await?.error_for_status()?;
    let body = resp.text().await?;
    parse_openalex_search_page(&body, safe_page, safe_limit)
}

pub async fn search_semantic_scholar_works(
    client: &Client,
    query: &str,
    year_from: Option<i32>,
    year_to: Option<i32>,
    page: usize,
    limit: usize,
    api_key: Option<&str>,
) -> CoreResult<SemanticScholarOutcome> {
    let trimmed_key = api_key.map(str::trim).filter(|s| !s.is_empty());
    let has_api_key = trimmed_key.is_some();
    let cap = if has_api_key { 15 } else { 10 };
    let s2_limit = limit.clamp(1, cap);
    let offset = page.max(1).saturating_sub(1).saturating_mul(s2_limit).min(990);
    let url = build_semantic_scholar_search_url(query, year_from, year_to, page, limit, has_api_key);

    let mut req = client.get(url);
    if let Some(key) = trimmed_key {
        req = req.header("x-api-key", key);
    }
    let resp = req.send().await?;
    if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let retry_after_secs = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .map(|s| s.clamp(10, 60))
            .unwrap_or(20);
        return Ok(SemanticScholarOutcome::RateLimited { retry_after_secs });
    }
    let resp = resp.error_for_status()?;
    let body = resp.text().await?;
    let page_res = parse_semantic_scholar_search_page(&body, offset)?;
    Ok(SemanticScholarOutcome::Ok(page_res))
}

pub async fn search_crossref_works(
    client: &Client,
    query: &str,
    page: usize,
    limit: usize,
) -> CoreResult<SourcePageResult> {
    let rows = limit.clamp(1, 25);
    let offset = page.max(1).saturating_sub(1).saturating_mul(rows);
    let url = build_crossref_search_url(query, page, rows);
    let resp = client.get(url).send().await?.error_for_status()?;
    let body = resp.text().await?;
    parse_crossref_works_search_page(&body, offset, rows)
}

pub async fn search_arxiv_works(
    client: &Client,
    query: &str,
    page: usize,
    limit: usize,
) -> CoreResult<SourcePageResult> {
    let max_results = limit.clamp(1, 20);
    let start = page.max(1).saturating_sub(1).saturating_mul(max_results);
    let url = build_arxiv_search_url(query, page, max_results);
    let resp = client.get(url).send().await?.error_for_status()?;
    let body = resp.text().await?;
    parse_arxiv_search_page(&body, start, max_results)
}
