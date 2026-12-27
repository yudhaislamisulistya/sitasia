use quick_xml::events::Event;
use quick_xml::Reader;
use serde_json::{Map, Value};

use crate::error::{CoreError, CoreResult};
use crate::models::{generate_citation_key, normalize_doi, Author, ItemDraft, ItemType};

fn map_endnote_ref_type(name: &str, code: Option<&str>) -> ItemType {
    let lower = name.trim().to_ascii_lowercase();
    if lower.contains("journal") || lower.contains("electronic article") {
        return ItemType::ArticleJournal;
    }
    if lower.contains("conference") || lower.contains("proceeding") {
        return ItemType::PaperConference;
    }
    if lower.contains("book section") || lower.contains("chapter") {
        return ItemType::Chapter;
    }
    if lower.contains("book") {
        return ItemType::Book;
    }
    if lower.contains("thesis") || lower.contains("dissertation") {
        return ItemType::Thesis;
    }
    if lower.contains("report") {
        return ItemType::Report;
    }
    if lower.contains("web") || lower.contains("blog") {
        return ItemType::Webpage;
    }
    if lower.contains("dataset") {
        return ItemType::Dataset;
    }
    if lower.contains("computer program") || lower.contains("software") {
        return ItemType::Software;
    }
    if lower.contains("unpublished") || lower.contains("manuscript") {
        return ItemType::Manuscript;
    }
    if lower.contains("preprint") {
        return ItemType::Article;
    }

    match code.map(str::trim) {
        Some("17") => ItemType::ArticleJournal,
        Some("10") | Some("47") => ItemType::PaperConference,
        Some("6") | Some("28") => ItemType::Book,
        Some("5") => ItemType::Chapter,
        Some("32") => ItemType::Thesis,
        Some("27") => ItemType::Report,
        Some("12") | Some("16") => ItemType::Webpage,
        Some("59") => ItemType::Dataset,
        Some("9") => ItemType::Software,
        Some("34") => ItemType::Manuscript,
        _ => ItemType::Misc,
    }
}

fn item_type_to_endnote(item_type: ItemType) -> (u8, &'static str) {
    match item_type {
        ItemType::ArticleJournal => (17, "Journal Article"),
        ItemType::PaperConference => (10, "Conference Proceedings"),
        ItemType::Book => (6, "Book"),
        ItemType::Chapter => (5, "Book Section"),
        ItemType::Thesis => (32, "Thesis"),
        ItemType::Report => (27, "Report"),
        ItemType::Webpage => (12, "Web Page"),
        ItemType::Article => (17, "Journal Article"),
        ItemType::Dataset => (59, "Dataset"),
        ItemType::Software => (9, "Computer Program"),
        ItemType::Manuscript => (34, "Unpublished Work"),
        ItemType::Misc => (13, "Generic"),
    }
}

fn parse_author_name(raw: &str) -> Option<Author> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((family, given)) = trimmed.split_once(',') {
        let fam = family.trim();
        let giv = given.trim();
        if !fam.is_empty() {
            return Some(Author::person(
                fam,
                if giv.is_empty() {
                    None
                } else {
                    Some(giv.to_string())
                },
            ));
        }
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() == 1 {
        return Some(Author::person(parts[0], None));
    }
    let family = parts[parts.len() - 1];
    let given = parts[..parts.len() - 1].join(" ");
    Some(Author::person(family, Some(given)))
}

fn extract_year(raw: &str) -> Option<i32> {
    let mut digits = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            if digits.len() == 4 {
                if let Ok(year) = digits.parse::<i32>() {
                    if (1500..=2100).contains(&year) {
                        return Some(year);
                    }
                }
                digits.clear();
            }
        } else {
            digits.clear();
        }
    }
    None
}

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn push_non_empty(dst: &mut Option<String>, val: &str) {
    let trimmed = val.trim();
    if !trimmed.is_empty() && dst.is_none() {
        *dst = Some(trimmed.to_string());
    }
}

