//! Researcher profile search & publication claiming (OpenAlex, ORCID, and public SINTA profile summary).

use std::sync::OnceLock;

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::lookup::paper_search::{
    merge_and_deduplicate_paper_results, parse_openalex_search_json, PaperSearchResult,
};
use crate::models::{normalize_doi, Author, ItemType};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorProfileSummary {
    pub id: String,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub affiliation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orcid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sinta_id: Option<String>,
    pub works_count: u64,
    pub cited_by_count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h_index: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i10_index: Option<u64>,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SintaProfileSummary {
    pub sinta_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub affiliation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sinta_score_overall: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sinta_score_3yr: Option<String>,
    pub profile_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorWorksResponse {
    pub profile: AuthorProfileSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sinta: Option<SintaProfileSummary>,
    pub works: Vec<PaperSearchResult>,
    pub warnings: Vec<String>,
}

fn clean_opt_str(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn parse_single_openalex_author(a: &Value) -> Option<AuthorProfileSummary> {
    let raw_id = clean_opt_str(a.get("id"))?;
    let id = raw_id.rsplit('/').next().unwrap_or(&raw_id).to_string();
    let display_name = clean_opt_str(a.get("display_name"))?;
    let affiliation = a
        .get("last_known_institutions")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|inst| inst.get("display_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            a.get("last_known_institution")
                .and_then(|inst| inst.get("display_name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });
    let orcid = clean_opt_str(a.get("orcid")).map(|o| {
        o.trim_start_matches("https://orcid.org/")
            .trim_start_matches("http://orcid.org/")
            .to_string()
    });
    let stats = a.get("summary_stats");
    let h_index = stats.and_then(|s| s.get("h_index")).and_then(Value::as_u64);
    let i10_index = stats.and_then(|s| s.get("i10_index")).and_then(Value::as_u64);

    Some(AuthorProfileSummary {
        id: id.clone(),
        display_name,
        affiliation,
        orcid,
        sinta_id: None,
        works_count: a.get("works_count").and_then(Value::as_u64).unwrap_or(0),
        cited_by_count: a
            .get("cited_by_count")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        h_index,
        i10_index,
        source: "openalex".to_string(),
        profile_url: Some(format!("https://openalex.org/{id}")),
    })
}

/// Parse an OpenAlex `/authors?search=...` JSON response.
pub fn parse_openalex_authors_json(body: &str) -> CoreResult<Vec<AuthorProfileSummary>> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| CoreError::Lookup(format!("OpenAlex authors JSON: {e}")))?;
    let Some(results) = root.get("results").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    Ok(results
        .iter()
        .filter_map(parse_single_openalex_author)
        .collect())
}

/// Parse an ORCID `/v3.0/{orcid}/works` JSON response.
pub fn parse_orcid_works_json(body: &str) -> CoreResult<Vec<PaperSearchResult>> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| CoreError::Lookup(format!("ORCID JSON: {e}")))?;
    let Some(groups) = root.get("group").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::with_capacity(groups.len());
    for group in groups {
        let Some(summary) = group
            .get("work-summary")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
        else {
            continue;
        };
        let title = summary
            .get("title")
            .and_then(|t| t.get("title"))
            .and_then(|t| t.get("value"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let Some(title) = title else {
            continue;
        };
        let year = summary
            .get("publication-date")
            .and_then(|d| d.get("year"))
            .and_then(|y| y.get("value"))
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<i32>().ok());
        let venue = summary
            .get("journal-title")
            .and_then(|j| j.get("value"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let mut doi: Option<String> = None;
        if let Some(ext_ids) = summary
            .get("external-ids")
            .and_then(|e| e.get("external-id"))
            .and_then(Value::as_array)
        {
            for eid in ext_ids {
                let kind = eid
                    .get("external-id-type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if kind.eq_ignore_ascii_case("doi") {
                    if let Some(val) = eid.get("external-id-value").and_then(Value::as_str) {
                        let norm = normalize_doi(val);
                        if !norm.is_empty() {
                            doi = Some(norm);
                            break;
                        }
                    }
                }
            }
        }

        let put_code = summary
            .get("put-code")
            .and_then(Value::as_u64)
            .map(|c| format!("orcid-{c}"))
            .or_else(|| doi.clone())
            .unwrap_or_else(|| title.clone());
        let url = doi
            .as_ref()
            .map(|d| format!("https://doi.org/{d}"))
            .or_else(|| {
                summary
                    .get("url")
                    .and_then(|u| u.get("value"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            });

        out.push(PaperSearchResult {
            id: put_code,
            item_type: ItemType::ArticleJournal,
            title,
            authors: Vec::<Author>::new(),
            year,
            venue,
            publisher: None,
            doi,
            arxiv_id: None,
            url,
            abstract_text: None,
            citation_count: None,
            oa_pdf_url: None,
            sources: vec!["orcid".to_string()],
        });
    }

    Ok(out)
}

fn sinta_h3_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)<h3[^>]*>\s*(?:<a[^>]*>)?\s*([^<]+?)\s*(?:</a>)?\s*</h3>").expect("sinta h3 regex"))
}

fn sinta_score_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?is)([0-9][0-9.,]*)\s*</div>\s*<div[^>]*class=[\"'][^\"']*stat-text[^\"']*[\"'][^>]*>\s*([^<]+?)\s*</div>")
            .expect("sinta score regex")
    })
}

fn sinta_affil_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?is)class=[\"'][^\"']*meta-profile[^\"']*[\"'][^>]*>.*?<a[^>]*>\s*([^<]+?)\s*</a>")
            .expect("sinta affil regex")
    })
}

