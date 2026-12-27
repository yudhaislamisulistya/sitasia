use std::fmt::Write as _;

use crate::error::{CoreError, CoreResult};
use crate::models::{normalize_doi, Author, ItemDraft, ItemType};

fn map_ris_type(raw: &str) -> ItemType {
    match raw.trim().to_ascii_uppercase().as_str() {
        "JOUR" | "EJOUR" | "JFULL" => ItemType::ArticleJournal,
        "CONF" | "CPAPER" => ItemType::PaperConference,
        "BOOK" | "EBOOK" | "WHOLE" => ItemType::Book,
        "CHAP" | "ECHAP" | "SER" => ItemType::Chapter,
        "THES" => ItemType::Thesis,
        "RPRT" | "STD" => ItemType::Report,
        "ELEC" | "WEB" | "BLOG" => ItemType::Webpage,
        "DATA" => ItemType::Dataset,
        "COMP" => ItemType::Software,
        "UNPB" | "MANSCPT" => ItemType::Manuscript,
        _ => ItemType::Misc,
    }
}

fn map_item_type_to_ris(item_type: ItemType) -> &'static str {
    match item_type {
        ItemType::ArticleJournal | ItemType::Article => "JOUR",
        ItemType::PaperConference => "CONF",
        ItemType::Book => "BOOK",
        ItemType::Chapter => "CHAP",
        ItemType::Thesis => "THES",
        ItemType::Report => "RPRT",
        ItemType::Webpage => "ELEC",
        ItemType::Dataset => "DATA",
        ItemType::Software => "COMP",
        ItemType::Manuscript => "UNPB",
        ItemType::Misc => "GEN",
    }
}

fn parse_ris_year_and_date(raw: &str) -> (Option<i32>, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None);
    }

    let parts: Vec<&str> = trimmed.split(['/', '-']).collect();
    let year = parts
        .first()
        .and_then(|y| y.trim().chars().take(4).collect::<String>().parse::<i32>().ok())
        .filter(|y| (1000..=3000).contains(y));

    let date_issued = if let Some(y) = year {
        let month = parts
            .get(1)
            .and_then(|m| m.trim().parse::<u32>().ok())
            .filter(|m| (1..=12).contains(m));
        let day = parts
            .get(2)
            .and_then(|d| d.trim().parse::<u32>().ok())
            .filter(|d| (1..=31).contains(d));
        match (month, day) {
            (Some(m), Some(d)) => Some(format!("{y:04}-{m:02}-{d:02}")),
            (Some(m), None) => Some(format!("{y:04}-{m:02}")),
            _ => Some(format!("{y:04}")),
        }
    } else {
        None
    };

    (year, date_issued)
}

fn split_ris_pages(pages: &str) -> (String, Option<String>) {
    let normalized = pages.replace("--", "-").replace('–', "-");
    if let Some((start, end)) = normalized.split_once('-') {
        let s = start.trim().to_string();
        let e = end.trim();
        (s, (!e.is_empty()).then(|| e.to_string()))
    } else {
        (pages.trim().to_string(), None)
    }
}

fn is_issn_like(sn: &str) -> bool {
    let cleaned: String = sn.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    cleaned.len() == 8 && sn.contains('-')
}

fn parse_ris_line(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    if bytes.len() < 5 {
        return None;
    }
    let tag_bytes = &bytes[..2];
    if !tag_bytes[0].is_ascii_alphanumeric() || !tag_bytes[1].is_ascii_alphanumeric() {
        return None;
    }
    // Standard RIS format is "XX  - value" (or occasionally "XX  -" with no trailing space).
    let rest = &line[2..];
    let after_spaces = rest.strip_prefix("  ")?;
    let value = if let Some(v) = after_spaces.strip_prefix("- ") {
        v
    } else {
        after_spaces.strip_prefix('-')?
    };
    Some((&line[..2], value.trim()))
}

#[derive(Default)]
struct RisBuilder {
    draft: ItemDraft,
    start_page: Option<String>,
    end_page: Option<String>,
    keywords: Vec<String>,
    active: bool,
    last_tag: Option<String>,
}

