use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::models::{normalize_doi, ItemDraft};

pub mod arxiv;
pub mod author_profile;
pub mod citation_graph;
pub mod crossref;
pub mod open_access;
pub mod openlibrary;
pub mod paper_search;
pub mod pubmed;
pub mod retraction;

const PAPER_SEARCH_CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const PAPER_SEARCH_CACHE_MAX: usize = 128;

/// Detected scholarly identifier type.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum Identifier {
    Doi(String),
    Arxiv(String),
    Isbn(String),
    Pmid(String),
}

fn doi_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^10\.\d{4,9}/[^\s]+$").expect("valid DOI regex")
    })
}

fn arxiv_new_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\d{4}\.\d{4,5}(?:v\d+)?$").expect("valid new arXiv regex")
    })
}

fn arxiv_old_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^[a-z\-]+(?:\.[A-Z]{2})?/\d{7}(?:v\d+)?$").expect("valid old arXiv regex")
    })
}

fn is_valid_isbn_10(digits: &str) -> bool {
    if digits.len() != 10 {
        return false;
    }
    let mut sum = 0u32;
    for (idx, ch) in digits.chars().enumerate() {
        let val = if idx == 9 && (ch == 'X' || ch == 'x') {
            10
        } else if let Some(d) = ch.to_digit(10) {
            d
        } else {
            return false;
        };
        sum += val * (10 - idx as u32);
    }
    sum % 11 == 0
}

fn is_valid_isbn_13(digits: &str) -> bool {
    if digits.len() != 13 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let sum: u32 = digits
        .bytes()
        .enumerate()
        .map(|(i, b)| {
            let d = (b - b'0') as u32;
            if i % 2 == 0 { d } else { d * 3 }
        })
        .sum();
    sum % 10 == 0
}

/// Detect whether `raw` is a DOI, arXiv ID, ISBN-10/13, or PubMed ID.
pub fn detect_identifier(raw: &str) -> CoreResult<Identifier> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidIdentifier("Identifier is empty".to_string()));
    }

    let lower = trimmed.to_ascii_lowercase();

    // 1. PubMed ID
    if let Some(rest) = lower.strip_prefix("pmid:") {
        let id = rest.trim();
        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(Identifier::Pmid(id.to_string()));
        }
        return Err(CoreError::InvalidIdentifier(format!("Invalid PMID: {raw}")));
    }

    // 2. arXiv URL or prefix
    if let Some(rest) = lower
        .strip_prefix("https://arxiv.org/abs/")
        .or_else(|| lower.strip_prefix("http://arxiv.org/abs/"))
        .or_else(|| lower.strip_prefix("https://arxiv.org/pdf/"))
        .or_else(|| lower.strip_prefix("http://arxiv.org/pdf/"))
        .or_else(|| lower.strip_prefix("arxiv:"))
    {
        let cleaned = trimmed[trimmed.len() - rest.len()..]
            .trim()
            .trim_end_matches(".pdf");
        if arxiv_new_re().is_match(cleaned) || arxiv_old_re().is_match(cleaned) {
            return Ok(Identifier::Arxiv(cleaned.to_string()));
        }
        return Err(CoreError::InvalidIdentifier(format!("Invalid arXiv ID: {raw}")));
    }

    // 3. DOI (raw or URL/prefix)
    let doi_candidate = normalize_doi(trimmed);
    if doi_re().is_match(&doi_candidate) {
        return Ok(Identifier::Doi(doi_candidate));
    }

    // 4. Bare arXiv ID
    if arxiv_new_re().is_match(trimmed) || arxiv_old_re().is_match(trimmed) {
        return Ok(Identifier::Arxiv(trimmed.to_string()));
    }

    // 5. ISBN (optional "isbn:" prefix)
    let isbn_body = lower
        .strip_prefix("isbn:")
        .map(str::trim)
        .unwrap_or(trimmed);
    let compact: String = isbn_body
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if is_valid_isbn_13(&compact) || is_valid_isbn_10(&compact) {
        return Ok(Identifier::Isbn(compact.to_ascii_uppercase()));
    }

    Err(CoreError::InvalidIdentifier(format!(
        "Unrecognized identifier format (expected DOI, arXiv ID, ISBN, or PMID): {raw}"
    )))
}

/// Async metadata lookup client backed by Crossref, arXiv, OpenLibrary, PubMed, OpenAlex, and Semantic Scholar.
#[derive(Debug, Clone)]
pub struct MetadataLookupClient {
    http: Client,
    search_cache: Arc<Mutex<HashMap<String, (Instant, paper_search::PaperSearchResponse)>>>,
    s2_cooldown_until: Arc<Mutex<Option<Instant>>>,
}

