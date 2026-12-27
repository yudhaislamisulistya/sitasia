use std::fmt::Write as _;

use biblatex::{Bibliography, ChunksExt, DateValue, Entry, EntryType, PermissiveType};

use crate::error::{CoreError, CoreResult};
use crate::models::{generate_citation_key, normalize_doi, Author, ItemDraft, ItemType};

fn map_biblatex_entry_type(entry_type: &EntryType) -> ItemType {
    match entry_type {
        EntryType::Article => ItemType::ArticleJournal,
        EntryType::InProceedings | EntryType::Proceedings => ItemType::PaperConference,
        EntryType::Book | EntryType::MvBook | EntryType::Collection | EntryType::MvCollection => {
            ItemType::Book
        }
        EntryType::InBook | EntryType::InCollection | EntryType::BookInBook => ItemType::Chapter,
        EntryType::Thesis | EntryType::PhdThesis | EntryType::MastersThesis => ItemType::Thesis,
        EntryType::TechReport | EntryType::Report => ItemType::Report,
        EntryType::Online => ItemType::Webpage,
        EntryType::Manual => ItemType::Report,
        EntryType::Unpublished => ItemType::Manuscript,
        EntryType::Unknown(s) if s.eq_ignore_ascii_case("conference") => ItemType::PaperConference,
        EntryType::Unknown(s) if s.eq_ignore_ascii_case("www") => ItemType::Webpage,
        _ => ItemType::Misc,
    }
}

fn map_item_type_to_bibtex(item_type: ItemType) -> &'static str {
    match item_type {
        ItemType::ArticleJournal => "article",
        ItemType::PaperConference => "inproceedings",
        ItemType::Book => "book",
        ItemType::Chapter => "incollection",
        ItemType::Thesis => "phdthesis",
        ItemType::Report => "techreport",
        ItemType::Webpage => "online",
        ItemType::Article => "article",
        ItemType::Dataset => "misc",
        ItemType::Software => "software",
        ItemType::Manuscript => "unpublished",
        ItemType::Misc => "misc",
    }
}

