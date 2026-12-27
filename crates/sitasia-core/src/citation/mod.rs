use std::str::FromStr;
use std::sync::OnceLock;

use hayagriva::archive::{locales as archived_locales, ArchivedStyle};
use hayagriva::citationberg::{IndependentStyle, Locale, Style};
use hayagriva::types::{
    Date, EntryType as HayagrivaEntryType, FormatString, MaybeTyped, Numeric, PageRanges,
    Person, Publisher, QualifiedUrl,
};
use hayagriva::{
    BibliographyDriver, BibliographyRequest, BufWriteFormat, CitationItem, CitationRequest,
    Entry,
};
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::models::{generate_citation_key, normalize_doi, Author, ItemDraft, ItemType};

mod indonesia_styles;

/// Output format for rendered citations and bibliographies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CitationFormat {
    #[default]
    Plain,
    Html,
}

/// Desired citation mode for API consumers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CitationMode {
    InText,
    Bibliography,
}

/// Source for a CSL 1.0.2 citation style.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum StyleSource {
    BuiltIn(String),
    CustomCslXml(String),
}

/// Formatted in-text citations and bibliography entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitationResult {
    pub in_text: Vec<String>,
    pub bibliography: Vec<String>,
}

/// Return the curated list of pre-bundled core citation styles `(alias, label)`.
pub fn list_builtin_styles() -> Vec<(&'static str, &'static str)> {
    vec![
        ("apa", "APA 7th Edition"),
        ("ieee", "IEEE"),
        ("vancouver", "Vancouver (NLM)"),
        ("chicago", "Chicago Author-Date (18th ed.)"),
        ("harvard", "Harvard (Cite Them Right)"),
        ("mla", "MLA"),
        ("indonesia-author-date", "Indonesia Author-Date (Skripsi/Tesis — dkk.)"),
        ("indonesia-ieee", "Indonesia Numerik (IEEE / Jurnal SINTA)"),
    ]
}

fn cached_locales() -> &'static [Locale] {
    static LOCALES: OnceLock<Vec<Locale>> = OnceLock::new();
    LOCALES.get_or_init(archived_locales)
}

fn resolve_builtin_style(name: &str) -> CoreResult<IndependentStyle> {
    let normalized = name.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "indonesia-author-date" | "indonesia" | "skripsi" | "sinta-author-date" => {
            return IndependentStyle::from_xml(indonesia_styles::INDONESIA_AUTHOR_DATE_CSL)
                .map_err(|e| CoreError::CitationStyleParse(e.to_string()));
        }
        "indonesia-ieee" | "sinta" | "sinta-ieee" => {
            return IndependentStyle::from_xml(indonesia_styles::INDONESIA_IEEE_CSL)
                .map_err(|e| CoreError::CitationStyleParse(e.to_string()));
        }
        _ => {}
    }

    let canonical = match normalized.as_str() {
        "apa" | "apa7" | "apa-7" | "american-psychological-association" => {
            "american-psychological-association"
        }
        "ieee" | "institute-of-electrical-and-electronics-engineers" => "ieee",
        "vancouver" | "nlm" | "nlm-citation-sequence" => "vancouver",
        "chicago" | "chicago-author-date" => "chicago-author-date",
        "harvard" | "harvard-cite-them-right" => "harvard-cite-them-right",
        "mla" | "mla9" | "mla-9" | "modern-language-association" => "mla",
        other => other,
    };

    let archived = ArchivedStyle::by_name(canonical)
        .ok_or_else(|| CoreError::CitationStyleNotFound(name.to_string()))?;

    match archived.get() {
        Style::Independent(style) => Ok(style),
        Style::Dependent(dep) => Err(CoreError::CitationStyleParse(format!(
            "Style '{}' ({}) is a dependent style; provide an independent CSL style",
            name, dep.info.id
        ))),
    }
}

fn resolve_style(source: &StyleSource) -> CoreResult<IndependentStyle> {
    match source {
        StyleSource::BuiltIn(name) => resolve_builtin_style(name),
        StyleSource::CustomCslXml(xml) => IndependentStyle::from_xml(xml)
            .map_err(|e| CoreError::CitationStyleParse(e.to_string())),
    }
}

fn author_to_person(author: &Author) -> Option<Person> {
    if let Some(literal) = author.literal.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(Person {
            name: literal.to_string(),
            given_name: None,
            prefix: None,
            suffix: None,
            alias: None,
        });
    }

    let family = author.family.as_deref().map(str::trim).unwrap_or("");
    let given = author
        .given
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if family.is_empty() && given.is_none() {
        return None;
    }

    Some(Person {
        name: if !family.is_empty() {
            family.to_string()
        } else {
            given.clone().unwrap_or_default()
        },
        given_name: if !family.is_empty() { given } else { None },
        prefix: None,
        suffix: None,
        alias: None,
    })
}

