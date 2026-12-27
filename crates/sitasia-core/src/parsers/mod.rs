pub mod bibtex;
pub mod csl_json;
pub mod endnote_xml;
pub mod latex;
pub mod obsidian;
pub mod ris;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::models::ItemDraft;

pub use bibtex::{export_bibtex, parse_bibtex};
pub use csl_json::{export_csl_json, item_draft_to_csl_json, parse_csl_json};
pub use endnote_xml::{export_endnote_xml, parse_endnote_xml};
pub use latex::{escape_latex, export_latex, format_latex_bibitem};
pub use obsidian::render_obsidian_note_markdown;
pub use ris::{export_ris, parse_ris};

/// Supported bibliographic import/export formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReferenceFormat {
    #[serde(alias = "bib")]
    BibTeX,
    Ris,
    #[serde(alias = "csl-json", alias = "json")]
    CslJson,
    #[serde(alias = "endnote", alias = "endnote-xml", alias = "xml")]
    EndNoteXml,
    #[serde(alias = "tex", alias = "thebibliography")]
    Latex,
}

/// Parse bibliographic references in the specified format.
pub fn parse_references(format: ReferenceFormat, input: &str) -> CoreResult<Vec<ItemDraft>> {
    match format {
        ReferenceFormat::BibTeX => parse_bibtex(input),
        ReferenceFormat::Ris => parse_ris(input),
        ReferenceFormat::CslJson => parse_csl_json(input),
        ReferenceFormat::EndNoteXml => parse_endnote_xml(input),
        ReferenceFormat::Latex => Err(CoreError::InvalidIdentifier(
            "LaTeX (.tex) is export-only; import using BibTeX (.bib), RIS, CSL-JSON, or EndNote XML"
                .to_string(),
        )),
    }
}

/// Export bibliographic references in the specified format.
pub fn export_references(format: ReferenceFormat, items: &[ItemDraft]) -> CoreResult<String> {
    match format {
        ReferenceFormat::BibTeX => Ok(export_bibtex(items)),
        ReferenceFormat::Ris => Ok(export_ris(items)),
        ReferenceFormat::CslJson => export_csl_json(items),
        ReferenceFormat::EndNoteXml => Ok(export_endnote_xml(items)),
        ReferenceFormat::Latex => Ok(export_latex(items)),
    }
}
