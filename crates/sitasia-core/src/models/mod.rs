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

/// Default Better BibTeX-style citation key template.
pub const DEFAULT_CITATION_KEY_TEMPLATE: &str = "[auth:lower][year][shorttitle]";

/// Default PDF filename template (without `.pdf` extension).
pub const DEFAULT_PDF_FILENAME_TEMPLATE: &str = "{year}_{author}_{shorttitle}";

fn capitalize_first(raw: &str) -> String {
    let mut chars = raw.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
    }
}

fn title_content_words(title: &str) -> Vec<String> {
    title
        .split(|c: char| !c.is_alphanumeric())
        .map(ascii_slug)
        .filter(|w| !w.is_empty() && !STOP_WORDS.contains(&w.as_str()))
        .collect()
}

fn venue_slug_word(venue: Option<&str>) -> String {
    venue
        .and_then(|v| {
            v.split(|c: char| !c.is_alphanumeric())
                .map(ascii_slug)
                .find(|w| !w.is_empty() && !STOP_WORDS.contains(&w.as_str()))
        })
        .unwrap_or_default()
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

    let title_part = title_content_words(title)
        .into_iter()
        .next()
        .unwrap_or_else(|| "untitled".to_string());

    format!("{author_part}{year_part}{title_part}")
}

/// Generate a citation key using a Better BibTeX-style template.
///
/// Supported tokens:
/// - `[auth]`: capitalized first author surname (fallback `Anon`)
/// - `[auth:lower]`: lowercase first author surname (fallback `anon`)
/// - `[auth:upper]`: uppercase first author surname (fallback `ANON`)
/// - `[auth2]`: capitalized surnames of the first 1–2 authors joined
/// - `[year]`: absolute year or `nd`
/// - `[shorttitle]`: first non-stop-word ASCII lowercase title token
/// - `[shorttitle:cap]`: capitalized first non-stop-word title token
/// - `[title]`: up to first 3 non-stop-word title tokens joined (lowercase)
/// - `[venue]`: first non-stop-word venue token (lowercase) or empty string
pub fn generate_citation_key_with_template(
    template: &str,
    authors: &[Author],
    year: Option<i32>,
    title: &str,
    venue: Option<&str>,
) -> String {
    let tpl = if template.trim().is_empty() {
        DEFAULT_CITATION_KEY_TEMPLATE
    } else {
        template.trim()
    };

    let auth_lower = authors
        .first()
        .map(|a| ascii_slug(a.family_or_literal()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "anon".to_string());
    let auth_cap = capitalize_first(&auth_lower);
    let auth_upper = auth_lower.to_ascii_uppercase();
    let auth2 = {
        let joined: String = authors
            .iter()
            .take(2)
            .map(|a| capitalize_first(&ascii_slug(a.family_or_literal())))
            .filter(|s| !s.is_empty())
            .collect();
        if joined.is_empty() {
            "Anon".to_string()
        } else {
            joined
        }
    };

    let year_part = year
        .map(|y| y.abs().to_string())
        .unwrap_or_else(|| "nd".to_string());
    let words = title_content_words(title);
    let short_lower = words
        .first()
        .cloned()
        .unwrap_or_else(|| "untitled".to_string());
    let short_cap = capitalize_first(&short_lower);
    let title_multi = if words.is_empty() {
        "untitled".to_string()
    } else {
        words.iter().take(3).cloned().collect::<String>()
    };
    let venue_part = venue_slug_word(venue);

    let replaced = tpl
        .replace("[auth:lower]", &auth_lower)
        .replace("[auth:upper]", &auth_upper)
        .replace("[auth2]", &auth2)
        .replace("[auth]", &auth_cap)
        .replace("[year]", &year_part)
        .replace("[shorttitle:cap]", &short_cap)
        .replace("[shorttitle]", &short_lower)
        .replace("[title]", &title_multi)
        .replace("[venue]", &venue_part);

    let sanitized: String = replaced
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':'))
        .collect();
    let trimmed = sanitized.trim_matches(|c| matches!(c, '_' | '-' | ':'));
    if trimmed.is_empty() {
        generate_citation_key(authors, year, title)
    } else {
        trimmed.to_string()
    }
}

