use std::collections::HashSet;
use std::fmt::Write as _;

use biblatex::{Bibliography, ChunksExt, DateValue, Entry, EntryType, PermissiveType};

use crate::error::{CoreError, CoreResult};
use crate::models::{
    disambiguate_citation_key, generate_citation_key, normalize_doi, Author, ItemDraft, ItemType,
};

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

const EMPTY_KEY_SENTINEL_PREFIX: &str = "__sitasia_empty_key_";

fn advance_bibtex_entry_body(bytes: &[u8], mut i: usize, open: u8) -> usize {
    let len = bytes.len();
    let mut brace_depth: usize = if open == b'{' { 1 } else { 0 };
    let mut paren_depth: usize = if open == b'(' { 1 } else { 0 };
    let mut in_quotes = false;

    while i < len {
        let b = bytes[i];
        if b == b'\\' && i + 1 < len {
            i += 2;
            continue;
        }
        if b == b'"' && brace_depth == (if open == b'{' { 1 } else { 0 }) {
            in_quotes = !in_quotes;
        } else if !in_quotes {
            if b == b'{' {
                brace_depth += 1;
            } else if b == b'}' && brace_depth > 0 {
                brace_depth -= 1;
                if open == b'{' && brace_depth == 0 {
                    return i + 1;
                }
            } else if open == b'(' {
                if b == b'(' {
                    paren_depth += 1;
                } else if b == b')' && paren_depth > 0 {
                    paren_depth -= 1;
                    if paren_depth == 0 && brace_depth == 0 {
                        return i + 1;
                    }
                }
            }
        }
        i += 1;
    }

    i
}

/// Rewrite duplicate, empty, or missing citation keys in raw BibTeX/BibLaTeX text so every entry
/// (including Mendeley exports with `@article{,`) can be parsed without `biblatex` failing on
/// `DuplicateKey` errors.
///
/// Respects `{...}` and `(...)` entry delimiters and ignores `@` inside quoted/nested values.
pub fn deduplicate_bibtex_keys(input: &str) -> String {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut out = String::with_capacity(len + 64);
    let mut used_lower: HashSet<String> = HashSet::new();
    let mut empty_counter: usize = 0;

    while i < len {
        if bytes[i] == b'@' {
            let entry_start = i;
            let mut j = i + 1;
            while j < len && (bytes[j].is_ascii_alphabetic() || bytes[j] == b'_' || bytes[j] == b'-')
            {
                j += 1;
            }
            let entry_type = &input[i + 1..j];
            let mut k = j;
            while k < len && bytes[k].is_ascii_whitespace() {
                k += 1;
            }

            if !entry_type.is_empty() && k < len && (bytes[k] == b'{' || bytes[k] == b'(') {
                let open = bytes[k];
                let close = if open == b'{' { b'}' } else { b')' };
                let lower_type = entry_type.to_ascii_lowercase();
                let is_special = matches!(lower_type.as_str(), "comment" | "preamble" | "string");

                if !is_special {
                    // Locate entry citation key up to the first comma, '=', or entry close.
                    // Allowing whitespace/newlines handles Mendeley exports like `@article{\n  ,`.
                    let key_start = k + 1;
                    let mut p = key_start;
                    while p < len && bytes[p] != b',' && bytes[p] != b'=' && bytes[p] != close {
                        p += 1;
                    }
                    if p < len && bytes[p] == b',' {
                        let raw_key = &input[key_start..p];
                        let trimmed_key = raw_key.trim();
                        let unique_key = if trimmed_key.is_empty() {
                            empty_counter += 1;
                            let synth = format!("{EMPTY_KEY_SENTINEL_PREFIX}{empty_counter}");
                            disambiguate_citation_key(&synth, &mut used_lower)
                        } else {
                            disambiguate_citation_key(trimmed_key, &mut used_lower)
                        };
                        let lead_ws = raw_key.len() - raw_key.trim_start().len();
                        let trail_ws = raw_key.len() - raw_key.trim_end().len();
                        out.push_str(&input[entry_start..key_start]);
                        if trimmed_key.is_empty() {
                            out.push_str(&unique_key);
                        } else {
                            out.push_str(&raw_key[..lead_ws]);
                            out.push_str(&unique_key);
                            out.push_str(&raw_key[raw_key.len() - trail_ws..]);
                        }
                        out.push(',');
                        let body_start = p + 1;
                        i = advance_bibtex_entry_body(bytes, body_start, open);
                        out.push_str(&input[body_start..i]);
                        continue;
                    } else if p < len && bytes[p] == b'=' {
                        // Missing key AND comma: fields started directly after `{` (e.g. `@misc{\n title = {...}`).
                        empty_counter += 1;
                        let synth = format!("{EMPTY_KEY_SENTINEL_PREFIX}{empty_counter}");
                        let unique_key = disambiguate_citation_key(&synth, &mut used_lower);
                        out.push_str(&input[entry_start..key_start]);
                        out.push_str(&unique_key);
                        out.push(',');
                        let body_start = key_start;
                        i = advance_bibtex_entry_body(bytes, body_start, open);
                        out.push_str(&input[body_start..i]);
                        continue;
                    }
                }
            }
        }

        let ch = input[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Parse a BibTeX/BibLaTeX document string into `ItemDraft` records.
pub fn parse_bibtex(input: &str) -> CoreResult<Vec<ItemDraft>> {
    let cleaned_input = input.trim_start_matches('\u{feff}');
    if cleaned_input.trim().is_empty() {
        return Ok(Vec::new());
    }

    let normalized_input = deduplicate_bibtex_keys(cleaned_input);
    let bibliography = Bibliography::parse(&normalized_input)
        .map_err(|e| CoreError::BibTeXParse(e.to_string()))?;

    let mut drafts = Vec::with_capacity(bibliography.len());
    let mut batch_used_keys: HashSet<String> = HashSet::new();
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

        let trimmed_key = entry.key.trim();
        let citation_key = if trimmed_key.is_empty() || trimmed_key.starts_with(EMPTY_KEY_SENTINEL_PREFIX) {
            let base = generate_citation_key(&authors, year, &title);
            Some(disambiguate_citation_key(&base, &mut batch_used_keys))
        } else {
            Some(disambiguate_citation_key(trimmed_key, &mut batch_used_keys))
        };

        drafts.push(ItemDraft {
            item_type,
            citation_key,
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
