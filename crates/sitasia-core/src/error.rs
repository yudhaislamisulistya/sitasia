use thiserror::Error;

/// Unified error type returned by `sitasia-core` operations.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Failed to parse BibTeX: {0}")]
    BibTeXParse(String),

    #[error("Failed to parse RIS: {0}")]
    RisParse(String),

    #[error("Failed to parse CSL-JSON: {0}")]
    CslJsonParse(String),

    #[error("Failed to parse EndNote XML: {0}")]
    EndNoteXmlParse(String),

    #[error("Citation style not found: {0}")]
    CitationStyleNotFound(String),

    #[error("Failed to parse citation style XML: {0}")]
    CitationStyleParse(String),

    #[error("Failed to format citation: {0}")]
    CitationFormat(String),

    #[error("Invalid identifier: {0}")]
    InvalidIdentifier(String),

    #[error("Metadata lookup failed: {0}")]
    Lookup(String),

    #[error("AI assistant error: {0}")]
    Ai(String),

    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("PDF processing failed: {0}")]
    Pdf(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Convenience result alias for `sitasia-core`.
pub type CoreResult<T> = Result<T, CoreError>;
