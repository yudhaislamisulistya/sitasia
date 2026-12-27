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

const KNOWN_BIBTEX_TYPES: &[&str] = &[
    "article",
    "book",
    "booklet",
    "conference",
    "inbook",
    "incollection",
    "inproceedings",
    "manual",
    "mastersthesis",
    "misc",
    "phdthesis",
    "proceedings",
    "techreport",
    "unpublished",
    "online",
    "electronic",
    "www",
    "thesis",
    "report",
    "dataset",
    "software",
    "patent",
    "periodical",
    "collection",
    "reference",
    "mvbook",
    "mvcollection",
    "bookinbook",
    "suppbook",
    "suppcollection",
    "suppperiodical",
    "artwork",
    "audio",
    "bibnote",
    "commentary",
    "image",
    "jurisdiction",
    "legislation",
    "legal",
    "letter",
    "movie",
    "music",
    "performance",
    "review",
    "standard",
    "video",
];

fn detect_line_entry_header(line: &str) -> Option<&str> {
    let trimmed = line.trim_start().trim_start_matches('\u{feff}');
    let rest = trimmed.strip_prefix('@')?;
    let mut end = 0usize;
    for (idx, ch) in rest.char_indices() {
        if ch.is_ascii_alphabetic() || ch == '_' || ch == '-' {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    let entry_type = &rest[..end];
    let after = rest[end..].trim_start();
    if !(after.starts_with('{') || after.starts_with('(')) {
        return None;
    }
    let lower = entry_type.to_ascii_lowercase();
    if matches!(lower.as_str(), "string" | "preamble" | "comment")
        || KNOWN_BIBTEX_TYPES.contains(&lower.as_str())
    {
        return Some(entry_type);
    }
    None
}

/// Split raw BibTeX text into `(strings_preamble, entry_chunks)` by matching line-start
/// `@<known_type>{` / `@<known_type>(` headers so a single unclosed brace cannot swallow
/// the rest of a large Mendeley export.
fn split_bibtex_entries(input: &str) -> (String, Vec<String>) {
    let mut preamble = String::new();
    let mut entries: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_special = false;

    for line in input.split_inclusive('\n') {
        if let Some(entry_type) = detect_line_entry_header(line) {
            let trimmed_prev = current.trim();
            if !trimmed_prev.is_empty() {
                if in_special {
                    preamble.push_str(&current);
                    preamble.push('\n');
                } else {
                    entries.push(current);
                }
            }
            current = String::from(line);
            let lower = entry_type.to_ascii_lowercase();
            in_special = matches!(lower.as_str(), "string" | "preamble" | "comment");
        } else {
            current.push_str(line);
        }
    }

    if !current.trim().is_empty() {
        if in_special {
            preamble.push_str(&current);
            preamble.push('\n');
        } else {
            entries.push(current);
        }
    }

    (preamble, entries)
}

/// Balance unescaped `{` and `}` within a single entry chunk and normalize empty/duplicate keys.
/// Returns `(balanced_chunk, had_brace_fix)`.
fn balance_bibtex_chunk(
    raw_chunk: &str,
    used_lower: &mut HashSet<String>,
    empty_counter: &mut usize,
) -> (String, bool) {
    let mut chunk = raw_chunk.trim().to_string();
    let bytes = chunk.as_bytes();

    // Ensure the entry key header is valid & unique before balancing braces
    if let Some(open_pos) = chunk.find(['{', '(']) {
        let open = bytes[open_pos];
        let close = if open == b'{' { b'}' } else { b')' };
        let key_start = open_pos + 1;
        let mut p = key_start;
        while p < bytes.len() && bytes[p] != b',' && bytes[p] != b'=' && bytes[p] != close {
            p += 1;
        }
        if p < bytes.len() && bytes[p] == b',' {
            let trimmed_key = chunk[key_start..p].trim();
            let unique_key = if trimmed_key.is_empty() {
                *empty_counter += 1;
                let synth = format!("{EMPTY_KEY_SENTINEL_PREFIX}{empty_counter}");
                disambiguate_citation_key(&synth, used_lower)
            } else {
                disambiguate_citation_key(trimmed_key, used_lower)
            };
            chunk = format!(
                "{}{unique_key},{}",
                &chunk[..key_start],
                &chunk[p + 1..]
            );
        } else if p < bytes.len() && bytes[p] == b'=' {
            *empty_counter += 1;
            let synth = format!("{EMPTY_KEY_SENTINEL_PREFIX}{empty_counter}");
            let unique_key = disambiguate_citation_key(&synth, used_lower);
            chunk = format!(
                "{}{unique_key},{}",
                &chunk[..key_start],
                &chunk[key_start..]
            );
        }
    }

    // Balance unescaped curly braces
    let mut depth: i64 = 0;
    let mut had_brace_fix = false;
    let cb = chunk.as_bytes();
    let mut i = 0usize;
    let mut cleaned = String::with_capacity(chunk.len() + 8);
    while i < cb.len() {
        if cb[i] == b'\\' && i + 1 < cb.len() {
            let ch_len = chunk[i + 1..].chars().next().map_or(1, char::len_utf8);
            cleaned.push_str(&chunk[i..i + 1 + ch_len]);
            i += 1 + ch_len;
            continue;
        }
        if cb[i] == b'{' {
            depth += 1;
            cleaned.push('{');
        } else if cb[i] == b'}' {
            if depth > 0 {
                depth -= 1;
                cleaned.push('}');
            } else {
                had_brace_fix = true;
            }
        } else {
            let ch = chunk[i..].chars().next().unwrap_or('\0');
            cleaned.push(ch);
            i += ch.len_utf8();
            continue;
        }
        i += 1;
    }

    while depth > 0 {
        cleaned.push('}');
        depth -= 1;
        had_brace_fix = true;
    }

    (cleaned, had_brace_fix)
}

fn map_raw_type_str_to_item_type(raw_type: &str) -> ItemType {
    match raw_type.to_ascii_lowercase().as_str() {
        "article" => ItemType::ArticleJournal,
        "inproceedings" | "proceedings" | "conference" => ItemType::PaperConference,
        "book" | "mvbook" | "collection" | "mvcollection" => ItemType::Book,
        "inbook" | "incollection" | "bookinbook" => ItemType::Chapter,
        "thesis" | "phdthesis" | "mastersthesis" => ItemType::Thesis,
        "techreport" | "report" | "manual" => ItemType::Report,
        "online" | "www" | "electronic" => ItemType::Webpage,
        "dataset" => ItemType::Dataset,
        "software" => ItemType::Software,
        "unpublished" => ItemType::Manuscript,
        _ => ItemType::Misc,
    }
}

fn split_authors_lenient(raw: &str) -> Vec<Author> {
    raw.split(" and ")
        .map(|s| s.trim().trim_matches(|c| c == '{' || c == '}').trim())
        .filter(|s| !s.is_empty())
        .map(|person| {
            if let Some((last, first)) = person.split_once(',') {
                let family = last.trim();
                let given = first.trim();
                Author {
                    family: (!family.is_empty()).then(|| family.to_string()),
                    given: (!given.is_empty()).then(|| given.to_string()),
                    literal: None,
                    orcid: None,
                }
            } else {
                let parts: Vec<&str> = person.split_whitespace().collect();
                if parts.len() == 1 {
                    Author {
                        family: Some(parts[0].to_string()),
                        given: None,
                        literal: None,
                        orcid: None,
                    }
                } else {
                    let family = parts[parts.len() - 1].to_string();
                    let given = parts[..parts.len() - 1].join(" ");
                    Author {
                        family: Some(family),
                        given: (!given.is_empty()).then_some(given),
                        literal: None,
                        orcid: None,
                    }
                }
            }
        })
        .collect()
}

fn parse_single_bibtex_entry_lenient(
    chunk: &str,
    batch_used_keys: &mut HashSet<String>,
) -> Option<ItemDraft> {
    let trimmed = chunk.trim();
    let after_at = trimmed.strip_prefix('@')?;
    let open_pos = after_at.find(['{', '('])?;
    let raw_type = after_at[..open_pos].trim();
    if raw_type.is_empty() {
        return None;
    }

    let mut body = &after_at[open_pos + 1..];
    if body.ends_with('}') || body.ends_with(')') {
        body = &body[..body.len() - 1];
    }

    // Read citation key up to first comma (if it precedes '=')
    let first_comma = body.find(',');
    let first_eq = body.find('=');
    let (raw_key, fields_src) = match (first_comma, first_eq) {
        (Some(c), Some(e)) if c < e => (body[..c].trim(), &body[c + 1..]),
        (Some(c), None) => (body[..c].trim(), &body[c + 1..]),
        _ => ("", body),
    };

    let mut fields = std::collections::HashMap::<String, String>::new();
    let bytes = fields_src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
        {
            i += 1;
        }
        let name = fields_src[name_start..i].trim().to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if name.is_empty() || i >= bytes.len() || bytes[i] != b'=' {
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b',' {
                i += 1;
            }
            continue;
        }
        i += 1; // skip '='
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        let value = if bytes[i] == b'{' {
            i += 1;
            let start = i;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'{' {
                    depth += 1;
                } else if bytes[i] == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                // Guard against Mendeley unclosed brace inside abstract/title swallowing next field line
                if bytes[i] == b'\n' && depth > 0 {
                    let rest = &fields_src[i + 1..];
                    if looks_like_bibtex_field_line(rest) && !braces_close_before_next_field(rest, depth) {
                        break;
                    }
                }
                i += 1;
            }
            let val = fields_src[start..i].trim().trim_end_matches(',').trim().to_string();
            if i < bytes.len() && bytes[i] == b'}' {
                i += 1;
            }
            val
        } else if bytes[i] == b'"' {
            i += 1;
            let start = i;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    break;
                }
                i += 1;
            }
            let val = fields_src[start..i].trim().to_string();
            if i < bytes.len() {
                i += 1;
            }
            val
        } else {
            let start = i;
            while i < bytes.len() && bytes[i] != b',' && bytes[i] != b'\n' && bytes[i] != b'}' {
                i += 1;
            }
            fields_src[start..i].trim().to_string()
        };

        if !value.is_empty() {
            fields.entry(name).or_insert(value);
        }
    }

    let get = |k: &str| fields.get(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let title = get("title").unwrap_or_default();
    let authors = get("author")
        .map(|a| split_authors_lenient(&a))
        .unwrap_or_default();
    let doi = get("doi").map(|d| normalize_doi(&d)).filter(|d| !d.is_empty());
    let url = get("url");

    if title.is_empty() && authors.is_empty() && doi.is_none() && url.is_none() {
        return None;
    }

    let year = get("year").or_else(|| get("date")).and_then(|s| {
        s.chars()
            .collect::<String>()
            .split(|c: char| !c.is_ascii_digit())
            .find(|tok| tok.len() == 4)
            .and_then(|y| y.parse::<i32>().ok())
    });
    let date_issued = year.map(|y| format!("{y:04}"));
    let item_type = map_raw_type_str_to_item_type(raw_type);
    let venue = match item_type {
        ItemType::PaperConference | ItemType::Chapter => {
            get("booktitle").or_else(|| get("journal"))
        }
        _ => get("journal").or_else(|| get("booktitle")),
    };

    let mut extra_map = serde_json::Map::new();
    if let Some(kw_str) = get("keywords") {
        let keywords: Vec<serde_json::Value> = kw_str
            .split([',', ';'])
            .map(|k| serde_json::Value::String(k.trim().to_string()))
            .filter(|v| !v.as_str().unwrap_or_default().is_empty())
            .collect();
        if !keywords.is_empty() {
            extra_map.insert("keywords".to_string(), serde_json::Value::Array(keywords));
        }
    }
    if let Some(note_str) = get("note") {
        extra_map.insert("note".to_string(), serde_json::Value::String(note_str));
    }

    let citation_key = if raw_key.is_empty() || raw_key.starts_with(EMPTY_KEY_SENTINEL_PREFIX) {
        let base = generate_citation_key(&authors, year, &title);
        Some(disambiguate_citation_key(&base, batch_used_keys))
    } else {
        Some(disambiguate_citation_key(raw_key, batch_used_keys))
    };

    Some(ItemDraft {
        item_type,
        citation_key,
        title,
        abstract_text: get("abstract"),
        authors,
        year,
        date_issued,
        venue,
        volume: get("volume"),
        issue: get("number").or_else(|| get("issue")),
        pages: get("pages"),
        publisher: get("publisher").or_else(|| get("school")),
        doi,
        isbn: get("isbn"),
        issn: get("issn"),
        arxiv_id: get("eprint").and_then(|e| {
            crate::pdf::extract_arxiv_from_text(&e).or_else(|| {
                let is_arxiv = get("eprinttype")
                    .map(|t| t.eq_ignore_ascii_case("arxiv"))
                    .unwrap_or(false);
                is_arxiv.then(|| e.trim().to_string())
            })
        }),
        pmid: None,
        url,
        language: get("langid").or_else(|| get("language")),
        extra_json: serde_json::Value::Object(extra_map),
    })
}

