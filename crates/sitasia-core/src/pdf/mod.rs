use std::io::Read;
use std::sync::OnceLock;

use lopdf::{Document, Object};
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

/// Compute SHA-256, count pages, extract full text, detect DOI/arXiv ID,
/// and read Info dictionary hints from raw PDF bytes.
pub fn extract_pdf_bytes(data: &[u8]) -> CoreResult<PdfExtraction> {
    let sha256_hash = sha256_bytes(data);
    let doc = Document::load_mem(data).map_err(|e| CoreError::Pdf(e.to_string()))?;

    let pages = doc.get_pages();
    let page_count = pages.len() as u32;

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
    let detected_doi = extract_doi_from_text(&extracted_text);
    let detected_arxiv_id = extract_arxiv_from_text(&extracted_text);
    let title_hint = read_info_field(&doc, b"Title");
    let author_hint = read_info_field(&doc, b"Author");

    Ok(PdfExtraction {
        sha256_hash,
        page_count,
        extracted_text,
        detected_doi,
        detected_arxiv_id,
        title_hint,
        author_hint,
    })
}
