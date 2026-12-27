use std::str::FromStr;
use std::sync::OnceLock;

use hayagriva::archive::{locales as archived_locales, ArchivedStyle};
use hayagriva::citationberg::{taxonomy::Locator, IndependentStyle, Locale, LocaleCode, Style};
use hayagriva::types::{
    Date, EntryType as HayagrivaEntryType, FormatString, MaybeTyped, Numeric, PageRanges,
    Person, Publisher, QualifiedUrl,
};
use hayagriva::{
    BibliographyDriver, BibliographyRequest, BufWriteFormat, CitationItem, CitationRequest,
    CitePurpose, Entry, LocatorPayload, SpecificLocator,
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

/// A single item reference inside an in-text citation cluster (supports
/// multi-paper citations such as `(Smith, 2020; Lee, 2022)` or `[2]–[4]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CitationClusterEntry {
    /// 0-based index into the `items` slice.
    pub index: usize,
    #[serde(default)]
    pub locator: Option<String>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
    #[serde(default)]
    pub suppress_author: bool,
}

/// Return the curated list of pre-bundled CSL 1.0.2 citation styles `(alias, label)`.
///
/// The 8 core/Indonesian styles appear first for quick discovery, followed by
/// every remaining academic style embedded in `hayagriva`'s archive.
pub fn list_builtin_styles() -> Vec<(&'static str, &'static str)> {
    const PINNED_CANONICAL: &[&str] = &[
        "american-psychological-association",
        "ieee",
        "vancouver",
        "chicago-author-date",
        "harvard-cite-them-right",
        "mla",
    ];

    let mut styles = vec![
        ("apa", "APA 7th Edition"),
        ("ieee", "IEEE"),
        ("vancouver", "Vancouver (NLM)"),
        ("chicago", "Chicago Author-Date (17th/18th ed.)"),
        ("harvard", "Harvard (Cite Them Right)"),
        ("mla", "MLA 9th Edition"),
        ("indonesia-author-date", "Indonesia Author-Date (Skripsi/Tesis — dkk.)"),
        ("indonesia-ieee", "Indonesia Numerik (IEEE / Jurnal SINTA)"),
        ("latex-bibtex", "LaTeX (\\cite{} + BibTeX)"),
        ("latex-bibitem", "LaTeX (\\cite{} + \\bibitem)"),
    ];

    for archived in ArchivedStyle::all() {
        let Some(&canonical) = archived.names().first() else {
            continue;
        };
        if PINNED_CANONICAL.contains(&canonical) {
            continue;
        }
        styles.push((canonical, archived.display_name()));
    }

    styles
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
        "acm" => "association-for-computing-machinery",
        "ama" => "american-medical-association",
        "acs" => "american-chemical-society",
        "asa" => "american-sociological-association",
        "aip" => "american-institute-of-physics",
        "aps" => "american-physics-society",
        "springer-lncs" | "lncs" => "springer-lecture-notes-in-computer-science",
        "elsevier" => "elsevier-harvard",
        "mdpi" => "multidisciplinary-digital-publishing-institute",
        "plos" => "public-library-of-science",
        "turabian" => "turabian-author-date",
        "iso690" => "iso-690-author-date",
        "abnt" => "associacao-brasileira-de-normas-tecnicas",
        "rsc" => "royal-society-of-chemistry",
        "bmj" => "british-medical-journal",
        "lancet" => "the-lancet",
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

fn has_single_outer_pair(s: &str, open: char, close: char) -> bool {
    if !s.starts_with(open) || !s.ends_with(close) {
        return false;
    }
    let mut depth = 0i32;
    let last_idx = s.len().saturating_sub(close.len_utf8());
    for (idx, ch) in s.char_indices() {
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 && idx < last_idx {
                return false;
            }
        }
    }
    depth == 0
}

fn splice_cluster_affixes(raw: String, prefix: Option<&str>, suffix: Option<&str>) -> String {
    let pref = prefix.map(str::trim).filter(|s| !s.is_empty());
    let suff = suffix.map(str::trim).filter(|s| !s.is_empty());
    if pref.is_none() && suff.is_none() {
        return raw;
    }

    let pref_text = pref
        .map(|p| {
            if p.ends_with(char::is_whitespace) {
                p.to_string()
            } else {
                format!("{p} ")
            }
        })
        .unwrap_or_default();
    let suff_text = suff
        .map(|s| {
            if s.starts_with(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '.' | ':')) {
                s.to_string()
            } else {
                format!(", {s}")
            }
        })
        .unwrap_or_default();

    let trimmed = raw.trim();
    if has_single_outer_pair(trimmed, '(', ')') {
        let inner = &trimmed[1..trimmed.len() - 1];
        return format!("({pref_text}{inner}{suff_text})");
    }
    if has_single_outer_pair(trimmed, '[', ']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        return format!("[{pref_text}{inner}{suff_text}]");
    }
    format!("{pref_text}{trimmed}{suff_text}")
}

fn build_unique_entries(items: &[ItemDraft]) -> Vec<Entry> {
    let mut entries = Vec::with_capacity(items.len());
    for (idx, draft) in items.iter().enumerate() {
        let mut entry = draft_to_hayagriva_entry(draft, &format!("ref-{idx}"));
        if entries
            .iter()
            .any(|existing: &Entry| existing.key() == entry.key())
        {
            let mut renamed = draft.clone();
            renamed.citation_key = Some(format!("{}-{idx}", entry.key()));
            entry = draft_to_hayagriva_entry(&renamed, &format!("ref-{idx}"));
        }
        entries.push(entry);
    }
    entries
}