impl Default for MetadataLookupClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MetadataLookupClient {
    /// Construct a new lookup client with a polite scholarly User-Agent and timeout.
    pub fn new() -> Self {
        let http = Client::builder()
            .user_agent("Sitasia/0.2 (https://github.com/yudhaislamisulistya/sitasia)")
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            http,
            search_cache: Arc::new(Mutex::new(HashMap::new())),
            s2_cooldown_until: Arc::new(Mutex::new(None)),
        }
    }

    /// Construct a lookup client using an existing `reqwest::Client`.
    pub fn with_client(http: Client) -> Self {
        Self {
            http,
            search_cache: Arc::new(Mutex::new(HashMap::new())),
            s2_cooldown_until: Arc::new(Mutex::new(None)),
        }
    }

    /// Detect the identifier type and fetch bibliographic metadata as an `ItemDraft`.
    pub async fn lookup_identifier(&self, raw: &str) -> CoreResult<ItemDraft> {
        match detect_identifier(raw)? {
            Identifier::Doi(doi) => crossref::fetch_doi(&self.http, &doi).await,
            Identifier::Arxiv(id) => arxiv::fetch_arxiv(&self.http, &id).await,
            Identifier::Isbn(isbn) => openlibrary::fetch_isbn(&self.http, &isbn).await,
            Identifier::Pmid(pmid) => pubmed::fetch_pmid(&self.http, &pmid).await,
        }
    }

    /// Search Crossref by title and return a match only when title similarity is high.
    pub async fn lookup_by_title(&self, title: &str) -> CoreResult<Option<ItemDraft>> {
        crossref::search_by_title(&self.http, title).await
    }

    /// Find a legal Open Access PDF URL via arXiv, OpenAlex, or Unpaywall.
    pub async fn find_open_access_pdf(
        &self,
        doi: Option<&str>,
        arxiv_id: Option<&str>,
    ) -> CoreResult<Option<open_access::OaPdfCandidate>> {
        open_access::find_open_access_pdf(&self.http, doi, arxiv_id).await
    }

    /// Safely download an Open Access PDF candidate with SSRF & size guards.
    pub async fn download_open_access_pdf(
        &self,
        candidate: &open_access::OaPdfCandidate,
        max_bytes: usize,
    ) -> CoreResult<Vec<u8>> {
        open_access::download_open_access_pdf(&self.http, candidate, max_bytes).await
    }

    /// Check retraction status for a DOI using Crossref and OpenAlex.
    pub async fn check_retraction(
        &self,
        doi: &str,
    ) -> CoreResult<retraction::RetractionStatus> {
        retraction::check_retraction(&self.http, doi).await
    }

    /// Build an OpenAlex citation discovery graph and fetch venue metrics.
    pub async fn fetch_citation_graph(
        &self,
        doi: Option<&str>,
        title: Option<&str>,
        max_per_group: usize,
    ) -> CoreResult<citation_graph::CitationGraph> {
        citation_graph::fetch_citation_graph(&self.http, doi, title, max_per_group).await
    }

    /// Search researcher profiles via OpenAlex by name or ORCID.
    pub async fn search_author_profiles(
        &self,
        query: &str,
    ) -> CoreResult<Vec<author_profile::AuthorProfileSummary>> {
        author_profile::search_authors_openalex(&self.http, query).await
    }

    /// Fetch works and profile metrics for a claimed OpenAlex, ORCID, and/or SINTA profile.
    pub async fn fetch_author_works(
        &self,
        openalex_id: Option<&str>,
        orcid: Option<&str>,
        sinta_id: Option<&str>,
    ) -> CoreResult<author_profile::AuthorWorksResponse> {
        author_profile::fetch_claimed_author_works(&self.http, openalex_id, orcid, sinta_id).await
    }

    /// Search papers concurrently across OpenAlex, Semantic Scholar, Crossref, and arXiv
    /// with a 15-minute in-memory TTL cache (bypassed when `req.refresh` is true).
    pub async fn search_papers(
        &self,
        req: &paper_search::PaperSearchQuery,
    ) -> CoreResult<paper_search::PaperSearchResponse> {
        let trimmed = req.query.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidIdentifier("Search query cannot be empty".to_string()));
        }

        let mut sources: Vec<String> = if req.sources.is_empty() {
            vec![
                "openalex".to_string(),
                "semantic_scholar".to_string(),
                "crossref".to_string(),
                "arxiv".to_string(),
            ]
        } else {
            req.sources
                .iter()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        };
        sources.sort();
        sources.dedup();

        let page = req.page.max(1);
        let limit = req.limit.clamp(1, 50);
        let cache_key = format!(
            "{}|{}|{:?}|{:?}|{}|limit={}|page={}",
            trimmed.to_ascii_lowercase(),
            sources.join(","),
            req.year_from,
            req.year_to,
            req.oa_only,
            limit,
            page
        );

        if !req.refresh {
            if let Ok(guard) = self.search_cache.lock() {
                if let Some((saved_at, cached)) = guard.get(&cache_key) {
                    if saved_at.elapsed() < PAPER_SEARCH_CACHE_TTL {
                        let mut resp = cached.clone();
                        resp.cached = true;
                        return Ok(resp);
                    }
                }
            }
        }

        let mut lists = Vec::new();
        let mut warnings = Vec::new();
        let mut total_estimate: Option<u64> = None;
        let mut any_has_more = false;
        let per_source = limit.min(20);
        let has_s2_key = req
            .s2_api_key
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());

        let want_oa = sources.iter().any(|s| s == "openalex");
        let want_s2 = sources.iter().any(|s| s == "semantic_scholar");
        let want_cr = sources.iter().any(|s| s == "crossref");
        let want_ax = sources.iter().any(|s| s == "arxiv");

        let oa_res = if want_oa {
            Some(
                paper_search::search_openalex_works(
                    &self.http,
                    trimmed,
                    req.year_from,
                    req.year_to,
                    page,
                    per_source,
                )
                .await,
            )
        } else {
            None
        };

        let s2_cooldown_remaining = if want_s2 {
            self.s2_cooldown_until
                .lock()
                .ok()
                .and_then(|g| *g)
                .and_then(|until| {
                    let now = Instant::now();
                    (now < until).then(|| until.duration_since(now).as_secs().max(1))
                })
        } else {
            None
        };

        let s2_res = if want_s2 {
            if let Some(remaining_secs) = s2_cooldown_remaining {
                warnings.push(paper_search::format_s2_rate_limit_warning(
                    remaining_secs,
                    has_s2_key,
                ));
                None
            } else {
                Some(
                    paper_search::search_semantic_scholar_works(
                        &self.http,
                        trimmed,
                        req.year_from,
                        req.year_to,
                        page,
                        per_source,
                        req.s2_api_key.as_deref(),
                    )
                    .await,
                )
            }
        } else {
            None
        };

        let cr_res = if want_cr {
            Some(paper_search::search_crossref_works(&self.http, trimmed, page, per_source).await)
        } else {
            None
        };
        let ax_res = if want_ax {
            Some(paper_search::search_arxiv_works(&self.http, trimmed, page, per_source).await)
        } else {
            None
        };

        for (name, res) in [
            ("OpenAlex", oa_res),
            ("Crossref", cr_res),
            ("arXiv", ax_res),
        ] {
            if let Some(outcome) = res {
                match outcome {
                    Ok(source_page) => {
                        if let Some(t) = source_page.total {
                            total_estimate = Some(total_estimate.map_or(t, |cur| cur.max(t)));
                        }
                        any_has_more |= source_page.has_more;
                        lists.push(source_page.items);
                    }
                    Err(err) => warnings.push(format!("{name}: {err}")),
                }
            }
        }

        if let Some(outcome) = s2_res {
            match outcome {
                Ok(paper_search::SemanticScholarOutcome::Ok(source_page)) => {
                    if let Ok(mut guard) = self.s2_cooldown_until.lock() {
                        *guard = None;
                    }
                    if let Some(t) = source_page.total {
                        total_estimate = Some(total_estimate.map_or(t, |cur| cur.max(t)));
                    }
                    any_has_more |= source_page.has_more;
                    lists.push(source_page.items);
                }
                Ok(paper_search::SemanticScholarOutcome::RateLimited { retry_after_secs }) => {
                    if let Ok(mut guard) = self.s2_cooldown_until.lock() {
                        *guard = Some(Instant::now() + Duration::from_secs(retry_after_secs));
                    }
                    warnings.push(paper_search::format_s2_rate_limit_warning(
                        retry_after_secs,
                        has_s2_key,
                    ));
                }
                Err(err) => warnings.push(format!("Semantic Scholar: {err}")),
            }
        }

        let results = paper_search::merge_and_deduplicate_paper_results(
            lists,
            req.year_from,
            req.year_to,
            req.oa_only,
            limit,
        );
        let has_more = any_has_more || results.len() >= limit;
        let response = paper_search::PaperSearchResponse {
            query: trimmed.to_string(),
            results,
            sources_queried: sources,
            warnings,
            cached: false,
            page,
            per_page: limit,
            total_estimate,
            has_more,
        };

        if let Ok(mut guard) = self.search_cache.lock() {
            if guard.len() >= PAPER_SEARCH_CACHE_MAX {
                guard.retain(|_, (t, _)| t.elapsed() < PAPER_SEARCH_CACHE_TTL);
                if guard.len() >= PAPER_SEARCH_CACHE_MAX {
                    if let Some(oldest_key) = guard
                        .iter()
                        .min_by_key(|(_, (t, _))| *t)
                        .map(|(k, _)| k.clone())
                    {
                        guard.remove(&oldest_key);
                    }
                }
            }
            guard.insert(cache_key, (Instant::now(), response.clone()));
        }

        Ok(response)
    }
}
