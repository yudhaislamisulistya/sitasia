use std::sync::OnceLock;

use regex::Regex;

pub mod author;
pub mod item;
pub mod library;

pub use author::Author;
pub use item::{Item, ItemDraft, ItemType};
pub use library::{
    Annotation, AnnotationType, Attachment, Collection, Note, Tag, User, Workspace,
    WorkspaceMember, WorkspaceRole, WorkspaceType,
};

const STOP_WORDS: &[&str] = &[
    "a", "an", "the", "on", "of", "in", "to", "for", "and", "or", "with", "by", "from", "at",
    "as", "is", "are", "towards", "toward", "via", "into", "using",
];

fn doi_prefix_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:https?://(?:dx\.)?doi\.org/|doi\s*:\s*)")
            .expect("valid DOI prefix regex")
    })
}

/// Normalize a DOI by stripping URL/scheme prefixes, whitespace, and trailing
/// punctuation, and converting to lowercase.
pub fn normalize_doi(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = doi_prefix_regex().replace(trimmed, "");
    stripped
        .trim()
        .trim_end_matches(['.', ',', ';', ')', ']', '}'])
        .to_ascii_lowercase()
}

/// Normalize a title for duplicate comparison by lowercasing, stripping braces
/// and punctuation, and collapsing whitespace.
pub fn normalize_title(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;

    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            prev_space = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_' || ch == '/') && !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }

    if out.ends_with(' ') {
        out.pop();
    }

    out
}

/// Extract ASCII lowercase alphanumeric characters from a string.
fn ascii_slug(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !ch.is_ascii() {
            // Map common accented Latin letters where straightforward; skip other symbols.
            let mapped = match ch {
                'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' => Some('a'),
                'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => Some('e'),
                'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => Some('i'),
                'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' | 'Ø' => Some('o'),
                'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => Some('u'),
                'ñ' | 'Ñ' => Some('n'),
                'ç' | 'Ç' => Some('c'),
                'ß' => {
                    out.push_str("ss");
                    None
                }
                _ => None,
            };
            if let Some(m) = mapped {
                out.push(m);
            }
        }
    }
    out
}

/// Generate a deterministic citation key in `authorYearTitle` format
/// (for example: `vaswani2017attention`).
pub fn generate_citation_key(authors: &[Author], year: Option<i32>, title: &str) -> String {
    let author_part = authors
        .first()
        .map(|a| ascii_slug(a.family_or_literal()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "anon".to_string());

    let year_part = year
        .map(|y| y.abs().to_string())
        .unwrap_or_else(|| "nd".to_string());

    let title_part = title
        .split(|c: char| !c.is_alphanumeric())
        .map(ascii_slug)
        .find(|w| !w.is_empty() && !STOP_WORDS.contains(&w.as_str()))
        .unwrap_or_else(|| "untitled".to_string());

    format!("{author_part}{year_part}{title_part}")
}