fn entry_to_draft(entry: &Entry, batch_used_keys: &mut HashSet<String>) -> ItemDraft {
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
        Some(disambiguate_citation_key(&base, batch_used_keys))
    } else {
        Some(disambiguate_citation_key(trimmed_key, batch_used_keys))
    };

    ItemDraft {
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
    }
}

fn looks_like_bibtex_field_line(rest: &str) -> bool {
    let line = rest.lines().next().unwrap_or("").trim_start();
    let mut end = 0usize;
    for (idx, ch) in line.char_indices() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return false;
    }
    let name = line[..end].to_ascii_lowercase();
    let after = line[end..].trim_start();
    let is_known_field = matches!(
        name.as_str(),
        "title"
            | "author"
            | "editor"
            | "year"
            | "date"
            | "month"
            | "journal"
            | "journaltitle"
            | "booktitle"
            | "volume"
            | "number"
            | "issue"
            | "pages"
            | "publisher"
            | "school"
            | "institution"
            | "doi"
            | "isbn"
            | "issn"
            | "url"
            | "abstract"
            | "keywords"
            | "note"
            | "file"
            | "eprint"
            | "eprinttype"
            | "language"
            | "langid"
            | "pmid"
            | "arxiv"
    );
    is_known_field && after.starts_with('=')
}

