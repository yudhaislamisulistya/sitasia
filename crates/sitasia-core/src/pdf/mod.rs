use std::io::Read;
use std::sync::OnceLock;

use lopdf::content::Content;
use lopdf::{Document, Object, ObjectId};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{CoreError, CoreResult};
use crate::models::normalize_doi;

/// Result of inspecting and extracting text and metadata hints from a PDF file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfExtraction {
    pub sha256_hash: String,
    pub page_count: u32,
    pub extracted_text: String,
    pub detected_doi: Option<String>,
    pub detected_arxiv_id: Option<String>,
    pub title_hint: Option<String>,
    pub author_hint: Option<String>,
    pub year_hint: Option<i32>,
    pub venue_hint: Option<String>,
}

#[derive(Debug, Default)]
struct XmpMetadata {
    title: Option<String>,
    author: Option<String>,
    doi: Option<String>,
    arxiv_id: Option<String>,
    year: Option<i32>,
    venue: Option<String>,
}

/// Compute lowercase hex SHA-256 digest of a byte slice.
pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// Stream-compute lowercase hex SHA-256 digest from any `Read` source.
pub fn sha256_reader<R: Read>(mut reader: R) -> CoreResult<String> {
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn doi_text_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?i)\b(10\.\d{4,9}/[^\s"'<>\]\}]+)"#).expect("valid DOI text regex")
    })
}

fn arxiv_text_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:arxiv\s*:\s*|arxiv\.org/abs/)(\d{4}\.\d{4,5}(?:v\d+)?|[a-z\-]+(?:\.[A-Z]{2})?/\d{7}(?:v\d+)?)")
            .expect("valid arXiv text regex")
    })
}

fn year_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b(19\d{2}|20\d{2})\b").expect("valid year regex"))
}

fn contextual_year_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:copyright|©|published|available online|accepted|volume|\bvol\.?)\D{0,24}\b(19\d{2}|20\d{2})\b",
        )
        .expect("valid contextual year regex")
    })
}

/// Extract the first plausible DOI found in arbitrary text (normalized lowercase).
pub fn extract_doi_from_text(text: &str) -> Option<String> {
    let m = doi_text_regex().find(text)?;
    let normalized = normalize_doi(m.as_str());
    (!normalized.is_empty()).then_some(normalized)
}

/// Extract the first arXiv identifier found in arbitrary text.
pub fn extract_arxiv_from_text(text: &str) -> Option<String> {
    let caps = arxiv_text_regex().captures(text)?;
    caps.get(1).map(|m| m.as_str().trim().to_string())
}

/// Return `true` if a candidate PDF title looks like garbage (placeholder, filename, UUID, hash, or ID).
pub fn is_garbage_pdf_title(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.len() < 6 {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "untitled"
            | "document"
            | "untitled document"
            | "new document"
            | "microsoft word"
            | "full text"
            | "article"
            | "manuscript"
            | "download"
    ) {
        return true;
    }
    if lower.starts_with("microsoft word -")
        || lower.starts_with("microsoft powerpoint -")
        || lower.starts_with("1-s2.0-")
        || lower.starts_with("pii_")
        || lower.starts_with("pii-")
        || lower.starts_with("arxiv:")
        || lower.starts_with("http://")
        || lower.starts_with("https://")
    {
        return true;
    }
    if lower.ends_with(".pdf")
        || lower.ends_with(".docx")
        || lower.ends_with(".doc")
        || lower.ends_with(".tex")
        || lower.ends_with(".dvi")
        || lower.ends_with(".ps")
    {
        return true;
    }

    // Reject UUIDs (e.g. 550e8400-e29b-41d4-a716-446655440000)
    static UUID_RE: OnceLock<Regex> = OnceLock::new();
    let uuid_re = UUID_RE.get_or_init(|| {
        Regex::new(r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")
            .expect("valid uuid regex")
    });
    if uuid_re.is_match(trimmed) {
        return true;
    }

    // Reject Springer-style bare PDF filenames like s41586-021-03819-2
    static SPRINGER_RE: OnceLock<Regex> = OnceLock::new();
    let springer_re = SPRINGER_RE.get_or_init(|| {
        Regex::new(r"(?i)^s\d{5}-\d{3}-\d{5}-[0-9a-z]$").expect("valid springer id regex")
    });
    if springer_re.is_match(trimmed) {
        return true;
    }

    // Reject long opaque hex/base64-like tokens with no spaces
    if !trimmed.contains(char::is_whitespace) {
        let hex_like = trimmed.chars().all(|c| c.is_ascii_hexdigit() || c == '-' || c == '_');
        if hex_like || trimmed.len() >= 18 {
            return true;
        }
    }

    // Require at least 2 alphabetic words (len >= 2 letters)
    let alpha_words = trimmed
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 2)
        .count();
    alpha_words < 2
}