fn parse_hayagriva_date(year: Option<i32>, date_issued: Option<&str>) -> Option<Date> {
    if let Some(raw) = date_issued.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(date) = Date::from_str(raw) {
            return Some(date);
        }
    }
    year.map(Date::from_year)
}

fn map_item_type_to_hayagriva(item_type: ItemType) -> HayagrivaEntryType {
    match item_type {
        ItemType::ArticleJournal | ItemType::PaperConference | ItemType::Article => {
            HayagrivaEntryType::Article
        }
        ItemType::Book => HayagrivaEntryType::Book,
        ItemType::Chapter => HayagrivaEntryType::Chapter,
        ItemType::Thesis => HayagrivaEntryType::Thesis,
        ItemType::Report => HayagrivaEntryType::Report,
        ItemType::Webpage => HayagrivaEntryType::Web,
        ItemType::Manuscript => HayagrivaEntryType::Manuscript,
        ItemType::Software => HayagrivaEntryType::Repository,
        ItemType::Dataset | ItemType::Misc => HayagrivaEntryType::Misc,
    }
}

/// Convert an `ItemDraft` into a `hayagriva::Entry`, attaching the appropriate
/// parent container entry (`Periodical`, `Proceedings`, or `Book`) so APA 7th,
/// IEEE, Vancouver, and Chicago styles render journal/conference names.
pub fn draft_to_hayagriva_entry(draft: &ItemDraft, fallback_key: &str) -> Entry {
    let key = draft
        .citation_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            let generated = generate_citation_key(&draft.authors, draft.year, &draft.title);
            if generated.is_empty() {
                fallback_key.to_string()
            } else {
                generated
            }
        });

    let mut entry = Entry::new(&key, map_item_type_to_hayagriva(draft.item_type));

    if !draft.title.trim().is_empty() {
        entry.set_title(FormatString::with_value(draft.title.trim()));
    }

    let persons: Vec<Person> = draft
        .authors
        .iter()
        .filter_map(author_to_person)
        .collect();
    if !persons.is_empty() {
        entry.set_authors(persons);
    }

    if let Some(date) = parse_hayagriva_date(draft.year, draft.date_issued.as_deref()) {
        entry.set_date(date);
    }

    if let Some(pages) = draft.pages.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let normalized_pages = pages.replace("--", "-");
        let parsed = PageRanges::from_str(&normalized_pages)
            .map(MaybeTyped::Typed)
            .unwrap_or_else(|_| MaybeTyped::String(normalized_pages));
        entry.set_page_range(parsed);
    }

    if let Some(doi) = draft.doi.as_deref().map(normalize_doi).filter(|s| !s.is_empty()) {
        entry.set_doi(doi);
    }
    if let Some(isbn) = draft.isbn.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        entry.set_isbn(isbn.to_string());
    }
    if let Some(issn) = draft.issn.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        entry.set_issn(issn.to_string());
    }
    if let Some(pmid) = draft.pmid.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        entry.set_pmid(pmid.to_string());
    }
    if let Some(arxiv) = draft.arxiv_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        entry.set_arxiv(arxiv.to_string());
    }
    if let Some(url) = draft.url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(qualified) = QualifiedUrl::from_str(url) {
            entry.set_url(qualified);
        }
    }
    if let Some(abstract_text) = draft
        .abstract_text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        entry.set_abstract_(FormatString::with_value(abstract_text));
    }

    let volume = draft
        .volume
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|v| {
            Numeric::from_str(v)
                .map(MaybeTyped::Typed)
                .unwrap_or_else(|_| MaybeTyped::String(v.to_string()))
        });
    let issue = draft
        .issue
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|i| {
            Numeric::from_str(i)
                .map(MaybeTyped::Typed)
                .unwrap_or_else(|_| MaybeTyped::String(i.to_string()))
        });
    let publisher = draft
        .publisher
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|p| Publisher::new(Some(FormatString::with_value(p)), None));

    let venue = draft
        .venue
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    match draft.item_type {
        ItemType::ArticleJournal => {
            if venue.is_some() || volume.is_some() || issue.is_some() {
                let mut parent =
                    Entry::new(&format!("{key}-periodical"), HayagrivaEntryType::Periodical);
                if let Some(v) = venue {
                    parent.set_title(FormatString::with_value(v));
                }
                if let Some(vol) = volume {
                    parent.set_volume(vol);
                }
                if let Some(iss) = issue {
                    parent.set_issue(iss);
                }
                if let Some(pub_val) = publisher {
                    parent.set_publisher(pub_val);
                }
                entry.set_parents(vec![parent]);
            } else if let Some(pub_val) = publisher {
                entry.set_publisher(pub_val);
            }
        }
        ItemType::PaperConference => {
            if venue.is_some() || volume.is_some() || issue.is_some() || publisher.is_some() {
                let mut parent =
                    Entry::new(&format!("{key}-proceedings"), HayagrivaEntryType::Proceedings);
                if let Some(v) = venue {
                    parent.set_title(FormatString::with_value(v));
                }
                if let Some(vol) = volume {
                    parent.set_volume(vol);
                }
                if let Some(iss) = issue {
                    parent.set_issue(iss);
                }
                if let Some(pub_val) = publisher {
                    parent.set_publisher(pub_val);
                }
                entry.set_parents(vec![parent]);
            }
        }
        ItemType::Chapter => {
            if venue.is_some() || publisher.is_some() || volume.is_some() {
                let mut parent = Entry::new(&format!("{key}-book"), HayagrivaEntryType::Book);
                if let Some(v) = venue {
                    parent.set_title(FormatString::with_value(v));
                }
                if let Some(vol) = volume {
                    parent.set_volume(vol);
                }
                if let Some(pub_val) = publisher {
                    parent.set_publisher(pub_val);
                }
                entry.set_parents(vec![parent]);
            }
        }
        _ => {
            if let Some(vol) = volume {
                entry.set_volume(vol);
            }
            if let Some(iss) = issue {
                entry.set_issue(iss);
            }
            if let Some(pub_val) = publisher {
                entry.set_publisher(pub_val);
            }
        }
    }

    entry
}