fn braces_close_before_next_field(rest: &str, start_depth: usize) -> bool {
    let mut depth = start_depth;
    let bytes = rest.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == b'{' {
            depth += 1;
        } else if bytes[i] == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return true;
            }
        } else if bytes[i] == b'\n' && looks_like_bibtex_field_line(&rest[i + 1..]) {
            return false;
        }
        i += 1;
    }
    false
}

fn backfill_missing_fields_from_lenient(draft: &mut ItemDraft, raw_chunk: &str) {
    let mut dummy_keys = HashSet::new();
    let Some(lenient) = parse_single_bibtex_entry_lenient(raw_chunk, &mut dummy_keys) else {
        return;
    };
    if draft.title.trim().is_empty() && !lenient.title.trim().is_empty() {
        draft.title = lenient.title;
    }
    if draft.authors.is_empty() && !lenient.authors.is_empty() {
        draft.authors = lenient.authors;
    }
    if draft.year.is_none() {
        draft.year = lenient.year;
        draft.date_issued = lenient.date_issued;
    }
    if draft.venue.is_none() {
        draft.venue = lenient.venue;
    }
    if draft.volume.is_none() {
        draft.volume = lenient.volume;
    }
    if draft.issue.is_none() {
        draft.issue = lenient.issue;
    }
    if draft.pages.is_none() {
        draft.pages = lenient.pages;
    }
    if draft.doi.is_none() {
        draft.doi = lenient.doi;
    }
    if draft.url.is_none() {
        draft.url = lenient.url;
    }
    if draft.isbn.is_none() {
        draft.isbn = lenient.isbn;
    }
    if draft.issn.is_none() {
        draft.issn = lenient.issn;
    }
    if draft.publisher.is_none() {
        draft.publisher = lenient.publisher;
    }
}