/// Extract a plausible publication year (`1900..=2100`) from text, preferring contextual cues.
pub fn extract_year_hint(text: &str) -> Option<i32> {
    let window: String = text.chars().take(2500).collect();
    if let Some(caps) = contextual_year_regex().captures(&window) {
        if let Ok(y) = caps[1].parse::<i32>() {
            if (1900..=2100).contains(&y) {
                return Some(y);
            }
        }
    }
    for m in year_regex().find_iter(&window) {
        if let Ok(y) = m.as_str().parse::<i32>() {
            if (1900..=2100).contains(&y) {
                return Some(y);
            }
        }
    }
    None
}

fn is_publisher_banner_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let skip_contains = [
        "elsevier",
        "sciencedirect",
        "springer",
        "ieee xplore",
        "available online",
        "journal homepage",
        "downloaded from",
        "all rights reserved",
        "copyright",
        "corresponding author",
        "issn",
        "isbn",
        "e-issn",
        "p-issn",
        "http://",
        "https://",
        "www.",
        "doi:",
        "doi.org",
        "arxiv:",
        "received ",
        "accepted ",
        "published ",
        "abstract",
        "keywords",
        "index terms",
        "creative commons",
        "open access",
    ];
    if skip_contains.iter().any(|needle| lower.contains(needle)) {
        return true;
    }
    if line.contains('@') || line.contains('©') {
        return true;
    }
    if lower.starts_with("vol.")
        || lower.starts_with("volume ")
        || lower.starts_with("issue ")
        || lower.starts_with("pp.")
        || lower.starts_with("pages ")
    {
        return true;
    }
    false
}

/// Infer a paper title from the top lines of first-page extracted text, skipping publisher banners.
pub fn extract_first_page_title_hint(text: &str) -> Option<String> {
    let lines: Vec<String> = text
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .take(22)
        .collect();

    for (idx, line) in lines.iter().enumerate() {
        let len = line.chars().count();
        if !(10..=220).contains(&len) {
            continue;
        }
        if is_publisher_banner_line(line) || is_garbage_pdf_title(line) {
            continue;
        }
        // Skip mostly-uppercase short journal headers (e.g. "ORIGINAL ARTICLE" or "RESEARCH PAPER")
        let lower = line.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "original article"
                | "research article"
                | "review article"
                | "research paper"
                | "short communication"
                | "letter to the editor"
                | "conference paper"
                | "full paper"
        ) {
            continue;
        }
        // Skip lines that look like a dense list of affiliations/dates (lots of digits or commas)
        let digit_count = line.chars().filter(|c| c.is_ascii_digit()).count();
        if digit_count > len / 4 {
            continue;
        }

        let mut candidate = line.clone();
        // Join one short continuation line if title appears wrapped mid-sentence
        if let Some(next) = lines.get(idx + 1) {
            let next_len = next.chars().count();
            let ends_terminal = candidate.ends_with(['.', '?', '!', ':', ';']);
            let next_is_continuation = (4..=90).contains(&next_len)
                && !ends_terminal
                && !is_publisher_banner_line(next)
                && !next.contains(',')
                && next.chars().filter(|c| c.is_ascii_digit()).count() <= 2
                && next.split_whitespace().count() <= 10;
            if next_is_continuation && candidate.len() + 1 + next.len() <= 220 {
                // Only join when next line does not look like a pure author name (2 capitalized tokens)
                let next_words: Vec<&str> = next.split_whitespace().collect();
                let looks_like_author = next_words.len() == 2
                    && next_words
                        .iter()
                        .all(|w| w.chars().next().is_some_and(|c| c.is_uppercase()));
                if !looks_like_author {
                    candidate.push(' ');
                    candidate.push_str(next);
                }
            }
        }

        if !is_garbage_pdf_title(&candidate) {
            return Some(candidate);
        }
    }

    None
}

