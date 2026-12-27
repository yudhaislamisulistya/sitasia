use std::collections::HashSet;

use reqwest::Client;
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::models::{normalize_doi, normalize_title, Author, ItemDraft, ItemType};

fn map_crossref_type(raw: &str) -> ItemType {
    match raw.trim().to_ascii_lowercase().as_str() {
        "journal-article" => ItemType::ArticleJournal,
        "proceedings-article" => ItemType::PaperConference,
        "book" | "monograph" | "edited-book" => ItemType::Book,
        "book-chapter" | "book-section" => ItemType::Chapter,
        "dissertation" => ItemType::Thesis,
        "report" => ItemType::Report,
        "posted-content" => ItemType::Article,
        "dataset" => ItemType::Dataset,
        _ => ItemType::Misc,
    }
}

fn first_string_array(val: Option<&Value>) -> Option<String> {
    val.and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|first| first.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn strip_jats_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_date(msg: &Value) -> (Option<i32>, Option<String>) {
    let parts = msg
        .get("issued")
        .or_else(|| msg.get("published-print"))
        .or_else(|| msg.get("published-online"))
        .and_then(|d| d.get("date-parts"))
        .and_then(|dp| dp.as_array())
        .and_then(|rows| rows.first())
        .and_then(|row| row.as_array());

    let Some(parts) = parts else {
        return (None, None);
    };

    let year = parts.first().and_then(|v| v.as_i64()).map(|y| y as i32);
    let month = parts.get(1).and_then(|v| v.as_i64());
    let day = parts.get(2).and_then(|v| v.as_i64());

    let date_issued = match (year, month, day) {
        (Some(y), Some(m), Some(d)) => Some(format!("{y:04}-{m:02}-{d:02}")),
        (Some(y), Some(m), None) => Some(format!("{y:04}-{m:02}")),
        (Some(y), None, _) => Some(format!("{y:04}")),
        _ => None,
    };

    (year, date_issued)
}

/// Parse a Crossref `/works/{doi}` JSON payload into an `ItemDraft`.
pub fn parse_crossref_json(body: &str) -> CoreResult<ItemDraft> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| CoreError::Lookup(format!("Crossref JSON: {e}")))?;
    let msg = root.get("message").unwrap_or(&root);

    let title = first_string_array(msg.get("title")).unwrap_or_default();
    if title.is_empty() {
        return Err(CoreError::Lookup("Crossref response missing title".to_string()));
    }

    let item_type = msg
        .get("type")
        .and_then(|v| v.as_str())
        .map(map_crossref_type)
        .unwrap_or(ItemType::Misc);

    let authors = msg
        .get("author")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|a| Author {
                    given: a
                        .get("given")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    family: a
                        .get("family")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    literal: a
                        .get("name")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    orcid: a
                        .get("ORCID")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                })
                .collect()
        })
        .unwrap_or_default();

    let (year, date_issued) = extract_date(msg);
    let venue = first_string_array(msg.get("container-title"));
    let volume = msg
        .get("volume")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let issue = msg
        .get("issue")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let pages = msg
        .get("page")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let publisher = msg
        .get("publisher")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let doi = msg
        .get("DOI")
        .and_then(|v| v.as_str())
        .map(normalize_doi)
        .filter(|s| !s.is_empty());
    let isbn = first_string_array(msg.get("ISBN"));
    let issn = first_string_array(msg.get("ISSN"));
    let url = msg
        .get("URL")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let abstract_text = msg
        .get("abstract")
        .and_then(|v| v.as_str())
        .map(strip_jats_tags)
        .filter(|s| !s.is_empty());
    let language = msg
        .get("language")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut extra_json = Value::Object(serde_json::Map::new());
    let ret = crate::lookup::retraction::detect_crossref_retraction_value(msg);
    if ret.retracted {
        crate::lookup::retraction::apply_retraction_to_extra(&mut extra_json, &ret);
    }

    Ok(ItemDraft {
        item_type,
        citation_key: None,
        title,
        abstract_text,
        authors,
        year,
        date_issued,
        venue,
        volume,
        issue,
        pages,
        publisher,
        doi,
        isbn,
        issn,
        arxiv_id: None,
        pmid: None,
        url,
        language,
        extra_json,
    })
}

/// Fetch metadata for a DOI from the Crossref REST API.
pub async fn fetch_doi(client: &Client, doi: &str) -> CoreResult<ItemDraft> {
    let normalized = normalize_doi(doi);
    let url = format!(
        "https://api.crossref.org/works/{}",
        urlencoding::encode(&normalized)
    );
    let resp = client.get(url).send().await?.error_for_status()?;
    let body = resp.text().await?;
    parse_crossref_json(&body)
}

fn title_jaccard_similarity(a: &str, b: &str) -> f64 {
    let norm_a = normalize_title(a);
    let norm_b = normalize_title(b);
    if norm_a.is_empty() || norm_b.is_empty() {
        return 0.0;
    }
    if norm_a == norm_b {
        return 1.0;
    }
    let set_a: HashSet<&str> = norm_a.split_whitespace().collect();
    let set_b: HashSet<&str> = norm_b.split_whitespace().collect();
    let inter = set_a.intersection(&set_b).count() as f64;
    let union = set_a.union(&set_b).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

/// Parse a Crossref `/works?query.title=...` search response and return the first item
/// only when its normalized title closely matches `expected_title` (Jaccard >= 0.72).
pub fn parse_crossref_search_json(body: &str, expected_title: &str) -> CoreResult<Option<ItemDraft>> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| CoreError::Lookup(format!("Crossref JSON: {e}")))?;
    let Some(first) = root
        .get("message")
        .and_then(|m| m.get("items"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
    else {
        return Ok(None);
    };

    let candidate_title = first_string_array(first.get("title")).unwrap_or_default();
    if title_jaccard_similarity(&candidate_title, expected_title) < 0.72 {
        return Ok(None);
    }

    let wrapped = serde_json::json!({ "message": first });
    let draft = parse_crossref_json(&wrapped.to_string())?;
    Ok(Some(draft))
}

/// Search Crossref for a scholarly work by title and return a match only on high similarity.
pub async fn search_by_title(client: &Client, title: &str) -> CoreResult<Option<ItemDraft>> {
    let clean = title.trim();
    if clean.len() < 6 {
        return Ok(None);
    }
    let url = format!(
        "https://api.crossref.org/works?query.title={}&rows=1",
        urlencoding::encode(clean)
    );
    let resp = client.get(url).send().await?.error_for_status()?;
    let body = resp.text().await?;
    parse_crossref_search_json(&body, clean)
}