fn parse_bibtex_resilient(input: &str, first_err: String) -> CoreResult<Vec<ItemDraft>> {
    let (preamble, raw_entries) = split_bibtex_entries(input);
    let mut drafts = Vec::with_capacity(raw_entries.len());
    let mut used_lower: HashSet<String> = HashSet::new();
    let mut batch_used_keys: HashSet<String> = HashSet::new();
    let mut empty_counter = 0usize;

    let mut prepared: Vec<(String, String, bool)> = Vec::with_capacity(raw_entries.len());
    for raw in raw_entries {
        let (balanced, had_fix) = balance_bibtex_chunk(&raw, &mut used_lower, &mut empty_counter);
        prepared.push((raw, balanced, had_fix));
    }

    let has_preamble = !preamble.trim().is_empty();
    const BATCH_SIZE: usize = 200;
    for batch in prepared.chunks(BATCH_SIZE) {
        let mut combined = String::new();
        if has_preamble {
            combined.push_str(&preamble);
            combined.push('\n');
        }
        for (_, balanced, _) in batch {
            combined.push_str(balanced);
            combined.push('\n');
        }

        if let Ok(bib) = Bibliography::parse(&combined) {
            if bib.len() == batch.len() {
                for (entry, (raw, _, had_fix)) in bib.iter().zip(batch.iter()) {
                    let mut draft = entry_to_draft(entry, &mut batch_used_keys);
                    if *had_fix
                        || draft.doi.is_none()
                        || draft.year.is_none()
                        || draft.venue.is_none()
                    {
                        backfill_missing_fields_from_lenient(&mut draft, raw);
                    }
                    drafts.push(draft);
                }
                continue;
            }
        }

        // Batch failed or entry count mismatched -> isolate per entry
        for (raw, balanced, had_fix) in batch {
            let candidate = if has_preamble {
                format!("{preamble}\n{balanced}")
            } else {
                balanced.clone()
            };
            if let Ok(bib) = Bibliography::parse(&candidate) {
                if !bib.is_empty() {
                    for entry in bib.iter() {
                        let mut draft = entry_to_draft(entry, &mut batch_used_keys);
                        if *had_fix
                            || draft.doi.is_none()
                            || draft.year.is_none()
                            || draft.venue.is_none()
                        {
                            backfill_missing_fields_from_lenient(&mut draft, raw);
                        }
                        drafts.push(draft);
                    }
                    continue;
                }
            }
            if let Some(lenient) = parse_single_bibtex_entry_lenient(raw, &mut batch_used_keys) {
                drafts.push(lenient);
            }
        }
    }

    if drafts.is_empty() {
        Err(CoreError::BibTeXParse(first_err))
    } else {
        Ok(drafts)
    }
}

/// Parse a BibTeX/BibLaTeX document string into `ItemDraft` records.
/// Uses strict whole-file parsing first, then falls back to fault-tolerant per-entry
/// recovery for large Mendeley exports containing unmatched braces or truncated EOF entries.
pub fn parse_bibtex(input: &str) -> CoreResult<Vec<ItemDraft>> {
    let cleaned_input = input.trim_start_matches('\u{feff}');
    if cleaned_input.trim().is_empty() {
        return Ok(Vec::new());
    }

    let normalized_input = deduplicate_bibtex_keys(cleaned_input);
    match Bibliography::parse(&normalized_input) {
        Ok(bibliography) => {
            let mut drafts = Vec::with_capacity(bibliography.len());
            let mut batch_used_keys: HashSet<String> = HashSet::new();
            for entry in bibliography.iter() {
                drafts.push(entry_to_draft(entry, &mut batch_used_keys));
            }
            Ok(drafts)
        }
        Err(err) => parse_bibtex_resilient(cleaned_input, err.to_string()),
    }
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