impl RisBuilder {
    fn apply_tag(&mut self, tag: &str, value: &str) {
        self.last_tag = Some(tag.to_string());
        match tag {
            "TY" => {
                self.active = true;
                self.draft.item_type = map_ris_type(value);
            }
            "ID" => {
                if !value.is_empty() {
                    self.draft.citation_key = Some(value.to_string());
                }
            }
            "TI" | "T1" => {
                if self.draft.title.is_empty() && !value.is_empty() {
                    self.draft.title = value.to_string();
                }
            }
            "AU" | "A1" => {
                if !value.is_empty() {
                    self.draft.authors.push(Author::from_full_name(value));
                }
            }
            "PY" | "Y1" | "DA" => {
                let (year, date_issued) = parse_ris_year_and_date(value);
                if self.draft.year.is_none() {
                    self.draft.year = year;
                }
                if let Some(d) = date_issued {
                    let should_replace = self
                        .draft
                        .date_issued
                        .as_deref()
                        .map(|cur| d.len() > cur.len())
                        .unwrap_or(true);
                    if should_replace {
                        self.draft.date_issued = Some(d);
                    }
                }
            }
            "JO" | "JF" | "T2" | "JA" => {
                if self.draft.venue.is_none() && !value.is_empty() {
                    self.draft.venue = Some(value.to_string());
                }
            }
            "VL" => {
                if !value.is_empty() {
                    self.draft.volume = Some(value.to_string());
                }
            }
            "IS" => {
                if !value.is_empty() {
                    self.draft.issue = Some(value.to_string());
                }
            }
            "SP" => {
                if !value.is_empty() {
                    self.start_page = Some(value.to_string());
                }
            }
            "EP" => {
                if !value.is_empty() {
                    self.end_page = Some(value.to_string());
                }
            }
            "PB" => {
                if !value.is_empty() {
                    self.draft.publisher = Some(value.to_string());
                }
            }
            "DO" => {
                if !value.is_empty() {
                    self.draft.doi = Some(normalize_doi(value));
                }
            }
            "SN" => {
                if !value.is_empty() {
                    if is_issn_like(value) {
                        if self.draft.issn.is_none() {
                            self.draft.issn = Some(value.to_string());
                        }
                    } else if self.draft.isbn.is_none() {
                        self.draft.isbn = Some(value.to_string());
                    }
                }
            }
            "UR" | "L2" => {
                if self.draft.url.is_none() && !value.is_empty() {
                    self.draft.url = Some(value.to_string());
                }
            }
            "AB" | "N2" => {
                if !value.is_empty() {
                    match &mut self.draft.abstract_text {
                        Some(existing) => {
                            existing.push(' ');
                            existing.push_str(value);
                        }
                        None => self.draft.abstract_text = Some(value.to_string()),
                    }
                }
            }
            "LA" => {
                if !value.is_empty() {
                    self.draft.language = Some(value.to_string());
                }
            }
            "KW" => {
                if !value.is_empty() {
                    self.keywords.push(value.to_string());
                }
            }
            _ => {}
        }
    }

    fn append_continuation(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        match self.last_tag.as_deref() {
            Some("AB") | Some("N2") => {
                if let Some(ab) = &mut self.draft.abstract_text {
                    ab.push(' ');
                    ab.push_str(trimmed);
                }
            }
            Some("TI") | Some("T1") => {
                if !self.draft.title.is_empty() {
                    self.draft.title.push(' ');
                    self.draft.title.push_str(trimmed);
                }
            }
            _ => {}
        }
    }

    fn finalize(mut self) -> ItemDraft {
        self.draft.pages = match (self.start_page, self.end_page) {
            (Some(s), Some(e)) if s != e => Some(format!("{s}-{e}")),
            (Some(s), _) => Some(s),
            (None, Some(e)) => Some(e),
            (None, None) => None,
        };

        if !self.keywords.is_empty() {
            let mut extra = match self.draft.extra_json {
                serde_json::Value::Object(map) => map,
                _ => serde_json::Map::new(),
            };
            extra.insert(
                "keywords".to_string(),
                serde_json::Value::Array(
                    self.keywords
                        .into_iter()
                        .map(serde_json::Value::String)
                        .collect(),
                ),
            );
            self.draft.extra_json = serde_json::Value::Object(extra);
        }

        self.draft
    }
}