/// Format multi-paper document citation clusters (preserving document-wide
/// numbering, disambiguation, locators, affixes, and locale override).
pub fn format_citation_clusters(
    items: &[ItemDraft],
    clusters: &[Vec<CitationClusterEntry>],
    style_source: &StyleSource,
    format: CitationFormat,
    locale_override: Option<&str>,
) -> CoreResult<CitationResult> {
    if items.is_empty() || clusters.is_empty() {
        return Ok(CitationResult {
            in_text: Vec::new(),
            bibliography: Vec::new(),
        });
    }

    if let StyleSource::BuiltIn(name) = style_source {
        let lower = name.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "latex" | "latex-bibtex" | "latex-bibitem" | "tex") {
            let keys: Vec<String> = items
                .iter()
                .enumerate()
                .map(|(idx, item)| {
                    item.citation_key
                        .as_deref()
                        .map(str::trim)
                        .filter(|k| !k.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| {
                            let g = generate_citation_key(&item.authors, item.year, &item.title);
                            if g.is_empty() {
                                format!("ref{}", idx + 1)
                            } else {
                                g
                            }
                        })
                })
                .collect();

            let in_text: Vec<String> = clusters
                .iter()
                .map(|cluster| {
                    let ckeys: Vec<&str> = cluster
                        .iter()
                        .filter_map(|e| keys.get(e.index).map(String::as_str))
                        .collect();
                    if ckeys.is_empty() {
                        return String::new();
                    }
                    if cluster.len() == 1 {
                        if let Some(loc) = cluster[0]
                            .locator
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            return format!("\\cite[p.~{loc}]{{{}}}", ckeys[0]);
                        }
                    }
                    format!("\\cite{{{}}}", ckeys.join(","))
                })
                .collect();

            let bibliography: Vec<String> = if lower == "latex-bibitem" {
                items
                    .iter()
                    .enumerate()
                    .map(|(idx, item)| {
                        let mut draft = item.clone();
                        draft.citation_key = Some(keys[idx].clone());
                        crate::parsers::format_latex_bibitem(&draft)
                    })
                    .collect()
            } else {
                items
                    .iter()
                    .enumerate()
                    .map(|(idx, item)| {
                        let mut draft = item.clone();
                        draft.citation_key = Some(keys[idx].clone());
                        crate::parsers::export_bibtex(&[draft])
                    })
                    .collect()
            };

            return Ok(CitationResult {
                in_text,
                bibliography,
            });
        }
    }

    let style = resolve_style(style_source)?;
    let locale_files = cached_locales();
    let locale = locale_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| LocaleCode(s.to_string()));

    let entries = build_unique_entries(items);
    let mut driver = BibliographyDriver::new();
    let mut active_clusters: Vec<&[CitationClusterEntry]> = Vec::with_capacity(clusters.len());

    for cluster in clusters {
        let cite_items: Vec<CitationItem<'_, Entry>> = cluster
            .iter()
            .filter_map(|entry_cfg| {
                let entry = entries.get(entry_cfg.index)?;
                let locator = entry_cfg
                    .locator
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|loc| SpecificLocator(Locator::Page, LocatorPayload::Str(loc)));
                let purpose = if entry_cfg.suppress_author {
                    Some(CitePurpose::Year)
                } else {
                    None
                };
                Some(CitationItem::new(
                    entry,
                    locator,
                    locale.clone(),
                    false,
                    purpose,
                ))
            })
            .collect();
        if !cite_items.is_empty() {
            driver.citation(CitationRequest::new(
                cite_items,
                &style,
                locale.clone(),
                locale_files,
                None,
            ));
            active_clusters.push(cluster.as_slice());
        }
    }

    let is_id_locale = locale
        .as_ref()
        .is_some_and(|l| l.0.to_ascii_lowercase().starts_with("id"))
        || matches!(style_source, StyleSource::BuiltIn(name) if name.to_ascii_lowercase().starts_with("indonesia"));

    let rendered = driver.finish(BibliographyRequest::new(&style, locale, locale_files));

    let write_fmt = match format {
        CitationFormat::Plain => BufWriteFormat::Plain,
        CitationFormat::Html => BufWriteFormat::Html,
    };

    let mut in_text = Vec::with_capacity(rendered.citations.len());
    for (idx, cite) in rendered.citations.into_iter().enumerate() {
        let mut buf = String::new();
        cite.citation
            .write_buf(&mut buf, write_fmt)
            .map_err(|e| CoreError::CitationFormat(e.to_string()))?;
        let mut trimmed = buf.trim().to_string();
        let meta = active_clusters.get(idx).copied().unwrap_or(&[]);
        if meta.len() == 1 && meta[0].suppress_author {
            if let Some(loc) = meta[0]
                .locator
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if !trimmed.contains(loc) {
                    let page_label = if is_id_locale {
                        "hal."
                    } else if loc.contains('-') || loc.contains('–') {
                        "pp."
                    } else {
                        "p."
                    };
                    trimmed = format!("{trimmed}, {page_label} {loc}");
                }
            }
            if !trimmed.starts_with('(') && !trimmed.starts_with('[') {
                trimmed = format!("({trimmed})");
            }
        }
        let prefix = meta.first().and_then(|c| c.prefix.as_deref());
        let suffix = meta.last().and_then(|c| c.suffix.as_deref());
        in_text.push(splice_cluster_affixes(trimmed, prefix, suffix));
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
    let clusters: Vec<Vec<CitationClusterEntry>> = (0..items.len())
        .map(|index| {
            vec![CitationClusterEntry {
                index,
                ..Default::default()
            }]
        })
        .collect();
    format_citation_clusters(items, &clusters, style_source, format, None)
}
