use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::models::{normalize_doi, Author, ItemDraft, ItemType};

/// CSL-JSON 1.0.2 author/editor name representation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CslName {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub given: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub literal: Option<String>,
}

/// CSL-JSON 1.0.2 date representation (`date-parts: [[YYYY, MM, DD]]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CslDate {
    #[serde(rename = "date-parts", skip_serializing_if = "Option::is_none")]
    pub date_parts: Option<Vec<Vec<i32>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
}

/// Subset of CSL-JSON 1.0.2 item schema used by Sitasia.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CslJsonItem {
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<Vec<CslName>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issued: Option<CslDate>,
    #[serde(rename = "container-title", skip_serializing_if = "Option::is_none")]
    pub container_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(rename = "DOI", skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    #[serde(rename = "ISBN", skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
    #[serde(rename = "ISSN", skip_serializing_if = "Option::is_none")]
    pub issn: Option<String>,
    #[serde(rename = "PMID", skip_serializing_if = "Option::is_none")]
    pub pmid: Option<String>,
    #[serde(rename = "URL", skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(rename = "abstract", skip_serializing_if = "Option::is_none")]
    pub abstract_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

fn build_csl_date(year: Option<i32>, date_issued: Option<&str>) -> Option<CslDate> {
    if let Some(raw) = date_issued {
        let parts: Vec<i32> = raw
            .split('-')
            .take(3)
            .filter_map(|p| p.parse::<i32>().ok())
            .collect();
        if !parts.is_empty() {
            return Some(CslDate {
                date_parts: Some(vec![parts]),
                raw: None,
            });
        }
    }
    year.map(|y| CslDate {
        date_parts: Some(vec![vec![y]]),
        raw: None,
    })
}

fn extract_csl_date(date: Option<&CslDate>) -> (Option<i32>, Option<String>) {
    let Some(date) = date else {
        return (None, None);
    };
    if let Some(first) = date.date_parts.as_ref().and_then(|rows| rows.first()) {
        let year = first.first().copied();
        let issued = match (first.first(), first.get(1), first.get(2)) {
            (Some(y), Some(m), Some(d)) => Some(format!("{y:04}-{m:02}-{d:02}")),
            (Some(y), Some(m), None) => Some(format!("{y:04}-{m:02}")),
            (Some(y), None, _) => Some(format!("{y:04}")),
            _ => None,
        };
        return (year, issued);
    }
    if let Some(raw) = &date.raw {
        let year = raw
            .split(|c: char| !c.is_ascii_digit())
            .find(|p| p.len() == 4)
            .and_then(|y| y.parse::<i32>().ok());
        return (year, Some(raw.clone()));
    }
    (None, None)
}

/// Convert an `ItemDraft` to a CSL-JSON 1.0.2 object.
pub fn item_draft_to_csl_json(draft: &ItemDraft) -> CslJsonItem {
    let author = if draft.authors.is_empty() {
        None
    } else {
        Some(
            draft
                .authors
                .iter()
                .map(|a| CslName {
                    given: a.given.clone(),
                    family: a.family.clone(),
                    literal: a.literal.clone(),
                })
                .collect(),
        )
    };

    CslJsonItem {
        item_type: draft.item_type.as_csl_str().to_string(),
        id: draft.citation_key.clone(),
        title: (!draft.title.is_empty()).then(|| draft.title.clone()),
        author,
        issued: build_csl_date(draft.year, draft.date_issued.as_deref()),
        container_title: draft.venue.clone(),
        volume: draft.volume.clone(),
        issue: draft.issue.clone(),
        page: draft.pages.clone(),
        publisher: draft.publisher.clone(),
        doi: draft.doi.as_deref().map(normalize_doi).filter(|d| !d.is_empty()),
        isbn: draft.isbn.clone(),
        issn: draft.issn.clone(),
        pmid: draft.pmid.clone(),
        url: draft.url.clone(),
        abstract_text: draft.abstract_text.clone(),
        language: draft.language.clone(),
    }
}

fn csl_json_to_draft(item: CslJsonItem) -> ItemDraft {
    let (year, date_issued) = extract_csl_date(item.issued.as_ref());
    let authors = item
        .author
        .unwrap_or_default()
        .into_iter()
        .map(|n| Author {
            given: n.given,
            family: n.family,
            literal: n.literal,
            orcid: None,
        })
        .collect();

    ItemDraft {
        item_type: ItemType::from_csl_str(&item.item_type),
        citation_key: item.id,
        title: item.title.unwrap_or_default(),
        abstract_text: item.abstract_text,
        authors,
        year,
        date_issued,
        venue: item.container_title,
        volume: item.volume,
        issue: item.issue,
        pages: item.page,
        publisher: item.publisher,
        doi: item.doi.map(|d| normalize_doi(&d)).filter(|d| !d.is_empty()),
        isbn: item.isbn,
        issn: item.issn,
        arxiv_id: None,
        pmid: item.pmid,
        url: item.url,
        language: item.language,
        extra_json: Value::Object(serde_json::Map::new()),
    }
}

/// Parse a CSL-JSON string (either an array of items or a single item object).
pub fn parse_csl_json(input: &str) -> CoreResult<Vec<ItemDraft>> {
    let trimmed = input.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err(CoreError::CslJsonParse("Input is empty".to_string()));
    }

    let value: Value =
        serde_json::from_str(trimmed).map_err(|e| CoreError::CslJsonParse(e.to_string()))?;

    let csl_items: Vec<CslJsonItem> = match value {
        Value::Array(_) => serde_json::from_value(value)
            .map_err(|e| CoreError::CslJsonParse(e.to_string()))?,
        Value::Object(_) => vec![
            serde_json::from_value(value)
                .map_err(|e| CoreError::CslJsonParse(e.to_string()))?,
        ],
        _ => {
            return Err(CoreError::CslJsonParse(
                "Expected a JSON array or object".to_string(),
            ))
        }
    };

    Ok(csl_items.into_iter().map(csl_json_to_draft).collect())
}

/// Export `ItemDraft` records as pretty-printed CSL-JSON array.
pub fn export_csl_json(items: &[ItemDraft]) -> CoreResult<String> {
    let csl_items: Vec<CslJsonItem> = items.iter().map(item_draft_to_csl_json).collect();
    serde_json::to_string_pretty(&csl_items).map_err(CoreError::from)
}