/// Extract basic public metadata (name, affiliation, SINTA Score Overall & 3Yr) from a SINTA author profile page.
pub fn parse_sinta_author_html(html: &str, sinta_id: &str) -> SintaProfileSummary {
    let clean_id = sinta_id.trim().to_string();
    let profile_url = format!("https://sinta.kemdikbud.go.id/authors/profile/{clean_id}");

    let name = sinta_h3_re()
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty());

    let affiliation = sinta_affil_re()
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty());

    let mut sinta_score_overall = None;
    let mut sinta_score_3yr = None;
    for caps in sinta_score_re().captures_iter(html) {
        let value = caps.get(1).map(|m| m.as_str().trim().to_string());
        let label = caps
            .get(2)
            .map(|m| m.as_str().trim().to_ascii_lowercase())
            .unwrap_or_default();
        if label.contains("overall") && sinta_score_overall.is_none() {
            sinta_score_overall = value;
        } else if (label.contains("3yr") || label.contains("3 yr")) && sinta_score_3yr.is_none() {
            sinta_score_3yr = value;
        }
    }

    SintaProfileSummary {
        sinta_id: clean_id,
        name,
        affiliation,
        sinta_score_overall,
        sinta_score_3yr,
        profile_url,
    }
}

pub async fn search_authors_openalex(
    client: &Client,
    query: &str,
) -> CoreResult<Vec<AuthorProfileSummary>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://api.openalex.org/authors?search={}&per-page=8",
        urlencoding::encode(trimmed)
    );
    let resp = client.get(url).send().await?.error_for_status()?;
    let body = resp.text().await?;
    parse_openalex_authors_json(&body)
}