fn clean_chunks(chunks: &[biblatex::Spanned<biblatex::Chunk>]) -> Option<String> {
    let val = chunks.format_verbatim();
    let trimmed = val.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn convert_person(p: &biblatex::Person) -> Author {
    let family = match (p.prefix.trim(), p.name.trim()) {
        ("", n) => n.to_string(),
        (pre, n) if !n.is_empty() => format!("{pre} {n}"),
        (pre, _) => pre.to_string(),
    };
    let given = p.given_name.trim();
    Author {
        family: (!family.is_empty()).then_some(family),
        given: (!given.is_empty()).then(|| given.to_string()),
        literal: None,
        orcid: None,
    }
}

fn extract_date(entry: &Entry) -> (Option<i32>, Option<String>) {
    let Ok(PermissiveType::Typed(date)) = entry.date() else {
        return (None, None);
    };
    let dt = match date.value {
        DateValue::At(dt)
        | DateValue::After(dt)
        | DateValue::Before(dt)
        | DateValue::Between(dt, _) => dt,
    };
    let year = Some(dt.year);
    // biblatex Datetime uses 0-indexed month and day.
    let date_issued = match (dt.month, dt.day) {
        (Some(m), Some(d)) => Some(format!("{:04}-{:02}-{:02}", dt.year, m + 1, d + 1)),
        (Some(m), None) => Some(format!("{:04}-{:02}", dt.year, m + 1)),
        (None, _) => Some(format!("{:04}", dt.year)),
    };
    (year, date_issued)
}

fn extract_pages(entry: &Entry) -> Option<String> {
    match entry.pages() {
        Ok(PermissiveType::Typed(ranges)) => {
            let formatted: Vec<String> = ranges
                .into_iter()
                .map(|r| {
                    if r.start == r.end {
                        r.start.to_string()
                    } else {
                        format!("{}--{}", r.start, r.end)
                    }
                })
                .collect();
            (!formatted.is_empty()).then(|| formatted.join(", "))
        }
        Ok(PermissiveType::Chunks(chunks)) => clean_chunks(&chunks),
        Err(_) => None,
    }
}

fn extract_arxiv_id(entry: &Entry) -> Option<String> {
    let eprint = entry.eprint().ok()?;
    let trimmed = eprint.trim();
    if trimmed.is_empty() {
        return None;
    }

    let is_arxiv_type = entry
        .eprint_type()
        .ok()
        .map(|chunks| chunks.format_verbatim().eq_ignore_ascii_case("arxiv"))
        .unwrap_or(false);

    if is_arxiv_type || crate::pdf::extract_arxiv_from_text(trimmed).is_some() {
        let normalized = trimmed
            .strip_prefix("arXiv:")
            .or_else(|| trimmed.strip_prefix("arxiv:"))
            .unwrap_or(trimmed)
            .trim();
        return Some(normalized.to_string());
    }

    None
}

/// Parse a BibTeX/BibLaTeX document string into `ItemDraft` records.
pub fn parse_bibtex(input: &str) -> CoreResult<Vec<ItemDraft>> {
    let cleaned_input = input.trim_start_matches('\u{feff}');
    if cleaned_input.trim().is_empty() {
        return Ok(Vec::new());
    }

    let bibliography = Bibliography::parse(cleaned_input)
        .map_err(|e| CoreError::BibTeXParse(e.to_string()))?;

    let mut drafts = Vec::with_capacity(bibliography.len());
    for entry in bibliography.iter() {
        let item_type = map_biblatex_entry_type(&entry.entry_type);
        let title = entry
            .title()
            .ok()
            .and_then(clean_chunks)
            .unwrap_or_default();

        let authors = entry
            .author()
            .ok()
            .map(|people| people.iter().map(convert_person).collect::<Vec<_>>())
            .unwrap_or_default();

        let (year, date_issued) = extract_date(entry);

        let venue = match item_type {
            ItemType::PaperConference | ItemType::Chapter => entry
                .book_title()
                .ok()
                .and_then(clean_chunks)
                .or_else(|| entry.journal().ok().and_then(clean_chunks)),
            _ => entry
                .journal()
                .ok()
                .and_then(clean_chunks)
                .or_else(|| entry.book_title().ok().and_then(clean_chunks)),
        };

        let volume = match entry.volume() {
            Ok(PermissiveType::Typed(v)) => Some(v.to_string()),
            Ok(PermissiveType::Chunks(chunks)) => clean_chunks(&chunks),
            Err(_) => None,
        };

        let issue = entry
            .number()
            .ok()
            .and_then(clean_chunks)
            .or_else(|| entry.issue().ok().and_then(clean_chunks));

        let pages = extract_pages(entry);

        let publisher = entry
            .publisher()
            .ok()
            .map(|pubs| {
                pubs.iter()
                    .filter_map(|p| clean_chunks(p))
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .filter(|s| !s.is_empty())
            .or_else(|| entry.school().ok().and_then(clean_chunks));

        let doi = entry
            .doi()
            .ok()
            .map(|d| normalize_doi(&d))
            .filter(|d| !d.is_empty());

        let isbn = entry.isbn().ok().and_then(clean_chunks);
        let issn = entry.issn().ok().and_then(clean_chunks);
        let arxiv_id = extract_arxiv_id(entry);
        let url = entry
            .url()
            .ok()
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        let abstract_text = entry.abstract_().ok().and_then(clean_chunks);
        let language = entry.langid().ok().map(|l| match l {
            PermissiveType::Typed(lang) => format!("{lang:?}").to_ascii_lowercase(),
            PermissiveType::Chunks(chunks) => chunks.format_verbatim(),
        });

        let mut extra_map = serde_json::Map::new();
        if let Ok(kw) = entry.keywords() {
            if let Some(kw_str) = clean_chunks(kw) {
                let keywords: Vec<serde_json::Value> = kw_str
                    .split([',', ';'])
                    .map(|k| serde_json::Value::String(k.trim().to_string()))
                    .filter(|v| !v.as_str().unwrap_or_default().is_empty())
                    .collect();
                if !keywords.is_empty() {
                    extra_map.insert("keywords".to_string(), serde_json::Value::Array(keywords));
                }
            }
        }
        if let Ok(note) = entry.note() {
            if let Some(note_str) = clean_chunks(note) {
                extra_map.insert("note".to_string(), serde_json::Value::String(note_str));
            }
        }

        drafts.push(ItemDraft {
            item_type,
            citation_key: (!entry.key.trim().is_empty()).then(|| entry.key.trim().to_string()),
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
            arxiv_id,
            pmid: None,
            url,
            language,
            extra_json: serde_json::Value::Object(extra_map),
        });
    }

    Ok(drafts)
}

fn escape_bibtex_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            _ => out.push(ch),
        }
    }
    out
}

