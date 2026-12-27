use reqwest::Client;
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::models::{Author, ItemDraft, ItemType};

fn extract_year(raw: &str) -> Option<i32> {
    raw.split(|c: char| !c.is_ascii_digit())
        .find(|tok| tok.len() == 4)
        .and_then(|y| y.parse::<i32>().ok())
        .filter(|y| (1000..=3000).contains(y))
}

/// Parse an OpenLibrary Books API JSON response (`jscmd=data`) into an `ItemDraft`.
pub fn parse_openlibrary_json(body: &str, isbn: &str) -> CoreResult<ItemDraft> {
    let root: Value = serde_json::from_str(body)
        .map_err(|e| CoreError::Lookup(format!("OpenLibrary JSON: {e}")))?;

    let key = format!("ISBN:{isbn}");
    let entry = root
        .get(&key)
        .or_else(|| root.as_object().and_then(|map| map.values().next()))
        .ok_or_else(|| CoreError::Lookup(format!("No OpenLibrary record found for ISBN {isbn}")))?;

    let title = entry
        .get("title")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if title.is_empty() {
        return Err(CoreError::Lookup("OpenLibrary record missing title".to_string()));
    }

    let authors = entry
        .get("authors")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                .map(Author::from_full_name)
                .collect()
        })
        .unwrap_or_default();

    let publisher = entry
        .get("publishers")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let publish_date = entry
        .get("publish_date")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let year = publish_date.and_then(extract_year);
    let date_issued = year.map(|y| y.to_string());

    let pages = entry
        .get("number_of_pages")
        .and_then(|v| v.as_u64())
        .map(|n| n.to_string());

    let url = entry
        .get("url")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let abstract_text = entry
        .get("notes")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    Ok(ItemDraft {
        item_type: ItemType::Book,
        citation_key: None,
        title,
        abstract_text,
        authors,
        year,
        date_issued,
        venue: None,
        volume: None,
        issue: None,
        pages,
        publisher,
        doi: None,
        isbn: Some(isbn.to_string()),
        issn: None,
        arxiv_id: None,
        pmid: None,
        url,
        language: None,
        extra_json: Value::Object(serde_json::Map::new()),
    })
}

/// Fetch book metadata by ISBN from OpenLibrary.
pub async fn fetch_isbn(client: &Client, isbn: &str) -> CoreResult<ItemDraft> {
    let url = format!(
        "https://openlibrary.org/api/books?bibkeys=ISBN:{}&format=json&jscmd=data",
        urlencoding::encode(isbn)
    );
    let resp = client.get(url).send().await?.error_for_status()?;
    let body = resp.text().await?;
    parse_openlibrary_json(&body, isbn)
}