/// Format citations (both in-text and bibliography) for `items` using `style_source`.
pub fn format_citations(
    items: &[ItemDraft],
    style_source: &StyleSource,
    format: CitationFormat,
) -> CoreResult<CitationResult> {
    if items.is_empty() {
        return Ok(CitationResult {
            in_text: Vec::new(),
            bibliography: Vec::new(),
        });
    }

    let style = resolve_style(style_source)?;
    let locale_files = cached_locales();

    // Ensure unique keys when formatting multiple entries.
    let mut entries = Vec::with_capacity(items.len());
    for (idx, draft) in items.iter().enumerate() {
        let mut entry = draft_to_hayagriva_entry(draft, &format!("ref-{idx}"));
        if entries.iter().any(|existing: &Entry| existing.key() == entry.key()) {
            let mut renamed = draft.clone();
            renamed.citation_key = Some(format!("{}-{idx}", entry.key()));
            entry = draft_to_hayagriva_entry(&renamed, &format!("ref-{idx}"));
        }
        entries.push(entry);
    }

    let mut driver = BibliographyDriver::new();
    for entry in &entries {
        let cite_items = vec![CitationItem::with_entry(entry)];
        driver.citation(CitationRequest::from_items(cite_items, &style, locale_files));
    }

    let rendered = driver.finish(BibliographyRequest::new(&style, None, locale_files));

    let write_fmt = match format {
        CitationFormat::Plain => BufWriteFormat::Plain,
        CitationFormat::Html => BufWriteFormat::Html,
    };

    let mut in_text = Vec::with_capacity(rendered.citations.len());
    for cite in rendered.citations {
        let mut buf = String::new();
        cite.citation
            .write_buf(&mut buf, write_fmt)
            .map_err(|e| CoreError::CitationFormat(e.to_string()))?;
        in_text.push(buf.trim().to_string());
    }

    let mut bibliography = Vec::new();
    if let Some(bib) = rendered.bibliography {
        for bib_item in bib.items {
            let mut buf = String::new();
            if let Some(first_field) = bib_item.first_field {
                match first_field {
                    hayagriva::ElemChild::Text(t) => buf.push_str(&t.text),
                    hayagriva::ElemChild::Elem(e) => {
                        let _ = e.children.write_buf(&mut buf, write_fmt);
                    }
                    hayagriva::ElemChild::Markup(m) => buf.push_str(&m),
                    hayagriva::ElemChild::Link { text, .. } => buf.push_str(&text.text),
                    hayagriva::ElemChild::Transparent { .. } => {}
                }
                if !buf.ends_with(' ') {
                    buf.push(' ');
                }
            }
            bib_item
                .content
                .write_buf(&mut buf, write_fmt)
                .map_err(|e| CoreError::CitationFormat(e.to_string()))?;
            bibliography.push(buf.trim().to_string());
        }
    }

    Ok(CitationResult {
        in_text,
        bibliography,
    })
}