/// Format a sanitized `.pdf` filename using template placeholders.
///
/// Supported placeholders: `{year}`, `{author}`, `{shorttitle}`, `{title}`,
/// `{venue}`, `[auth]`, `[auth:lower]`, `[year]`, `[shorttitle]`.
pub fn format_pdf_filename(
    template: &str,
    authors: &[Author],
    year: Option<i32>,
    title: &str,
    venue: Option<&str>,
) -> String {
    let tpl = if template.trim().is_empty() {
        DEFAULT_PDF_FILENAME_TEMPLATE
    } else {
        template.trim()
    };

    let auth_lower = authors
        .first()
        .map(|a| ascii_slug(a.family_or_literal()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "anon".to_string());
    let auth_cap = capitalize_first(&auth_lower);
    let year_part = year
        .map(|y| y.abs().to_string())
        .unwrap_or_else(|| "nd".to_string());
    let words = title_content_words(title);
    let short_cap = words
        .first()
        .map(|w| capitalize_first(w))
        .unwrap_or_else(|| "Untitled".to_string());
    let title_words = if words.is_empty() {
        "Untitled".to_string()
    } else {
        words
            .iter()
            .take(4)
            .map(|w| capitalize_first(w))
            .collect::<Vec<_>>()
            .join("_")
    };
    let venue_part = {
        let slug = venue_slug_word(venue);
        if slug.is_empty() {
            String::new()
        } else {
            capitalize_first(&slug)
        }
    };

    let replaced = tpl
        .replace("{year}", &year_part)
        .replace("{author}", &auth_cap)
        .replace("{shorttitle}", &short_cap)
        .replace("{title}", &title_words)
        .replace("{venue}", &venue_part)
        .replace("[auth:lower]", &auth_lower)
        .replace("[auth]", &auth_cap)
        .replace("[year]", &year_part)
        .replace("[shorttitle]", &short_cap);

    // Strip any path traversal / extension duplication before sanitizing.
    let no_ext = replaced
        .trim()
        .trim_end_matches(|c| c == ' ')
        .strip_suffix(".pdf")
        .or_else(|| replaced.trim().strip_suffix(".PDF"))
        .unwrap_or(replaced.trim());

    let no_traversal = no_ext.replace("..", "_");
    let mut cleaned = String::with_capacity(no_traversal.len());
    let mut prev_sep = false;

    for ch in no_traversal.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            cleaned.push(ch);
            prev_sep = false;
        } else if (ch.is_whitespace()
            || matches!(ch, '_' | '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '.'))
            && !prev_sep
        {
            cleaned.push('_');
            prev_sep = true;
        }
    }

    let trimmed = cleaned.trim_matches(|c| matches!(c, '_' | '-' | '.'));
    let stem = if trimmed.is_empty() {
        "reference"
    } else if trimmed.len() > 110 {
        &trimmed[..110]
    } else {
        trimmed
    };
    let stem = stem.trim_end_matches(|c| matches!(c, '_' | '-' | '.'));
    let final_stem = if stem.is_empty() { "reference" } else { stem };
    format!("{final_stem}.pdf")
}

/// Disambiguate a citation key against `used_lower` (case-insensitive set of taken keys).
///
/// Tries `base`, then `{base}a`..`{base}z`, then `{base}_27`, `{base}_28`, …
/// Inserts the chosen lowercased key into `used_lower` and returns the unique key.
pub fn disambiguate_citation_key(
    base: &str,
    used_lower: &mut std::collections::HashSet<String>,
) -> String {
    let clean_base = {
        let trimmed = base.trim();
        if trimmed.is_empty() {
            "ref".to_string()
        } else {
            trimmed.to_string()
        }
    };

    let lower = clean_base.to_ascii_lowercase();
    if used_lower.insert(lower) {
        return clean_base;
    }

    for suffix in b'a'..=b'z' {
        let candidate = format!("{clean_base}{}", suffix as char);
        let cand_lower = candidate.to_ascii_lowercase();
        if used_lower.insert(cand_lower) {
            return candidate;
        }
    }

    let mut n = 27usize;
    loop {
        let candidate = format!("{clean_base}_{n}");
        let cand_lower = candidate.to_ascii_lowercase();
        if used_lower.insert(cand_lower) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}
