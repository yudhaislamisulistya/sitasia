use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::{generate_citation_key, normalize_doi, Author};
use crate::parsers::csl_json::item_draft_to_csl_json;

/// Canonical CSL 1.0.2 item types supported by Sitasia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ItemType {
    #[serde(rename = "article-journal")]
    ArticleJournal,
    #[serde(rename = "paper-conference")]
    PaperConference,
    #[serde(rename = "book")]
    Book,
    #[serde(rename = "chapter")]
    Chapter,
    #[serde(rename = "thesis")]
    Thesis,
    #[serde(rename = "report")]
    Report,
    #[serde(rename = "webpage")]
    Webpage,
    #[serde(rename = "article")]
    Article,
    #[serde(rename = "dataset")]
    Dataset,
    #[serde(rename = "software")]
    Software,
    #[serde(rename = "manuscript")]
    Manuscript,
    #[serde(rename = "misc")]
    #[default]
    Misc,
}

impl ItemType {
    /// Return the canonical CSL 1.0.2 string identifier.
    pub fn as_csl_str(self) -> &'static str {
        match self {
            Self::ArticleJournal => "article-journal",
            Self::PaperConference => "paper-conference",
            Self::Book => "book",
            Self::Chapter => "chapter",
            Self::Thesis => "thesis",
            Self::Report => "report",
            Self::Webpage => "webpage",
            Self::Article => "article",
            Self::Dataset => "dataset",
            Self::Software => "software",
            Self::Manuscript => "manuscript",
            Self::Misc => "misc",
        }
    }

    /// Parse a CSL type string (or common alias) into `ItemType`.
    pub fn from_csl_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "article-journal" | "journal-article" => Self::ArticleJournal,
            "paper-conference" | "proceedings-article" | "conference-paper" => {
                Self::PaperConference
            }
            "book" | "monograph" | "edited-book" => Self::Book,
            "chapter" | "book-chapter" => Self::Chapter,
            "thesis" | "dissertation" => Self::Thesis,
            "report" | "tech-report" | "posted-report" => Self::Report,
            "webpage" | "post-weblog" | "website" => Self::Webpage,
            "article" | "preprint" | "posted-content" => Self::Article,
            "dataset" => Self::Dataset,
            "software" => Self::Software,
            "manuscript" => Self::Manuscript,
            _ => Self::Misc,
        }
    }
}

/// Bibliographic metadata draft produced by parsers and identifier lookups
/// before persistence into a workspace.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemDraft {
    #[serde(default)]
    pub item_type: ItemType,
    pub citation_key: Option<String>,
    pub title: String,
    pub abstract_text: Option<String>,
    #[serde(default)]
    pub authors: Vec<Author>,
    pub year: Option<i32>,
    pub date_issued: Option<String>,
    pub venue: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub publisher: Option<String>,
    pub doi: Option<String>,
    pub isbn: Option<String>,
    pub issn: Option<String>,
    pub arxiv_id: Option<String>,
    pub pmid: Option<String>,
    pub url: Option<String>,
    pub language: Option<String>,
    #[serde(default = "default_json_object")]
    pub extra_json: Value,
}

fn default_json_object() -> Value {
    Value::Object(serde_json::Map::new())
}

impl ItemDraft {
    /// Ensure DOI is normalized and convert this draft into a persisted `Item`
    /// with a chronological UUIDv7 primary key and populated `csl_json`.
    pub fn into_item(mut self, workspace_id: Uuid, created_by: Option<Uuid>) -> Item {
        self.doi = self
            .doi
            .take()
            .map(|d| normalize_doi(&d))
            .filter(|d| !d.is_empty());

        let citation_key = self
            .citation_key
            .take()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| generate_citation_key(&self.authors, self.year, &self.title));

        self.citation_key = Some(citation_key.clone());

        let csl_json = serde_json::to_value(item_draft_to_csl_json(&self))
            .unwrap_or_else(|_| default_json_object());
        let now = Utc::now();

        Item {
            id: Uuid::now_v7(),
            workspace_id,
            item_type: self.item_type,
            citation_key,
            title: self.title,
            abstract_text: self.abstract_text,
            authors: self.authors,
            year: self.year,
            date_issued: self.date_issued,
            venue: self.venue,
            volume: self.volume,
            issue: self.issue,
            pages: self.pages,
            publisher: self.publisher,
            doi: self.doi,
            isbn: self.isbn,
            issn: self.issn,
            arxiv_id: self.arxiv_id,
            pmid: self.pmid,
            url: self.url,
            language: self.language,
            csl_json,
            extra_json: self.extra_json,
            is_favorite: false,
            is_read: false,
            is_trashed: false,
            trashed_at: None,
            version: 1,
            revision: None,
            created_by,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            has_pdf: None,
        }
    }
}

/// Full bibliographic item domain entity matching the Section 5 database schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub item_type: ItemType,
    pub citation_key: String,
    pub title: String,
    pub abstract_text: Option<String>,
    pub authors: Vec<Author>,
    pub year: Option<i32>,
    pub date_issued: Option<String>,
    pub venue: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub publisher: Option<String>,
    pub doi: Option<String>,
    pub isbn: Option<String>,
    pub issn: Option<String>,
    pub arxiv_id: Option<String>,
    pub pmid: Option<String>,
    pub url: Option<String>,
    pub language: Option<String>,
    pub csl_json: Value,
    pub extra_json: Value,
    pub is_favorite: bool,
    pub is_read: bool,
    pub is_trashed: bool,
    pub trashed_at: Option<DateTime<Utc>>,
    pub version: i32,
    pub revision: Option<i64>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    /// Optional computed flag populated by list endpoints indicating whether the
    /// item has at least one non-deleted PDF attachment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_pdf: Option<bool>,
}

impl Item {
    /// Extract a bibliographic `ItemDraft` from this persisted item.
    pub fn to_draft(&self) -> ItemDraft {
        ItemDraft {
            item_type: self.item_type,
            citation_key: Some(self.citation_key.clone()),
            title: self.title.clone(),
            abstract_text: self.abstract_text.clone(),
            authors: self.authors.clone(),
            year: self.year,
            date_issued: self.date_issued.clone(),
            venue: self.venue.clone(),
            volume: self.volume.clone(),
            issue: self.issue.clone(),
            pages: self.pages.clone(),
            publisher: self.publisher.clone(),
            doi: self.doi.clone(),
            isbn: self.isbn.clone(),
            issn: self.issn.clone(),
            arxiv_id: self.arxiv_id.clone(),
            pmid: self.pmid.clone(),
            url: self.url.clone(),
            language: self.language.clone(),
            extra_json: self.extra_json.clone(),
        }
    }

    /// Recompute `csl_json` from current item metadata fields.
    pub fn refresh_csl_json(&mut self) {
        let draft = self.to_draft();
        if let Ok(value) = serde_json::to_value(item_draft_to_csl_json(&draft)) {
            self.csl_json = value;
        }
    }
}