/// Parse an RIS-formatted string into `ItemDraft` records.
pub fn parse_ris(input: &str) -> CoreResult<Vec<ItemDraft>> {
    let cleaned = input.trim_start_matches('\u{feff}');
    if cleaned.trim().is_empty() {
        return Err(CoreError::RisParse("Input is empty".to_string()));
    }

    let mut records = Vec::new();
    let mut current = RisBuilder::default();

    for raw_line in cleaned.lines() {
        let line = raw_line.trim_end_matches('\r');
        if let Some((tag, value)) = parse_ris_line(line) {
            if tag == "ER" {
                if current.active {
                    records.push(current.finalize());
                    current = RisBuilder::default();
                }
            } else {
                if tag == "TY" && current.active {
                    records.push(current.finalize());
                    current = RisBuilder::default();
                }
                current.apply_tag(tag, value);
            }
        } else if current.active {
            current.append_continuation(line);
        }
    }

    if current.active {
        records.push(current.finalize());
    }

    if records.is_empty() {
        return Err(CoreError::RisParse(
            "No valid RIS records found (missing TY  - tag)".to_string(),
        ));
    }

    Ok(records)
}

/// Export `ItemDraft` records to standard RIS format.
pub fn export_ris(items: &[ItemDraft]) -> String {
    let mut out = String::new();

    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let ris_type = map_item_type_to_ris(item.item_type);
        let _ = writeln!(out, "TY  - {ris_type}");

        if let Some(key) = &item.citation_key {
            if !key.trim().is_empty() {
                let _ = writeln!(out, "ID  - {}", key.trim());
            }
        }
        if !item.title.trim().is_empty() {
            let _ = writeln!(out, "TI  - {}", item.title.trim());
        }
        for author in &item.authors {
            let formatted = author.family_first();
            if !formatted.is_empty() {
                let _ = writeln!(out, "AU  - {formatted}");
            }
        }
        if let Some(year) = item.year {
            let _ = writeln!(out, "PY  - {year}");
        }
        if let Some(date) = &item.date_issued {
            let ris_date = date.replace('-', "/");
            let _ = writeln!(out, "DA  - {ris_date}");
        }
        if let Some(venue) = &item.venue {
            if !venue.trim().is_empty() {
                let venue_tag = match item.item_type {
                    ItemType::ArticleJournal | ItemType::Article => "JO",
                    _ => "T2",
                };
                let _ = writeln!(out, "{venue_tag}  - {}", venue.trim());
            }
        }
        if let Some(volume) = &item.volume {
            if !volume.trim().is_empty() {
                let _ = writeln!(out, "VL  - {}", volume.trim());
            }
        }
        if let Some(issue) = &item.issue {
            if !issue.trim().is_empty() {
                let _ = writeln!(out, "IS  - {}", issue.trim());
            }
        }
        if let Some(pages) = &item.pages {
            if !pages.trim().is_empty() {
                let (sp, ep) = split_ris_pages(pages);
                if !sp.is_empty() {
                    let _ = writeln!(out, "SP  - {sp}");
                }
                if let Some(ep) = ep {
                    let _ = writeln!(out, "EP  - {ep}");
                }
            }
        }
        if let Some(publisher) = &item.publisher {
            if !publisher.trim().is_empty() {
                let _ = writeln!(out, "PB  - {}", publisher.trim());
            }
        }
        if let Some(doi) = &item.doi {
            let norm = normalize_doi(doi);
            if !norm.is_empty() {
                let _ = writeln!(out, "DO  - {norm}");
            }
        }
        if let Some(isbn) = &item.isbn {
            if !isbn.trim().is_empty() {
                let _ = writeln!(out, "SN  - {}", isbn.trim());
            }
        }
        if let Some(issn) = &item.issn {
            if !issn.trim().is_empty() {
                let _ = writeln!(out, "SN  - {}", issn.trim());
            }
        }
        if let Some(url) = &item.url {
            if !url.trim().is_empty() {
                let _ = writeln!(out, "UR  - {}", url.trim());
            }
        }
        if let Some(abstract_text) = &item.abstract_text {
            if !abstract_text.trim().is_empty() {
                let _ = writeln!(out, "AB  - {}", abstract_text.trim());
            }
        }
        if let Some(language) = &item.language {
            if !language.trim().is_empty() {
                let _ = writeln!(out, "LA  - {}", language.trim());
            }
        }
        if let Some(keywords) = item.extra_json.get("keywords").and_then(|v| v.as_array()) {
            for kw in keywords {
                if let Some(s) = kw.as_str() {
                    if !s.trim().is_empty() {
                        let _ = writeln!(out, "KW  - {}", s.trim());
                    }
                }
            }
        }

        out.push_str("ER  - \n");
    }

    out
}
