use reqwest::Client;
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::models::{normalize_doi, Author, ItemDraft, ItemType};

fn extract_year(raw: &str) -> Option<i32> {
    raw.split(|c: char| !c.is_ascii_digit())
        .find(|tok| tok.len() == 4)
        .and_then(|y| y.parse::<i32>().ok())
        .filter(|y| (1000..=3000).contains(y))
}

/// Parse a PubMed author string like `"Vaswani A"` or `"Smith John R"`.
fn parse_pubmed_author(raw: &str) -> Author {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    match parts.len() {
        0 => Author::default(),
        1 => Author::person(parts[0], None),
        _ => Author::person(parts[0], Some(parts[1..].join(" "))),
    }
}

/// Parse a PubMed E-utilities ESummary JSON response into an `ItemDraft`.
pub fn parse_pubmed_json(body: &str, pmid: &str) -> CoreResult<ItemDraft> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| CoreError::Lookup(format!("PubMed JSON: {e}")))?;

    let entry = root
        .get("result")
        .and_then(|r| r.get(pmid))
        .ok_or_else(|| CoreError::Lookup(format!("No PubMed record found for PMID {pmid}")))?;

    let title = entry
        .get("title")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().trim_end_matches('.').to_string())
        .unwrap_or_default();
    if title.is_empty() {
        return Err(CoreError::Lookup("PubMed record missing title".to_string()));
    }

    let authors = entry
        .get("authors")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                .map(parse_pubmed_author)
                .collect()
        })
        .unwrap_or_default();

    let pubdate = entry
        .get("pubdate")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let year = pubdate.and_then(extract_year);
    let date_issued = year.map(|y| y.to_string());

    let venue = entry
        .get("fulljournalname")
        .or_else(|| entry.get("source"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let volume = entry
        .get("volume")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let issue = entry
        .get("issue")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let pages = entry
        .get("pages")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let issn = entry
        .get("issn")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let doi = entry
        .get("articleids")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter().find(|id| {
                id.get("idtype")
                    .and_then(|t| t.as_str())
                    .map(|t| t.eq_ignore_ascii_case("doi"))
                    .unwrap_or(false)
            })
        })
        .and_then(|id| id.get("value").and_then(|v| v.as_str()))
        .map(normalize_doi)
        .filter(|s| !s.is_empty());

    let url = Some(format!("https://pubmed.ncbi.nlm.nih.gov/{pmid}/"));

    Ok(ItemDraft {
        item_type: ItemType::ArticleJournal,
        citation_key: None,
        title,
        abstract_text: None,
        authors,
        year,
        date_issued,
        venue,
        volume,
        issue,
        pages,
        publisher: None,
        doi,
        isbn: None,
        issn,
        arxiv_id: None,
        pmid: Some(pmid.to_string()),
        url,
        language: None,
        extra_json: Value::Object(serde_json::Map::new()),
    })
}

/// Fetch article metadata by PMID from NCBI PubMed ESummary API.
pub async fn fetch_pmid(client: &Client, pmid: &str) -> CoreResult<ItemDraft> {
    let url = format!(
        "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/esummary.fcgi?db=pubmed&id={}&retmode=json",
        urlencoding::encode(pmid)
    );
    let resp = client.get(url).send().await?.error_for_status()?;
    let body = resp.text().await?;
    parse_pubmed_json(&body, pmid)
}
