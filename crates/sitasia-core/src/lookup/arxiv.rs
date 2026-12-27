use quick_xml::events::Event;
use quick_xml::Reader;
use reqwest::Client;

use crate::error::{CoreError, CoreResult};
use crate::models::{normalize_doi, Author, ItemDraft, ItemType};

fn collapse_ws(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parse an arXiv Atom API XML response into an `ItemDraft`.
pub fn parse_arxiv_atom(xml: &str) -> CoreResult<ItemDraft> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut buf = Vec::new();
    let mut in_entry = false;
    let mut in_author = false;
    let mut current_tag = String::new();

    let mut title = String::new();
    let mut summary = String::new();
    let mut published = String::new();
    let mut id_url = String::new();
    let mut doi: Option<String> = None;
    let mut journal_ref: Option<String> = None;
    let mut authors = Vec::new();
    let mut current_author = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if name == "entry" {
                    in_entry = true;
                } else if in_entry && name == "author" {
                    in_author = true;
                    current_author.clear();
                }
                current_tag = name;
            }
            Ok(Event::Text(e)) => {
                if !in_entry {
                    continue;
                }
                let text = e
                    .unescape()
                    .map_err(|err| CoreError::Lookup(format!("arXiv XML text: {err}")))?;
                match (in_author, current_tag.as_str()) {
                    (true, "name") => current_author.push_str(&text),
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
                    (false, "journal_ref") => {
                        let j = collapse_ws(&text);
                        if !j.is_empty() {
                            journal_ref = Some(j);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if in_entry && name == "author" {
                    let trimmed = collapse_ws(&current_author);
                    if !trimmed.is_empty() {
                        authors.push(Author::from_full_name(&trimmed));
                    }
                    in_author = false;
                } else if name == "entry" {
                    break;
                }
                current_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(CoreError::Lookup(format!("arXiv XML parse error: {err}"))),
            _ => {}
        }
        buf.clear();
    }

    let title = collapse_ws(&title);
    if !in_entry || title.is_empty() {
        return Err(CoreError::Lookup("arXiv response contained no valid entry".to_string()));
    }

    let published_date = published.trim();
    let date_issued = if published_date.len() >= 10 {
        Some(published_date[..10].to_string())
    } else if !published_date.is_empty() {
        Some(published_date.to_string())
    } else {
        None
    };
    let year = date_issued
        .as_deref()
        .and_then(|d| d.get(..4))
        .and_then(|y| y.parse::<i32>().ok());

    let url = (!id_url.trim().is_empty()).then(|| id_url.trim().to_string());
    let arxiv_id = url.as_deref().and_then(|u| {
        u.rsplit_once("/abs/")
            .map(|(_, id)| id.trim().to_string())
            .filter(|id| !id.is_empty())
    });

    Ok(ItemDraft {
        item_type: ItemType::Article,
        citation_key: None,
        title,
        abstract_text: Some(collapse_ws(&summary)).filter(|s| !s.is_empty()),
        authors,
        year,
        date_issued,
        venue: journal_ref.or_else(|| Some("arXiv".to_string())),
        volume: None,
        issue: None,
        pages: None,
        publisher: None,
        doi,
        isbn: None,
        issn: None,
        arxiv_id,
        pmid: None,
        url,
        language: None,
        extra_json: serde_json::Value::Object(serde_json::Map::new()),
    })
}

/// Fetch metadata for an arXiv identifier from the arXiv Atom API.
pub async fn fetch_arxiv(client: &Client, arxiv_id: &str) -> CoreResult<ItemDraft> {
    let url = format!(
        "https://export.arxiv.org/api/query?id_list={}",
        urlencoding::encode(arxiv_id.trim())
    );
    let resp = client.get(url).send().await?.error_for_status()?;
    let xml = resp.text().await?;
    parse_arxiv_atom(&xml)
}