fn decode_xml_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn extract_xml_tag_block(xml: &str, tag: &str) -> Option<String> {
    let re = Regex::new(&format!(r"(?is)<{tag}(?:\s[^>]*)?>(.*?)</{tag}>")).ok()?;
    let caps = re.captures(xml)?;
    caps.get(1).map(|m| m.as_str().to_string())
}

fn extract_rdf_li_values(block: &str) -> Vec<String> {
    static LI_RE: OnceLock<Regex> = OnceLock::new();
    let re = LI_RE
        .get_or_init(|| Regex::new(r"(?is)<rdf:li(?:\s[^>]*)?>(.*?)</rdf:li>").expect("valid li regex"));
    re.captures_iter(block)
        .filter_map(|c| c.get(1))
        .map(|m| decode_xml_entities(m.as_str()).split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .collect()
}

fn extract_xml_attr_value(xml: &str, attr: &str) -> Option<String> {
    let re = Regex::new(&format!(r#"(?i)\b{attr}\s*=\s*"([^"]+)""#)).ok()?;
    let caps = re.captures(xml)?;
    let decoded = decode_xml_entities(&caps[1]).trim().to_string();
    (!decoded.is_empty()).then_some(decoded)
}

fn parse_xmp_xml(xml: &str) -> XmpMetadata {
    let mut meta = XmpMetadata::default();

    if let Some(title_block) = extract_xml_tag_block(xml, "dc:title") {
        let li_vals = extract_rdf_li_values(&title_block);
        let candidate = li_vals.into_iter().next().unwrap_or_else(|| {
            decode_xml_entities(&title_block)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        });
        if !candidate.is_empty() && !is_garbage_pdf_title(&candidate) {
            meta.title = Some(candidate);
        }
    }

    if let Some(creator_block) = extract_xml_tag_block(xml, "dc:creator") {
        let creators = extract_rdf_li_values(&creator_block);
        if !creators.is_empty() {
            meta.author = Some(creators.join("; "));
        }
    }

    for doi_tag in ["prism:doi", "pdfx:doi", "dc:identifier"] {
        if meta.doi.is_some() {
            break;
        }
        if let Some(raw) = extract_xml_tag_block(xml, doi_tag) {
            if let Some(doi) = extract_doi_from_text(&decode_xml_entities(&raw)) {
                meta.doi = Some(doi);
            }
        } else if let Some(raw) = extract_xml_attr_value(xml, doi_tag) {
            if let Some(doi) = extract_doi_from_text(&raw) {
                meta.doi = Some(doi);
            }
        }
    }

    meta.arxiv_id = extract_arxiv_from_text(xml);

    if let Some(venue) = extract_xml_tag_block(xml, "prism:publicationName")
        .or_else(|| extract_xml_attr_value(xml, "prism:publicationName"))
    {
        let clean = decode_xml_entities(&venue)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !clean.is_empty() {
            meta.venue = Some(clean);
        }
    }

    for date_tag in ["prism:coverDate", "xmp:CreateDate", "pdf:CreationDate", "dc:date"] {
        if meta.year.is_some() {
            break;
        }
        let raw_date = extract_xml_tag_block(xml, date_tag)
            .or_else(|| extract_xml_attr_value(xml, date_tag));
        if let Some(date_str) = raw_date {
            meta.year = extract_year_hint(&date_str);
        }
    }

    meta
}

fn extract_xmp_metadata(doc: &Document, raw_bytes: &[u8]) -> XmpMetadata {
    // Prefer /Catalog -> /Metadata stream
    if let Ok(catalog) = doc.catalog() {
        if let Ok(meta_obj) = catalog.get(b"Metadata") {
            let stream = match meta_obj {
                Object::Reference(id) => doc.get_object(*id).ok().and_then(|o| o.as_stream().ok()),
                Object::Stream(s) => Some(s),
                _ => None,
            };
            if let Some(s) = stream {
                let bytes = s
                    .decompressed_content()
                    .unwrap_or_else(|_| s.content.clone());
                let xml = String::from_utf8_lossy(&bytes);
                if xml.contains("xmp") || xml.contains("dc:") || xml.contains("prism:") {
                    return parse_xmp_xml(&xml);
                }
            }
        }
    }

    // Fallback: scan raw bytes for <x:xmpmeta ... </x:xmpmeta>
    let lossy = String::from_utf8_lossy(raw_bytes);
    if let Some(start) = lossy.find("<x:xmpmeta") {
        if let Some(rel_end) = lossy[start..].find("</x:xmpmeta>") {
            let end = start + rel_end + "</x:xmpmeta>".len();
            return parse_xmp_xml(&lossy[start..end]);
        }
    }

    XmpMetadata::default()
}

fn extract_annotation_identifiers(
    doc: &Document,
    page_ids: &[ObjectId],
) -> (Option<String>, Option<String>) {
    let mut found_doi = None;
    let mut found_arxiv = None;

    for &page_id in page_ids.iter().take(2) {
        let Ok(page_dict) = doc.get_dictionary(page_id) else {
            continue;
        };
        let Ok(annots_obj) = page_dict.get(b"Annots") else {
            continue;
        };
        let annots = match annots_obj {
            Object::Array(arr) => arr.clone(),
            Object::Reference(id) => doc
                .get_object(*id)
                .ok()
                .and_then(|o| o.as_array().ok())
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        };

        for annot in annots {
            let annot_dict = match annot {
                Object::Reference(id) => doc.get_dictionary(id).ok(),
                Object::Dictionary(ref d) => Some(d),
                _ => None,
            };
            let Some(dict) = annot_dict else { continue };
            let Ok(action_obj) = dict.get(b"A") else { continue };
            let action_dict = match action_obj {
                Object::Reference(id) => doc.get_dictionary(*id).ok(),
                Object::Dictionary(ref d) => Some(d),
                _ => None,
            };
            let Some(ad) = action_dict else { continue };
            let Ok(uri_obj) = ad.get(b"URI") else { continue };
            let uri_str = decode_pdf_string(uri_obj).or_else(|| match uri_obj {
                Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
                _ => None,
            });
            let Some(uri) = uri_str else { continue };
            if found_doi.is_none() {
                found_doi = extract_doi_from_text(&uri);
            }
            if found_arxiv.is_none() {
                found_arxiv = extract_arxiv_from_text(&uri);
            }
            if found_doi.is_some() && found_arxiv.is_some() {
                return (found_doi, found_arxiv);
            }
        }
    }

    (found_doi, found_arxiv)
}

fn extract_first_page_stream_text(doc: &Document, first_page_id: ObjectId) -> String {
    let Ok(bytes) = doc.get_page_content(first_page_id) else {
        return String::new();
    };
    if let Ok(content) = Content::decode(&bytes) {
        let mut chunks = Vec::new();
        for op in content.operations {
            match op.operator.as_str() {
                "Tj" => {
                    for operand in op.operands {
                        if let Some(s) = decode_pdf_string(&operand) {
                            chunks.push(s);
                        }
                    }
                }
                "TJ" => {
                    for operand in op.operands {
                        if let Object::Array(arr) = operand {
                            let mut line = String::new();
                            for item in arr {
                                if let Some(s) = decode_pdf_string(&item) {
                                    line.push_str(&s);
                                }
                            }
                            if !line.trim().is_empty() {
                                chunks.push(line);
                            }
                        }
                    }
                }
                "Td" | "TD" | "T*" => {
                    if !chunks.last().is_some_and(|c| c == "\n") {
                        chunks.push("\n".to_string());
                    }
                }
                _ => {}
            }
        }
        let joined = chunks.join(" ");
        if !joined.trim().is_empty() {
            return joined;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn decode_pdf_string(obj: &Object) -> Option<String> {
    let bytes = match obj {
        Object::String(bytes, _) => bytes.as_slice(),
        _ => return None,
    };
    if bytes.is_empty() {
        return None;
    }

    let decoded = if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };

    let trimmed = decoded.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn read_info_field(doc: &Document, key: &[u8]) -> Option<String> {
    let info_ref = doc.trailer.get(b"Info").ok()?;
    let info_dict = match info_ref {
        Object::Reference(id) => doc.get_dictionary(*id).ok()?,
        Object::Dictionary(dict) => dict,
        _ => return None,
    };
    let val = info_dict.get(key).ok()?;
    decode_pdf_string(val)
}

/// Compute SHA-256, count pages, extract full text, detect DOI/arXiv ID (via text, `/Annots` URI,
/// XMP metadata, and decompressed first-page stream fallback), and infer clean title/author/year/venue hints.
pub fn extract_pdf_bytes(data: &[u8]) -> CoreResult<PdfExtraction> {
    let sha256_hash = sha256_bytes(data);
    let doc = Document::load_mem(data).map_err(|e| CoreError::Pdf(e.to_string()))?;

    let pages = doc.get_pages();
    let page_count = pages.len() as u32;
    let page_ids: Vec<ObjectId> = pages.values().copied().collect();

    let mut page_texts = Vec::with_capacity(pages.len());
    for page_num in pages.keys() {
        if let Ok(text) = doc.extract_text(&[*page_num]) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                page_texts.push(trimmed.to_string());
            }
        }
    }

    let extracted_text = page_texts.join("\n\n");
    let first_page_stream_text = page_ids
        .first()
        .map(|&id| extract_first_page_stream_text(&doc, id))
        .unwrap_or_default();

    let xmp = extract_xmp_metadata(&doc, data);
    let (annot_doi, annot_arxiv) = extract_annotation_identifiers(&doc, &page_ids);

    let detected_doi = extract_doi_from_text(&extracted_text)
        .or(annot_doi)
        .or(xmp.doi)
        .or_else(|| extract_doi_from_text(&first_page_stream_text));

    let detected_arxiv_id = extract_arxiv_from_text(&extracted_text)
        .or(annot_arxiv)
        .or(xmp.arxiv_id)
        .or_else(|| extract_arxiv_from_text(&first_page_stream_text));

    let clean_info_title = read_info_field(&doc, b"Title").filter(|t| !is_garbage_pdf_title(t));
    let first_page_source = if !page_texts.is_empty() {
        page_texts[0].as_str()
    } else {
        first_page_stream_text.as_str()
    };

    let title_hint = xmp
        .title
        .or(clean_info_title)
        .or_else(|| extract_first_page_title_hint(first_page_source));

    let author_hint = xmp.author.or_else(|| {
        read_info_field(&doc, b"Author").filter(|a| {
            let lower = a.to_ascii_lowercase();
            !matches!(lower.as_str(), "unknown" | "admin" | "user" | "author")
        })
    });

    let year_hint = xmp
        .year
        .or_else(|| extract_year_hint(first_page_source))
        .or_else(|| read_info_field(&doc, b"CreationDate").and_then(|d| extract_year_hint(&d)));

    let venue_hint = xmp.venue;

    Ok(PdfExtraction {
        sha256_hash,
        page_count,
        extracted_text,
        detected_doi,
        detected_arxiv_id,
        title_hint,
        author_hint,
        year_hint,
        venue_hint,
    })
}
