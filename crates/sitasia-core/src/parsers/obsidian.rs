use crate::models::{Annotation, Item, Note};

fn yaml_quote(raw: &str) -> String {
    let escaped = raw
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', " ")
        .replace('\n', " ");
    format!("\"{escaped}\"")
}

/// Render an Obsidian / Logseq compatible Markdown note with YAML frontmatter,
/// full bibliographic metadata, item notes (preserving `[[wikilinks]]`), and
/// grouped PDF highlights/annotations.
pub fn render_obsidian_note_markdown(
    item: &Item,
    notes: &[Note],
    annotations: &[Annotation],
) -> String {
    let mut out = String::new();

    // YAML frontmatter
    out.push_str("---\n");
    out.push_str(&format!("citation_key: {}\n", yaml_quote(&item.citation_key)));
    out.push_str(&format!("title: {}\n", yaml_quote(&item.title)));
    out.push_str("authors:\n");
    for author in &item.authors {
        let name = author.display_name();
        if !name.is_empty() {
            out.push_str(&format!("  - {}\n", yaml_quote(&name)));
        }
    }
    if let Some(year) = item.year {
        out.push_str(&format!("year: {year}\n"));
    }
    if let Some(venue) = item.venue.as_deref().filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("venue: {}\n", yaml_quote(venue)));
    }
    if let Some(doi) = item.doi.as_deref().filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("doi: {}\n", yaml_quote(doi)));
    }
    if let Some(url) = item.url.as_deref().filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("url: {}\n", yaml_quote(url)));
    }
    out.push_str(&format!(
        "item_type: {}\n",
        yaml_quote(item.item_type.as_csl_str())
    ));
    let retracted = item
        .extra_json
        .get("retracted")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    out.push_str(&format!("retracted: {retracted}\n"));

    if let Some(slr) = item.extra_json.get("slr").and_then(|v| v.as_object()) {
        if let Some(decision) = slr
            .get("decision")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        {
            out.push_str(&format!("slr_decision: {}\n", yaml_quote(decision)));
        }
        if let Some(tier) = slr
            .get("sinta_quartile")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        {
            out.push_str(&format!("sinta_quartile: {}\n", yaml_quote(tier)));
        }
    }

    out.push_str(&format!(
        "updated_at: {}\n",
        yaml_quote(&item.updated_at.to_rfc3339())
    ));
    out.push_str("---\n\n");

    // Title & Metadata summary
    out.push_str(&format!("# {}\n\n", item.title.trim()));
    if retracted {
        out.push_str("> [!WARNING] This publication has been flagged as **retracted**.\n\n");
    }

    let authors_line = item
        .authors
        .iter()
        .map(|a| a.display_name())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    if !authors_line.is_empty() {
        out.push_str(&format!("- **Authors**: {authors_line}\n"));
    }
    if let Some(year) = item.year {
        out.push_str(&format!("- **Year**: {year}\n"));
    }
    if let Some(venue) = item.venue.as_deref().filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("- **Venue**: *{venue}*\n"));
    }
    if let Some(doi) = item.doi.as_deref().filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("- **DOI**: [{doi}](https://doi.org/{doi})\n"));
    }
    out.push_str(&format!("- **Citation Key**: `{}`\n", item.citation_key));

    // Abstract
    if let Some(abs) = item.abstract_text.as_deref().filter(|s| !s.trim().is_empty()) {
        out.push_str("\n## Abstract\n\n");
        out.push_str(abs.trim());
        out.push('\n');
    }

    // Notes (preserving [[wikilinks]])
    if !notes.is_empty() {
        out.push_str("\n## Notes\n");
        for note in notes {
            out.push_str(&format!("\n### {}\n\n", note.title.trim()));
            out.push_str(note.content_md.trim());
            out.push('\n');
        }
    }

    // PDF Annotations sorted by page
    if !annotations.is_empty() {
        let mut sorted: Vec<&Annotation> = annotations.iter().collect();
        sorted.sort_by_key(|a| (a.page_number, a.created_at));
        out.push_str("\n## PDF Highlights & Annotations\n");
        let mut current_page = -1;
        for ann in sorted {
            if ann.page_number != current_page {
                current_page = ann.page_number;
                out.push_str(&format!("\n### Page {current_page}\n\n"));
            }
            if let Some(text) = ann.selected_text.as_deref().filter(|s| !s.trim().is_empty()) {
                for line in text.trim().lines() {
                    out.push_str(&format!("> {line}\n"));
                }
                out.push('\n');
            }
            if let Some(comment) = ann.comment.as_deref().filter(|s| !s.trim().is_empty()) {
                out.push_str(&format!("- **Note**: {}\n\n", comment.trim()));
            }
        }
    }

    out
}