pub async fn fetch_claimed_author_works(
    client: &Client,
    openalex_id: Option<&str>,
    orcid: Option<&str>,
    sinta_id: Option<&str>,
) -> CoreResult<AuthorWorksResponse> {
    let mut warnings = Vec::new();
    let mut lists = Vec::new();
    let mut profile = AuthorProfileSummary {
        id: openalex_id
            .or(orcid)
            .or(sinta_id)
            .unwrap_or("claimed-author")
            .to_string(),
        display_name: "Claimed Researcher".to_string(),
        affiliation: None,
        orcid: orcid.map(|o| {
            o.trim()
                .trim_start_matches("https://orcid.org/")
                .trim_start_matches("http://orcid.org/")
                .to_string()
        }),
        sinta_id: sinta_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        works_count: 0,
        cited_by_count: 0,
        h_index: None,
        i10_index: None,
        source: "openalex".to_string(),
        profile_url: None,
    };

    if let Some(raw_oa) = openalex_id.map(str::trim).filter(|s| !s.is_empty()) {
        let short_id = raw_oa.rsplit('/').next().unwrap_or(raw_oa);
        let author_url = format!("https://api.openalex.org/authors/{}", urlencoding::encode(short_id));
        match client.get(&author_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.text().await {
                    if let Ok(val) = serde_json::from_str::<Value>(&body) {
                        if let Some(parsed) = parse_single_openalex_author(&val) {
                            let saved_sinta = profile.sinta_id.clone();
                            let saved_orcid = profile.orcid.clone();
                            profile = parsed;
                            if profile.sinta_id.is_none() {
                                profile.sinta_id = saved_sinta;
                            }
                            if profile.orcid.is_none() {
                                profile.orcid = saved_orcid;
                            }
                        }
                    }
                }
            }
            Ok(resp) => warnings.push(format!("OpenAlex profile returned HTTP {}", resp.status())),
            Err(err) => warnings.push(format!("OpenAlex profile unavailable: {err}")),
        }

        let works_url = format!(
            "https://api.openalex.org/works?filter=author.id:{}&sort=cited_by_count:desc&per-page=100",
            urlencoding::encode(short_id)
        );
        match client.get(&works_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.text().await {
                    match parse_openalex_search_json(&body) {
                        Ok(works) => lists.push(works),
                        Err(err) => warnings.push(format!("OpenAlex works parse failed: {err}")),
                    }
                }
            }
            Ok(resp) => warnings.push(format!("OpenAlex works returned HTTP {}", resp.status())),
            Err(err) => warnings.push(format!("OpenAlex works unavailable: {err}")),
        }
    }

    if let Some(clean_orcid) = profile.orcid.as_deref().filter(|s| !s.is_empty()) {
        let orcid_url = format!(
            "https://pub.orcid.org/v3.0/{}/works",
            urlencoding::encode(clean_orcid)
        );
        match client
            .get(&orcid_url)
            .header("Accept", "application/json")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.text().await {
                    match parse_orcid_works_json(&body) {
                        Ok(works) => lists.push(works),
                        Err(err) => warnings.push(format!("ORCID parse failed: {err}")),
                    }
                }
            }
            Ok(resp) => warnings.push(format!("ORCID returned HTTP {}", resp.status())),
            Err(err) => warnings.push(format!("ORCID unavailable: {err}")),
        }
    }

    let mut sinta: Option<SintaProfileSummary> = None;
    if let Some(clean_sinta) = sinta_id.map(str::trim).filter(|s| !s.is_empty()) {
        if clean_sinta.bytes().all(|b| b.is_ascii_digit()) {
            let sinta_url = format!("https://sinta.kemdikbud.go.id/authors/profile/{clean_sinta}");
            match client.get(&sinta_url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(html) = resp.text().await {
                        let parsed = parse_sinta_author_html(&html, clean_sinta);
                        if profile.display_name == "Claimed Researcher" {
                            if let Some(n) = &parsed.name {
                                profile.display_name = n.clone();
                            }
                        }
                        if profile.affiliation.is_none() {
                            profile.affiliation = parsed.affiliation.clone();
                        }
                        sinta = Some(parsed);
                    }
                }
                Ok(resp) => {
                    warnings.push(format!(
                        "SINTA public profile returned HTTP {} (link saved)",
                        resp.status()
                    ));
                    sinta = Some(SintaProfileSummary {
                        sinta_id: clean_sinta.to_string(),
                        name: None,
                        affiliation: None,
                        sinta_score_overall: None,
                        sinta_score_3yr: None,
                        profile_url: sinta_url,
                    });
                }
                Err(err) => {
                    warnings.push(format!("SINTA profile unreachable (link saved): {err}"));
                    sinta = Some(SintaProfileSummary {
                        sinta_id: clean_sinta.to_string(),
                        name: None,
                        affiliation: None,
                        sinta_score_overall: None,
                        sinta_score_3yr: None,
                        profile_url: sinta_url,
                    });
                }
            }
        } else {
            warnings.push("SINTA Author ID should be numeric (e.g. 6123456)".to_string());
        }
    }

    let works = merge_and_deduplicate_paper_results(lists, None, None, false, 100);
    if profile.works_count == 0 {
        profile.works_count = works.len() as u64;
    }

    Ok(AuthorWorksResponse {
        profile,
        sinta,
        works,
        warnings,
    })
}