fn sanitize_bib_key(raw: &str) -> String {
    let filtered: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))
        .collect();
    if filtered.is_empty() {
        "ref".to_string()
    } else {
        filtered
    }
}

fn write_field(out: &mut String, name: &str, value: &str) {
    let trimmed = value.trim();
    if !trimmed.is_empty() {
        let _ = writeln!(out, "  {name} = {{{}}},", escape_bibtex_value(trimmed));
    }
}

/// Export `ItemDraft` records as a BibTeX string.
pub fn export_bibtex(items: &[ItemDraft]) -> String {
    let mut out = String::new();

    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let entry_type = map_item_type_to_bibtex(item.item_type);
        let raw_key = item
            .citation_key
            .as_deref()
            .filter(|k| !k.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| generate_citation_key(&item.authors, item.year, &item.title));
        let key = sanitize_bib_key(&raw_key);

        let _ = writeln!(out, "@{entry_type}{{{key},");
        write_field(&mut out, "title", &item.title);

        if !item.authors.is_empty() {
            let author_str = item
                .authors
                .iter()
                .map(|a| {
                    if a.literal.is_some() && a.family.is_none() {
                        format!("{{{}}}", escape_bibtex_value(a.family_or_literal()))
                    } else {
                        escape_bibtex_value(&a.family_first())
                    }
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" and ");
            if !author_str.is_empty() {
                let _ = writeln!(out, "  author = {{{author_str}}},");
            }
        }

        if let Some(year) = item.year {
            let _ = writeln!(out, "  year = {{{year}}},");
        }

        if let Some(venue) = &item.venue {
            let venue_field = match item.item_type {
                ItemType::PaperConference | ItemType::Chapter => "booktitle",
                _ => "journal",
            };
            write_field(&mut out, venue_field, venue);
        }

        if let Some(volume) = &item.volume {
            write_field(&mut out, "volume", volume);
        }
        if let Some(issue) = &item.issue {
            write_field(&mut out, "number", issue);
        }
        if let Some(pages) = &item.pages {
            write_field(&mut out, "pages", pages);
        }
        if let Some(publisher) = &item.publisher {
            write_field(&mut out, "publisher", publisher);
        }
        if let Some(doi) = &item.doi {
            write_field(&mut out, "doi", &normalize_doi(doi));
        }
        if let Some(isbn) = &item.isbn {
            write_field(&mut out, "isbn", isbn);
        }
        if let Some(issn) = &item.issn {
            write_field(&mut out, "issn", issn);
        }
        if let Some(arxiv) = &item.arxiv_id {
            write_field(&mut out, "eprint", arxiv);
            write_field(&mut out, "archiveprefix", "arXiv");
        }
        if let Some(url) = &item.url {
            write_field(&mut out, "url", url);
        }
        if let Some(abstract_text) = &item.abstract_text {
            write_field(&mut out, "abstract", abstract_text);
        }
        if let Some(language) = &item.language {
            write_field(&mut out, "language", language);
        }

        out.push_str("}\n");
    }

    out
}