/// Parse EndNote XML (`<xml><records><record>...</record></records></xml>`) into `ItemDraft`s.
pub fn parse_endnote_xml(input: &str) -> CoreResult<Vec<ItemDraft>> {
    let lower = input.to_ascii_lowercase();
    if lower.contains("<!doctype") || lower.contains("<!entity") {
        return Err(CoreError::EndNoteXmlParse(
            "EndNote XML must not contain DOCTYPE or ENTITY declarations".to_string(),
        ));
    }

    let mut reader = Reader::from_str(input);
    reader.config_mut().trim_text(true);

    let mut items = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut current: Option<ItemDraft> = None;
    let mut current_keywords: Vec<String> = Vec::new();
    let mut text_buf = String::new();
    let mut event_buf = Vec::new();

    loop {
        match reader.read_event_into(&mut event_buf) {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref())
                    .to_ascii_lowercase();
                text_buf.clear();

                if tag == "record" {
                    current = Some(ItemDraft::default());
                    current_keywords.clear();
                } else if tag == "ref-type" {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().eq_ignore_ascii_case(b"name") {
                            if let (Some(item), Ok(name)) =
                                (current.as_mut(), attr.decode_and_unescape_value(reader.decoder()))
                            {
                                item.item_type = map_endnote_ref_type(&name, None);
                            }
                        }
                    }
                }
                stack.push(tag);
            }
            Ok(Event::Text(e)) => {
                if let Ok(t) = e.unescape() {
                    text_buf.push_str(&t);
                }
            }
            Ok(Event::CData(e)) => {
                text_buf.push_str(&String::from_utf8_lossy(e.as_ref()));
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref())
                    .to_ascii_lowercase();
                let val = text_buf.trim().to_string();

                if let Some(item) = current.as_mut() {
                    let parent = stack
                        .len()
                        .checked_sub(2)
                        .and_then(|idx| stack.get(idx))
                        .map(String::as_str);

                    if !val.is_empty() {
                        match (parent, tag.as_str()) {
                            (_, "ref-type") => {
                                if item.item_type == ItemType::Misc {
                                    item.item_type = map_endnote_ref_type("", Some(val.as_str()));
                                }
                            }
                            (Some("authors"), "author") => {
                                if let Some(author) = parse_author_name(&val) {
                                    item.authors.push(author);
                                }
                            }
                            (Some("titles"), "title") => {
                                if item.title.is_empty() {
                                    item.title = val;
                                }
                            }
                            (Some("titles"), "secondary-title") => {
                                push_non_empty(&mut item.venue, &val);
                            }
                            (Some("titles"), "alt-title") => {
                                if item.venue.is_none() {
                                    push_non_empty(&mut item.venue, &val);
                                }
                            }
                            (Some("periodical"), "full-title") => {
                                push_non_empty(&mut item.venue, &val);
                            }
                            (Some("dates"), "year") => {
                                if item.year.is_none() {
                                    item.year = extract_year(&val);
                                }
                                push_non_empty(&mut item.date_issued, &val);
                            }
                            (_, "volume") => push_non_empty(&mut item.volume, &val),
                            (_, "number") => push_non_empty(&mut item.issue, &val),
                            (_, "pages") => push_non_empty(&mut item.pages, &val),
                            (_, "publisher") => push_non_empty(&mut item.publisher, &val),
                            (_, "isbn") => push_non_empty(&mut item.isbn, &val),
                            (_, "electronic-resource-num") => {
                                let doi = normalize_doi(&val);
                                if !doi.is_empty() && item.doi.is_none() {
                                    item.doi = Some(doi);
                                }
                            }
                            (_, "abstract") => push_non_empty(&mut item.abstract_text, &val),
                            (Some("related-urls"), "url") | (Some("urls"), "url") => {
                                push_non_empty(&mut item.url, &val);
                            }
                            (_, "language") => push_non_empty(&mut item.language, &val),
                            (Some("keywords"), "keyword") => {
                                current_keywords.push(val);
                            }
                            (_, "accession-num") => {
                                if item.pmid.is_none()
                                    && val.chars().all(|c| c.is_ascii_digit())
                                    && val.len() >= 5
                                {
                                    item.pmid = Some(val);
                                }
                            }
                            _ => {}
                        }
                    }
                }

                if tag == "record" {
                    if let Some(mut item) = current.take() {
                        if !current_keywords.is_empty() {
                            let mut map = match item.extra_json {
                                Value::Object(m) => m,
                                _ => Map::new(),
                            };
                            map.insert(
                                "keywords".to_string(),
                                Value::Array(
                                    current_keywords
                                        .drain(..)
                                        .map(Value::String)
                                        .collect(),
                                ),
                            );
                            item.extra_json = Value::Object(map);
                        }
                        if item.title.is_empty() {
                            item.title = "Untitled Record".to_string();
                        }
                        if item.citation_key.is_none() {
                            item.citation_key =
                                Some(generate_citation_key(&item.authors, item.year, &item.title));
                        }
                        items.push(item);
                    }
                }

                stack.pop();
                text_buf.clear();
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(CoreError::EndNoteXmlParse(format!(
                    "Invalid EndNote XML: {err}"
                )));
            }
            _ => {}
        }
        event_buf.clear();
    }

    Ok(items)
}

