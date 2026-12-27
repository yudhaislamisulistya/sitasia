use std::fmt::Write as _;

use crate::models::{generate_citation_key, ItemDraft};

/// Escape special LaTeX characters in plain scholarly text.
pub fn escape_latex(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\textbackslash{}"),
            '&' => out.push_str("\\&"),
            '%' => out.push_str("\\%"),
            '$' => out.push_str("\\$"),
            '#' => out.push_str("\\#"),
            '_' => out.push_str("\\_"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            _ => out.push(ch),
        }
    }
    out
}

fn sanitize_latex_key(raw: &str) -> String {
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

fn format_authors_latex(item: &ItemDraft) -> String {
    let names: Vec<String> = item
        .authors
        .iter()
        .filter_map(|a| {
            if let Some(lit) = a.literal.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                return Some(escape_latex(lit));
            }
            let family = a.family.as_deref().map(str::trim).unwrap_or("");
            let given = a.given.as_deref().map(str::trim).unwrap_or("");
            if family.is_empty() && given.is_empty() {
                None
            } else if given.is_empty() {
                Some(escape_latex(family))
            } else if family.is_empty() {
                Some(escape_latex(given))
            } else {
                let initials: String = given
                    .split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .map(|c| format!("{c}."))
                    .collect::<Vec<_>>()
                    .join(" ");
                Some(format!("{}, {}", escape_latex(family), escape_latex(&initials)))
            }
        })
        .collect();
    match names.len() {
        0 => "Anonymous".to_string(),
        1 => names[0].clone(),
        2 => format!("{} and {}", names[0], names[1]),
        _ => format!("{}, and {}", names[..names.len() - 1].join(", "), names[names.len() - 1]),
    }
}

/// Format a single `ItemDraft` as a LaTeX `\bibitem{key} ...` entry.
pub fn format_latex_bibitem(item: &ItemDraft) -> String {
    let raw_key = item
        .citation_key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| generate_citation_key(&item.authors, item.year, &item.title));
    let key = sanitize_latex_key(&raw_key);

    let mut out = String::new();
    let _ = write!(out, "\\bibitem{{{key}}}\n");
    out.push_str(&format_authors_latex(item));

    if let Some(year) = item.year {
        let _ = write!(out, " ({year}).");
    } else {
        out.push('.');
    }

    if !item.title.trim().is_empty() {
        let _ = write!(out, " {}.", escape_latex(item.title.trim().trim_end_matches('.')));
    }

    if let Some(venue) = item.venue.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let _ = write!(out, " \\textit{{{}}}", escape_latex(venue));
        if let Some(vol) = item.volume.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let _ = write!(out, ", {}", escape_latex(vol));
            if let Some(issue) = item.issue.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let _ = write!(out, "({})", escape_latex(issue));
            }
        }
        if let Some(pages) = item.pages.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let _ = write!(out, ", pp. {}", escape_latex(pages));
        }
        out.push('.');
    } else if let Some(pub_name) = item.publisher.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let _ = write!(out, " {}.", escape_latex(pub_name));
    }

    if let Some(doi) = item.doi.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let _ = write!(out, " doi: {}.", escape_latex(doi));
    } else if let Some(url) = item.url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let _ = write!(out, " Available: {}.", escape_latex(url));
    }

    out
}

/// Export `ItemDraft` records as a complete LaTeX `thebibliography` environment.
pub fn export_latex(items: &[ItemDraft]) -> String {
    let mut out = String::from("% Exported by Sitasia — paste into your LaTeX document\n");
    let width = if items.len() >= 100 { "999" } else { "99" };
    let _ = writeln!(out, "\\begin{{thebibliography}}{{{width}}}");
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format_latex_bibitem(item));
        out.push('\n');
    }
    out.push_str("\\end{thebibliography}\n");
    out
}