/// Export `ItemDraft`s to EndNote XML (`<xml><records>...</records></xml>`).
pub fn export_endnote_xml(items: &[ItemDraft]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xml>\n  <records>\n");

    for item in items {
        let (code, type_name) = item_type_to_endnote(item.item_type);
        out.push_str("    <record>\n");
        out.push_str(&format!(
            "      <ref-type name=\"{}\">{code}</ref-type>\n",
            escape_xml(type_name)
        ));

        if !item.authors.is_empty() {
            out.push_str("      <contributors>\n        <authors>\n");
            for author in &item.authors {
                let text = if let Some(lit) = author.literal.as_deref() {
                    lit.to_string()
                } else if let Some(given) = author.given.as_deref() {
                    format!("{}, {given}", author.family.as_deref().unwrap_or_default())
                } else {
                    author.family.as_deref().unwrap_or_default().to_string()
                };
                if !text.trim().is_empty() {
                    out.push_str(&format!(
                        "          <author>{}</author>\n",
                        escape_xml(text.trim())
                    ));
                }
            }
            out.push_str("        </authors>\n      </contributors>\n");
        }

        out.push_str("      <titles>\n");
        out.push_str(&format!(
            "        <title>{}</title>\n",
            escape_xml(&item.title)
        ));
        if let Some(venue) = item.venue.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!(
                "        <secondary-title>{}</secondary-title>\n",
                escape_xml(venue)
            ));
        }
        out.push_str("      </titles>\n");

        if let Some(year) = item.year {
            out.push_str(&format!(
                "      <dates>\n        <year>{year}</year>\n      </dates>\n"
            ));
        }
        if let Some(volume) = item.volume.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!(
                "      <volume>{}</volume>\n",
                escape_xml(volume)
            ));
        }
        if let Some(issue) = item.issue.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!(
                "      <number>{}</number>\n",
                escape_xml(issue)
            ));
        }
        if let Some(pages) = item.pages.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!("      <pages>{}</pages>\n", escape_xml(pages)));
        }
        if let Some(publisher) = item.publisher.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!(
                "      <publisher>{}</publisher>\n",
                escape_xml(publisher)
            ));
        }
        if let Some(isbn) = item.isbn.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!("      <isbn>{}</isbn>\n", escape_xml(isbn)));
        }
        if let Some(doi) = item.doi.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!(
                "      <electronic-resource-num>{}</electronic-resource-num>\n",
                escape_xml(doi)
            ));
        }
        if let Some(abs) = item.abstract_text.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!(
                "      <abstract>{}</abstract>\n",
                escape_xml(abs)
            ));
        }
        if let Some(lang) = item.language.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!(
                "      <language>{}</language>\n",
                escape_xml(lang)
            ));
        }
        if let Some(url) = item.url.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!(
                "      <urls>\n        <related-urls>\n          <url>{}</url>\n        </related-urls>\n      </urls>\n",
                escape_xml(url)
            ));
        }
        if let Some(keywords) = item.extra_json.get("keywords").and_then(|v| v.as_array()) {
            let valid: Vec<&str> = keywords
                .iter()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if !valid.is_empty() {
                out.push_str("      <keywords>\n");
                for kw in valid {
                    out.push_str(&format!(
                        "        <keyword>{}</keyword>\n",
                        escape_xml(kw)
                    ));
                }
                out.push_str("      </keywords>\n");
            }
        }
        out.push_str("    </record>\n");
    }

    out.push_str("  </records>\n</xml>\n");
    out
}
