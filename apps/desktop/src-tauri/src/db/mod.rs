use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sitasia_core::citation::{
    format_citation_clusters, format_citations, list_builtin_styles, CitationClusterEntry,
    CitationFormat, CitationMode, StyleSource,
};
use sitasia_core::dedup::{
    find_duplicates, group_duplicate_clusters, merge_items, DedupConfig, DuplicateCandidate,
    MergeAllResult,
};
use sitasia_core::models::{
    disambiguate_citation_key, generate_citation_key, normalize_doi, Annotation, AnnotationType,
    Attachment, Author, Collection, Item, ItemDraft, ItemType, Note, Tag, User, Workspace,
    WorkspaceType,
};
use sitasia_core::parsers::{export_references, parse_references, ReferenceFormat};
use sitasia_core::pdf::{extract_pdf_bytes, sha256_bytes};
use sitasia_sync::protocol::{AcceptedMutation, PushMutation, SyncConflict, SyncLogEntry};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Sqlite, SqlitePool, Transaction};
use uuid::Uuid;

use crate::error::{DesktopError, DesktopResult};
use crate::watcher::export_workspace_bibtex_to_file;

fn parse_dt(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn parse_uuid(raw: &str) -> DesktopResult<Uuid> {
    Uuid::parse_str(raw).map_err(|e| DesktopError::BadRequest(format!("Invalid UUID '{raw}': {e}")))
}

const MAX_DESKTOP_ATTACHMENT_BYTES: usize = 100 * 1024 * 1024;

fn sanitize_attachment_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("attachment.pdf");
    let cleaned: String = base
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .filter(|c| !matches!(c, '"' | '\\' | '/' | ':' | '*' | '?' | '<' | '>' | '|'))
        .collect();
    let trimmed = cleaned.trim().replace("..", ".");
    let trimmed = trimmed.trim_matches('.');
    if trimmed.is_empty() {
        "attachment.pdf".to_string()
    } else if trimmed.len() > 200 {
        trimmed[..200].to_string()
    } else {
        trimmed.to_string()
    }
}

fn has_pdf_magic(data: &[u8]) -> bool {
    let prefix = &data[..data.len().min(1024)];
    prefix.windows(5).any(|w| w == b"%PDF-")
}

fn validate_desktop_attachment(
    file_name: &str,
    mime: &str,
    data: &[u8],
) -> DesktopResult<(String, bool)> {
    if data.is_empty() {
        return Err(DesktopError::BadRequest(
            "Uploaded attachment is empty".to_string(),
        ));
    }
    if data.len() > MAX_DESKTOP_ATTACHMENT_BYTES {
        return Err(DesktopError::BadRequest(format!(
            "Attachment exceeds maximum allowed size of {MAX_DESKTOP_ATTACHMENT_BYTES} bytes"
        )));
    }

    let lower = mime.trim().to_ascii_lowercase();
    let lower_name = file_name.trim().to_ascii_lowercase();

    if matches!(
        lower.as_str(),
        "text/html"
            | "image/svg+xml"
            | "application/xhtml+xml"
            | "application/javascript"
            | "text/javascript"
            | "application/x-msdownload"
            | "application/x-executable"
    ) {
        return Err(DesktopError::BadRequest(format!(
            "Rejected disallowed attachment MIME type '{lower}'"
        )));
    }

    if lower == "application/pdf" || lower_name.ends_with(".pdf") {
        if !has_pdf_magic(data) {
            return Err(DesktopError::BadRequest(
                "Invalid PDF file: missing %PDF- header signature".to_string(),
            ));
        }
        return Ok(("application/pdf".to_string(), true));
    }

    if lower == "image/png" {
        if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(DesktopError::BadRequest("Invalid PNG signature".to_string()));
        }
        return Ok(("image/png".to_string(), false));
    }
    if lower == "image/jpeg" {
        if !data.starts_with(b"\xFF\xD8\xFF") {
            return Err(DesktopError::BadRequest("Invalid JPEG signature".to_string()));
        }
        return Ok(("image/jpeg".to_string(), false));
    }
    if lower == "image/webp" {
        if !(data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP") {
            return Err(DesktopError::BadRequest("Invalid WebP signature".to_string()));
        }
        return Ok(("image/webp".to_string(), false));
    }
    if lower == "application/octet-stream" {
        if has_pdf_magic(data) {
            return Ok(("application/pdf".to_string(), true));
        }
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Ok(("image/png".to_string(), false));
        }
        if data.starts_with(b"\xFF\xD8\xFF") {
            return Ok(("image/jpeg".to_string(), false));
        }
        if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
            return Ok(("image/webp".to_string(), false));
        }
        return Err(DesktopError::BadRequest(
            "Unsupported binary attachment format".to_string(),
        ));
    }
    if matches!(
        lower.as_str(),
        "text/plain" | "text/markdown" | "application/json" | "application/x-bibtex"
    ) {
        return Ok((lower, false));
    }

    Err(DesktopError::BadRequest(format!(
        "Unsupported attachment MIME type '{lower}'"
    )))
}

fn validate_sha256_hex(sha256: &str) -> DesktopResult<String> {
    let trimmed = sha256.trim();
    if trimmed.len() != 64 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(DesktopError::BadRequest("Invalid SHA-256 hash".to_string()));
    }
    Ok(trimmed.to_ascii_lowercase())
}

fn build_authors_text(authors: &[Author]) -> String {
    authors
        .iter()
        .map(Author::display_name)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn annotation_type_str(t: AnnotationType) -> &'static str {
    match t {
        AnnotationType::Highlight => "highlight",
        AnnotationType::Note => "note",
        AnnotationType::Area => "area",
    }
}

fn parse_annotation_type(raw: &str) -> AnnotationType {
    match raw.trim().to_ascii_lowercase().as_str() {
        "note" => AnnotationType::Note,
        "area" => AnnotationType::Area,
        _ => AnnotationType::Highlight,
    }
}

/// Sanitize arbitrary user search text into safe FTS5 prefix queries (`"term"*`).
pub fn sanitize_fts5_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .map(|tok| format!("\"{}\"*", tok.to_lowercase()))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ListItemsParams {
    pub collection_id: Option<Uuid>,
    pub tag_id: Option<Uuid>,
    pub is_favorite: Option<bool>,
    pub is_read: Option<bool>,
    pub is_trashed: Option<bool>,
    pub has_pdf: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateItemInput {
    pub item_type: Option<ItemType>,
    pub citation_key: Option<String>,
    pub title: Option<String>,
    pub abstract_text: Option<Option<String>>,
    pub authors: Option<Vec<Author>>,
    pub year: Option<Option<i32>>,
    pub date_issued: Option<Option<String>>,
    pub venue: Option<Option<String>>,
    pub volume: Option<Option<String>>,
    pub issue: Option<Option<String>>,
    pub pages: Option<Option<String>>,
    pub publisher: Option<Option<String>>,
    pub doi: Option<Option<String>>,
    pub isbn: Option<Option<String>>,
    pub issn: Option<Option<String>>,
    pub arxiv_id: Option<Option<String>>,
    pub pmid: Option<Option<String>>,
    pub url: Option<Option<String>>,
    pub language: Option<Option<String>>,
    pub extra_json: Option<Value>,
    pub is_favorite: Option<bool>,
    pub is_read: Option<bool>,
    pub is_trashed: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCollectionInput {
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateCollectionInput {
    pub name: Option<String>,
    pub parent_id: Option<Option<Uuid>>,
    pub icon: Option<Option<String>>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateTagInput {
    pub name: String,
    pub color_hex: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateTagInput {
    pub name: Option<String>,
    pub color_hex: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UploadAttachmentResponse {
    pub attachment: Attachment,
    pub deduplicated: bool,
    pub detected_doi: Option<String>,
    pub detected_arxiv_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year_hint: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub venue_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateAnnotationInput {
    pub annotation_type: AnnotationType,
    pub page_number: i32,
    pub color_hex: String,
    pub position_json: Value,
    pub selected_text: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateAnnotationInput {
    pub color_hex: Option<String>,
    pub position_json: Option<Value>,
    pub selected_text: Option<Option<String>>,
    pub comment: Option<Option<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateNoteInput {
    pub item_id: Option<Uuid>,
    pub title: String,
    pub content_md: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateNoteInput {
    pub item_id: Option<Option<Uuid>>,
    pub title: Option<String>,
    pub content_md: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    pub imported: usize,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CitationStyleEntry {
    pub id: String,
    pub name: String,
    pub custom: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CustomStyleResponse {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UploadStyleInput {
    pub name: String,
    pub csl_id: Option<String>,
    pub csl_xml: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CitationClusterItemInput {
    pub item_id: Uuid,
    #[serde(default)]
    pub locator: Option<String>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
    #[serde(default)]
    pub suppress_author: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FormatCitationsInput {
    pub workspace_id: Option<Uuid>,
    #[serde(default)]
    pub item_ids: Vec<Uuid>,
    #[serde(default)]
    pub clusters: Option<Vec<Vec<CitationClusterItemInput>>>,
    #[serde(default)]
    pub locale: Option<String>,
    pub style: String,
    pub mode: Option<CitationMode>,
    pub format: Option<CitationFormat>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FormatCitationsResponse {
    pub style: String,
    pub mode: Option<CitationMode>,
    pub in_text: Vec<String>,
    pub bibliography: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SearchParams {
    pub q: String,
    pub collection_id: Option<Uuid>,
    pub tag_id: Option<Uuid>,
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub item: Item,
    pub rank: f32,
    pub matched_sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub hits: Vec<SearchHit>,
}

#[derive(sqlx::FromRow)]
struct ItemDbRow {
    id: String,
    workspace_id: String,
    item_type: String,
    citation_key: String,
    title: String,
    abstract_text: Option<String>,
    authors_json: String,
    year: Option<i64>,
    date_issued: Option<String>,
    venue: Option<String>,
    volume: Option<String>,
    issue: Option<String>,
    pages: Option<String>,
    publisher: Option<String>,
    doi: Option<String>,
    isbn: Option<String>,
    issn: Option<String>,
    arxiv_id: Option<String>,
    pmid: Option<String>,
    url: Option<String>,
    language: Option<String>,
    csl_json: String,
    extra_json: String,
    is_favorite: i64,
    is_read: i64,
    is_trashed: i64,
    trashed_at: Option<String>,
    version: i64,
    revision: Option<i64>,
    created_by: Option<String>,
    created_at: String,
    updated_at: String,
    deleted_at: Option<String>,
    #[sqlx(default)]
    has_pdf: Option<i64>,
}

impl ItemDbRow {
    fn into_item(self) -> DesktopResult<Item> {
        let authors: Vec<Author> = serde_json::from_str(&self.authors_json).unwrap_or_default();
        let csl_json: Value = serde_json::from_str(&self.csl_json).unwrap_or(Value::Object(Default::default()));
        let extra_json: Value = serde_json::from_str(&self.extra_json).unwrap_or(Value::Object(Default::default()));
        Ok(Item {
            id: parse_uuid(&self.id)?,
            workspace_id: parse_uuid(&self.workspace_id)?,
            item_type: ItemType::from_csl_str(&self.item_type),
            citation_key: self.citation_key,
            title: self.title,
            abstract_text: self.abstract_text,
            authors,
            year: self.year.map(|y| y as i32),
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
            extra_json,
            is_favorite: self.is_favorite != 0,
            is_read: self.is_read != 0,
            is_trashed: self.is_trashed != 0,
            trashed_at: self.trashed_at.as_deref().map(parse_dt),
            version: self.version as i32,
            revision: self.revision,
            created_by: self.created_by.as_deref().and_then(|s| Uuid::parse_str(s).ok()),
            created_at: parse_dt(&self.created_at),
            updated_at: parse_dt(&self.updated_at),
            deleted_at: self.deleted_at.as_deref().map(parse_dt),
            has_pdf: self.has_pdf.map(|v| v != 0),
        })
    }
}

/// Offline-first SQLite + FTS5 database and content-addressed blob store.
#[derive(Clone)]
pub struct DesktopDb {
    pub pool: SqlitePool,
    pub blobs_dir: PathBuf,
}

impl DesktopDb {
    pub async fn open(data_dir: &Path) -> DesktopResult<Self> {
        tokio::fs::create_dir_all(data_dir).await?;
        let blobs_dir = data_dir.join("blobs");
        tokio::fs::create_dir_all(&blobs_dir).await?;
        let db_path = data_dir.join("sitasia.db");

        let opts = SqliteConnectOptions::new()
            .filename(&db_path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(opts)
            .await?;

        sqlx::migrate!("./migrations").run(&pool).await?;

        let db = Self { pool, blobs_dir };
        db.seed_defaults_if_empty().await?;
        Ok(db)
    }

    async fn seed_defaults_if_empty(&self) -> DesktopResult<()> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM local_user")
            .fetch_one(&self.pool)
            .await?;
        if count > 0 {
            return Ok(());
        }

        let now = Utc::now().to_rfc3339();
        let uid = Uuid::now_v7().to_string();
        let wid = Uuid::now_v7().to_string();
        sqlx::query(
            "INSERT INTO local_user (id, email, username, display_name, created_at, updated_at) VALUES (?1, 'local@sitasia.desktop', 'local', 'Local Researcher', ?2, ?2)",
        )
        .bind(&uid)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        sqlx::query(
            "INSERT INTO workspaces (id, name, slug, type, owner_id, created_at) VALUES (?1, 'My Library', 'my-library', 'personal', ?2, ?3)",
        )
        .bind(&wid)
        .bind(&uid)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        sqlx::query("INSERT INTO sync_state (workspace_id, last_revision) VALUES (?1, 0)")
            .bind(&wid)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    pub async fn get_setting(&self, key: &str) -> DesktopResult<Option<String>> {
        let val = sqlx::query_scalar::<_, String>("SELECT value FROM app_settings WHERE key = ?1")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(val)
    }

    pub async fn set_setting(&self, key: &str, value: &str) -> DesktopResult<()> {
        sqlx::query(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    fn blob_path(&self, sha256: &str) -> DesktopResult<(String, PathBuf)> {
        let valid = validate_sha256_hex(sha256)?;
        let key = format!("{}/{}/{}", &valid[0..2], &valid[2..4], valid);
        let path = self.blobs_dir.join(&valid[0..2]).join(&valid[2..4]).join(&valid);
        Ok((key, path))
    }

    /// Return the desktop app data directory backing this SQLite database and blob store.
    pub fn data_dir(&self) -> PathBuf {
        self.blobs_dir
            .parent()
            .unwrap_or(&self.blobs_dir)
            .to_path_buf()
    }

    pub async fn put_blob(&self, sha256: &str, data: &[u8]) -> DesktopResult<(String, bool)> {
        let (key, path) = self.blob_path(sha256)?;
        if tokio::fs::try_exists(&path).await.unwrap_or(false) {
            return Ok((key, true));
        }
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let tmp = path.with_extension(format!("tmp-{}", Uuid::now_v7()));
        tokio::fs::write(&tmp, data).await?;
        tokio::fs::rename(&tmp, &path).await?;
        Ok((key, false))
    }

    pub async fn read_blob(&self, sha256: &str) -> DesktopResult<Vec<u8>> {
        let (_, path) = self.blob_path(sha256)?;
        let bytes = tokio::fs::read(&path).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                DesktopError::NotFound("Attachment blob not found".to_string())
            } else {
                DesktopError::Io(e)
            }
        })?;
        Ok(bytes)
    }

    async fn enqueue_outbox(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        workspace_id: Uuid,
        entity_type: &str,
        entity_id: Uuid,
        operation: &str,
        base_version: i32,
        payload: &Value,
    ) -> DesktopResult<()> {
        let payload_str = serde_json::to_string(payload)?;
        sqlx::query(
            r#"
            INSERT INTO sync_outbox (workspace_id, entity_type, entity_id, operation, base_version, payload_json, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            "#,
        )
        .bind(workspace_id.to_string())
        .bind(entity_type)
        .bind(entity_id.to_string())
        .bind(operation)
        .bind(base_version)
        .bind(payload_str)
        .bind(Utc::now().to_rfc3339())
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub async fn rebuild_item_fts(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        item_id: Uuid,
    ) -> DesktopResult<()> {
        let id_str = item_id.to_string();
        sqlx::query("DELETE FROM items_fts WHERE item_id = ?1")
            .bind(&id_str)
            .execute(&mut **tx)
            .await?;

        let row = sqlx::query_as::<
            _,
            (
                String,
                String,
                String,
                Option<String>,
                Option<String>,
                Option<String>,
                String,
                Option<String>,
            ),
        >(
            r#"
            SELECT workspace_id, title, authors_text, abstract_text, venue, doi, citation_key, deleted_at
            FROM items WHERE id = ?1
            "#,
        )
        .bind(&id_str)
        .fetch_optional(&mut **tx)
        .await?;

        let Some((ws_id, title, authors_text, abstract_text, venue, doi, citation_key, deleted_at)) = row else {
            return Ok(());
        };
        if deleted_at.is_some() {
            return Ok(());
        }

        let notes_rows = sqlx::query_as::<_, (String, String)>(
            "SELECT title, content_md FROM notes WHERE item_id = ?1 AND deleted_at IS NULL",
        )
        .bind(&id_str)
        .fetch_all(&mut **tx)
        .await?;
        let notes_text = notes_rows
            .into_iter()
            .map(|(t, c)| format!("{t} {c}"))
            .collect::<Vec<_>>()
            .join("\n");

        let att_rows = sqlx::query_scalar::<_, Option<String>>(
            "SELECT extracted_text FROM attachments WHERE item_id = ?1 AND deleted_at IS NULL",
        )
        .bind(&id_str)
        .fetch_all(&mut **tx)
        .await?;
        let extracted_text = att_rows
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n");

        sqlx::query(
            r#"
            INSERT INTO items_fts (item_id, workspace_id, title, authors_text, abstract_text, venue, doi, citation_key, notes_text, extracted_text)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            "#,
        )
        .bind(&id_str)
        .bind(&ws_id)
        .bind(&title)
        .bind(&authors_text)
        .bind(abstract_text.unwrap_or_default())
        .bind(venue.unwrap_or_default())
        .bind(doi.unwrap_or_default())
        .bind(&citation_key)
        .bind(notes_text)
        .bind(extracted_text)
        .execute(&mut **tx)
        .await?;

        Ok(())
    }

    async fn maybe_auto_export_bib(&self, workspace_id: Uuid) {
        let key = format!("auto_export_bib:{workspace_id}");
        if let Ok(Some(path_str)) = self.get_setting(&key).await {
            if !path_str.trim().is_empty() {
                let path = PathBuf::from(path_str);
                let _ = export_workspace_bibtex_to_file(self, workspace_id, &path).await;
            }
        }
    }

    // ---- User & Workspaces ----

    pub async fn get_local_user(&self) -> DesktopResult<User> {
        let row = sqlx::query_as::<_, (String, String, String, String, String, String)>(
            "SELECT id, email, username, display_name, created_at, updated_at FROM local_user LIMIT 1",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(User {
            id: parse_uuid(&row.0)?,
            email: row.1,
            username: row.2,
            display_name: row.3,
            created_at: parse_dt(&row.4),
            updated_at: parse_dt(&row.5),
        })
    }

    pub async fn list_workspaces(&self) -> DesktopResult<Vec<Workspace>> {
        let rows = sqlx::query_as::<_, (String, String, String, String, String, String)>(
            "SELECT id, name, slug, type, owner_id, created_at FROM workspaces ORDER BY created_at ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(Workspace {
                id: parse_uuid(&r.0)?,
                name: r.1,
                slug: r.2,
                workspace_type: if r.3 == "group" {
                    WorkspaceType::Group
                } else {
                    WorkspaceType::Personal
                },
                owner_id: parse_uuid(&r.4)?,
                created_at: parse_dt(&r.5),
            });
        }
        Ok(out)
    }

    pub async fn create_workspace(&self, name: &str, workspace_type: WorkspaceType) -> DesktopResult<Workspace> {
        let user = self.get_local_user().await?;
        let id = Uuid::now_v7();
        let slug = format!(
            "{}-{}",
            name.to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .trim_matches('-'),
            &id.simple().to_string()[..8]
        );
        let now = Utc::now();
        let t_str = match workspace_type {
            WorkspaceType::Personal => "personal",
            WorkspaceType::Group => "group",
        };
        sqlx::query(
            "INSERT INTO workspaces (id, name, slug, type, owner_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .bind(id.to_string())
        .bind(name.trim())
        .bind(&slug)
        .bind(t_str)
        .bind(user.id.to_string())
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(Workspace {
            id,
            name: name.trim().to_string(),
            slug,
            workspace_type,
            owner_id: user.id,
            created_at: now,
        })
    }

    pub async fn delete_workspace(&self, wid: Uuid) -> DesktopResult<()> {
        let wid_str = wid.to_string();
        let ws_type = sqlx::query_scalar::<_, String>("SELECT type FROM workspaces WHERE id = ?1")
            .bind(&wid_str)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| DesktopError::NotFound(format!("Workspace {wid} not found")))?;

        if ws_type != "group" {
            return Err(DesktopError::BadRequest(
                "Personal workspace cannot be deleted".to_string(),
            ));
        }

        let mut tx = self.pool.begin().await?;
        let settings_pattern = format!("%:{wid_str}");
        sqlx::query("DELETE FROM items_fts WHERE workspace_id = ?1")
            .bind(&wid_str)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM sync_outbox WHERE workspace_id = ?1")
            .bind(&wid_str)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM sync_state WHERE workspace_id = ?1")
            .bind(&wid_str)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM app_settings WHERE key LIKE ?1")
            .bind(&settings_pattern)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM workspaces WHERE id = ?1")
            .bind(&wid_str)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    // ---- Items ----

    pub async fn list_items(&self, wid: Uuid, params: ListItemsParams) -> DesktopResult<Vec<Item>> {
        let limit = params.limit.unwrap_or(500).clamp(1, 5000);
        let offset = params.offset.unwrap_or(0).max(0);
        let is_trashed = if params.is_trashed.unwrap_or(false) { 1i64 } else { 0i64 };
        let fav = params.is_favorite.map(|b| if b { 1i64 } else { 0i64 });
        let read = params.is_read.map(|b| if b { 1i64 } else { 0i64 });
        let cid = params.collection_id.map(|u| u.to_string());
        let tid = params.tag_id.map(|u| u.to_string());
        let has_pdf = params.has_pdf.map(|b| if b { 1i64 } else { 0i64 });

        let rows = sqlx::query_as::<_, ItemDbRow>(
            r#"
            SELECT i.id, i.workspace_id, i.item_type, i.citation_key, i.title, i.abstract_text,
                   i.authors_json, i.year, i.date_issued, i.venue, i.volume, i.issue, i.pages,
                   i.publisher, i.doi, i.isbn, i.issn, i.arxiv_id, i.pmid, i.url, i.language,
                   i.csl_json, i.extra_json, i.is_favorite, i.is_read, i.is_trashed, i.trashed_at,
                   i.version, i.revision, i.created_by, i.created_at, i.updated_at, i.deleted_at,
                   CASE WHEN EXISTS (
                       SELECT 1 FROM attachments a
                       WHERE a.item_id = i.id AND a.deleted_at IS NULL AND a.mime_type = 'application/pdf'
                   ) THEN 1 ELSE 0 END AS has_pdf
            FROM items i
            WHERE i.workspace_id = ?1
              AND i.deleted_at IS NULL
              AND i.is_trashed = ?2
              AND (?3 IS NULL OR i.is_favorite = ?3)
              AND (?4 IS NULL OR i.is_read = ?4)
              AND (?5 IS NULL OR EXISTS (
                  SELECT 1 FROM item_collections ic WHERE ic.item_id = i.id AND ic.collection_id = ?5
              ))
              AND (?6 IS NULL OR EXISTS (
                  SELECT 1 FROM item_tags it WHERE it.item_id = i.id AND it.tag_id = ?6
              ))
              AND (?7 IS NULL OR (CASE WHEN EXISTS (
                  SELECT 1 FROM attachments a
                  WHERE a.item_id = i.id AND a.deleted_at IS NULL AND a.mime_type = 'application/pdf'
              ) THEN 1 ELSE 0 END) = ?7)
            ORDER BY i.updated_at DESC
            LIMIT ?8 OFFSET ?9
            "#,
        )
        .bind(wid.to_string())
        .bind(is_trashed)
        .bind(fav)
        .bind(read)
        .bind(cid)
        .bind(tid)
        .bind(has_pdf)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(ItemDbRow::into_item).collect()
    }

    pub async fn get_item(&self, wid: Uuid, id: Uuid) -> DesktopResult<Item> {
        let row = sqlx::query_as::<_, ItemDbRow>(
            r#"
            SELECT id, workspace_id, item_type, citation_key, title, abstract_text,
                   authors_json, year, date_issued, venue, volume, issue, pages,
                   publisher, doi, isbn, issn, arxiv_id, pmid, url, language,
                   csl_json, extra_json, is_favorite, is_read, is_trashed, trashed_at,
                   version, revision, created_by, created_at, updated_at, deleted_at
            FROM items
            WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL
            "#,
        )
        .bind(id.to_string())
        .bind(wid.to_string())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DesktopError::NotFound("Item not found".to_string()))?;
        row.into_item()
    }

    async fn upsert_item_row_tx(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        item: &Item,
    ) -> DesktopResult<()> {
        let authors_json = serde_json::to_string(&item.authors)?;
        let authors_text = build_authors_text(&item.authors);
        let csl_json = serde_json::to_string(&item.csl_json)?;
        let extra_json = serde_json::to_string(&item.extra_json)?;

        sqlx::query(
            r#"
            INSERT INTO items (
                id, workspace_id, item_type, citation_key, title, abstract_text,
                authors_json, authors_text, year, date_issued, venue, volume, issue,
                pages, publisher, doi, isbn, issn, arxiv_id, pmid, url, language,
                csl_json, extra_json, is_favorite, is_read, is_trashed, trashed_at,
                version, revision, created_by, created_at, updated_at, deleted_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26, ?27, ?28,
                ?29, ?30, ?31, ?32, ?33, ?34
            )
            ON CONFLICT(id) DO UPDATE SET
                item_type = excluded.item_type,
                citation_key = excluded.citation_key,
                title = excluded.title,
                abstract_text = excluded.abstract_text,
                authors_json = excluded.authors_json,
                authors_text = excluded.authors_text,
                year = excluded.year,
                date_issued = excluded.date_issued,
                venue = excluded.venue,
                volume = excluded.volume,
                issue = excluded.issue,
                pages = excluded.pages,
                publisher = excluded.publisher,
                doi = excluded.doi,
                isbn = excluded.isbn,
                issn = excluded.issn,
                arxiv_id = excluded.arxiv_id,
                pmid = excluded.pmid,
                url = excluded.url,
                language = excluded.language,
                csl_json = excluded.csl_json,
                extra_json = excluded.extra_json,
                is_favorite = excluded.is_favorite,
                is_read = excluded.is_read,
                is_trashed = excluded.is_trashed,
                trashed_at = excluded.trashed_at,
                version = excluded.version,
                revision = excluded.revision,
                updated_at = excluded.updated_at,
                deleted_at = excluded.deleted_at
            "#,
        )
        .bind(item.id.to_string())
        .bind(item.workspace_id.to_string())
        .bind(item.item_type.as_csl_str())
        .bind(&item.citation_key)
        .bind(&item.title)
        .bind(&item.abstract_text)
        .bind(authors_json)
        .bind(authors_text)
        .bind(item.year.map(|y| y as i64))
        .bind(&item.date_issued)
        .bind(&item.venue)
        .bind(&item.volume)
        .bind(&item.issue)
        .bind(&item.pages)
        .bind(&item.publisher)
        .bind(&item.doi)
        .bind(&item.isbn)
        .bind(&item.issn)
        .bind(&item.arxiv_id)
        .bind(&item.pmid)
        .bind(&item.url)
        .bind(&item.language)
        .bind(csl_json)
        .bind(extra_json)
        .bind(if item.is_favorite { 1i64 } else { 0i64 })
        .bind(if item.is_read { 1i64 } else { 0i64 })
        .bind(if item.is_trashed { 1i64 } else { 0i64 })
        .bind(item.trashed_at.map(|d| d.to_rfc3339()))
        .bind(item.version as i64)
        .bind(item.revision)
        .bind(item.created_by.map(|u| u.to_string()))
        .bind(item.created_at.to_rfc3339())
        .bind(item.updated_at.to_rfc3339())
        .bind(item.deleted_at.map(|d| d.to_rfc3339()))
        .execute(&mut **tx)
        .await?;

        self.rebuild_item_fts(tx, item.id).await?;
        Ok(())
    }

    pub async fn create_item(&self, wid: Uuid, draft: ItemDraft) -> DesktopResult<Item> {
        if draft.title.trim().is_empty() {
            return Err(DesktopError::BadRequest("Item title cannot be empty".to_string()));
        }
        let user = self.get_local_user().await?;
        let item = draft.into_item(wid, Some(user.id));

        let mut tx = self.pool.begin().await?;
        self.upsert_item_row_tx(&mut tx, &item).await?;
        let payload = serde_json::to_value(&item)?;
        self.enqueue_outbox(&mut tx, wid, "item", item.id, "upsert", 0, &payload)
            .await?;
        tx.commit().await?;

        self.maybe_auto_export_bib(wid).await;
        Ok(item)
    }

    pub async fn update_item(
        &self,
        wid: Uuid,
        id: Uuid,
        input: UpdateItemInput,
    ) -> DesktopResult<Item> {
        let mut item = self.get_item(wid, id).await?;
        let base_version = item.version;

        if let Some(t) = input.item_type { item.item_type = t; }
        if let Some(k) = input.citation_key {
            if !k.trim().is_empty() { item.citation_key = k.trim().to_string(); }
        }
        if let Some(title) = input.title {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                return Err(DesktopError::BadRequest("Item title cannot be empty".to_string()));
            }
            item.title = trimmed.to_string();
        }
        if let Some(v) = input.abstract_text { item.abstract_text = v; }
        if let Some(v) = input.authors { item.authors = v; }
        if let Some(v) = input.year { item.year = v; }
        if let Some(v) = input.date_issued { item.date_issued = v; }
        if let Some(v) = input.venue { item.venue = v; }
        if let Some(v) = input.volume { item.volume = v; }
        if let Some(v) = input.issue { item.issue = v; }
        if let Some(v) = input.pages { item.pages = v; }
        if let Some(v) = input.publisher { item.publisher = v; }
        if let Some(v) = input.doi {
            item.doi = v.map(|d| normalize_doi(&d)).filter(|d| !d.is_empty());
        }
        if let Some(v) = input.isbn { item.isbn = v; }
        if let Some(v) = input.issn { item.issn = v; }
        if let Some(v) = input.arxiv_id { item.arxiv_id = v; }
        if let Some(v) = input.pmid { item.pmid = v; }
        if let Some(v) = input.url { item.url = v; }
        if let Some(v) = input.language { item.language = v; }
        if let Some(v) = input.extra_json { item.extra_json = v; }
        if let Some(v) = input.is_favorite { item.is_favorite = v; }
        if let Some(v) = input.is_read { item.is_read = v; }
        if let Some(trashed) = input.is_trashed {
            item.is_trashed = trashed;
            item.trashed_at = trashed.then(Utc::now);
        }
        if item.citation_key.trim().is_empty() {
            item.citation_key = generate_citation_key(&item.authors, item.year, &item.title);
        }
        item.version = item.version.saturating_add(1);
        item.updated_at = Utc::now();
        item.refresh_csl_json();

        let mut tx = self.pool.begin().await?;
        self.upsert_item_row_tx(&mut tx, &item).await?;
        let payload = serde_json::to_value(&item)?;
        self.enqueue_outbox(&mut tx, wid, "item", item.id, "upsert", base_version, &payload)
            .await?;
        tx.commit().await?;

        self.maybe_auto_export_bib(wid).await;
        Ok(item)
    }

    pub async fn delete_item(&self, wid: Uuid, id: Uuid) -> DesktopResult<()> {
        let item = self.get_item(wid, id).await?;
        let now = Utc::now();
        let next_ver = item.version.saturating_add(1);

        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE items SET deleted_at = ?1, updated_at = ?1, version = ?2 WHERE id = ?3 AND workspace_id = ?4")
            .bind(now.to_rfc3339())
            .bind(next_ver as i64)
            .bind(id.to_string())
            .bind(wid.to_string())
            .execute(&mut *tx)
            .await?;
        self.rebuild_item_fts(&mut tx, id).await?;
        self.enqueue_outbox(
            &mut tx,
            wid,
            "item",
            id,
            "delete",
            item.version,
            &serde_json::json!({ "id": id, "deleted_at": now, "version": next_ver }),
        )
        .await?;
        tx.commit().await?;

        self.maybe_auto_export_bib(wid).await;
        Ok(())
    }

    async fn insert_new_item_fast_tx(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        item: &Item,
    ) -> DesktopResult<()> {
        let id_str = item.id.to_string();
        let ws_str = item.workspace_id.to_string();
        let authors_json = serde_json::to_string(&item.authors)?;
        let authors_text = build_authors_text(&item.authors);
        let csl_json = serde_json::to_string(&item.csl_json)?;
        let extra_json = serde_json::to_string(&item.extra_json)?;

        sqlx::query(
            r#"
            INSERT INTO items (
                id, workspace_id, item_type, citation_key, title, abstract_text,
                authors_json, authors_text, year, date_issued, venue, volume, issue,
                pages, publisher, doi, isbn, issn, arxiv_id, pmid, url, language,
                csl_json, extra_json, is_favorite, is_read, is_trashed, trashed_at,
                version, revision, created_by, created_at, updated_at, deleted_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26, ?27, ?28,
                ?29, ?30, ?31, ?32, ?33, ?34
            )
            "#,
        )
        .bind(&id_str)
        .bind(&ws_str)
        .bind(item.item_type.as_csl_str())
        .bind(&item.citation_key)
        .bind(&item.title)
        .bind(&item.abstract_text)
        .bind(authors_json)
        .bind(&authors_text)
        .bind(item.year.map(|y| y as i64))
        .bind(&item.date_issued)
        .bind(&item.venue)
        .bind(&item.volume)
        .bind(&item.issue)
        .bind(&item.pages)
        .bind(&item.publisher)
        .bind(&item.doi)
        .bind(&item.isbn)
        .bind(&item.issn)
        .bind(&item.arxiv_id)
        .bind(&item.pmid)
        .bind(&item.url)
        .bind(&item.language)
        .bind(csl_json)
        .bind(extra_json)
        .bind(if item.is_favorite { 1i64 } else { 0i64 })
        .bind(if item.is_read { 1i64 } else { 0i64 })
        .bind(if item.is_trashed { 1i64 } else { 0i64 })
        .bind(item.trashed_at.map(|d| d.to_rfc3339()))
        .bind(item.version as i64)
        .bind(item.revision)
        .bind(item.created_by.map(|u| u.to_string()))
        .bind(item.created_at.to_rfc3339())
        .bind(item.updated_at.to_rfc3339())
        .bind(item.deleted_at.map(|d| d.to_rfc3339()))
        .execute(&mut **tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO items_fts (item_id, workspace_id, title, authors_text, abstract_text, venue, doi, citation_key, notes_text, extracted_text)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, '', '')
            "#,
        )
        .bind(&id_str)
        .bind(&ws_str)
        .bind(&item.title)
        .bind(&authors_text)
        .bind(item.abstract_text.as_deref().unwrap_or(""))
        .bind(item.venue.as_deref().unwrap_or(""))
        .bind(item.doi.as_deref().unwrap_or(""))
        .bind(&item.citation_key)
        .execute(&mut **tx)
        .await?;

        Ok(())
    }

    pub async fn import_items(
        &self,
        wid: Uuid,
        format: ReferenceFormat,
        content: &str,
        collection_id: Option<Uuid>,
    ) -> DesktopResult<ImportResult> {
        let drafts = parse_references(format, content)?;
        if drafts.is_empty() {
            return Ok(ImportResult {
                imported: 0,
                items: Vec::new(),
            });
        }

        let user = self.get_local_user().await?;
        let now_rfc3339 = Utc::now().to_rfc3339();
        let mut tx = self.pool.begin().await?;

        let existing_keys: Vec<String> = sqlx::query_scalar(
            "SELECT citation_key FROM items WHERE workspace_id = ?1 AND deleted_at IS NULL",
        )
        .bind(wid.to_string())
        .fetch_all(&mut *tx)
        .await?;
        let mut used_keys: std::collections::HashSet<String> = existing_keys
            .into_iter()
            .map(|k| k.trim().to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .collect();

        let cid_str = collection_id.map(|c| c.to_string());
        let mut created = Vec::with_capacity(drafts.len());
        for mut draft in drafts {
            if draft.title.trim().is_empty() {
                continue;
            }
            let base_key = draft
                .citation_key
                .clone()
                .filter(|k| !k.trim().is_empty())
                .unwrap_or_else(|| generate_citation_key(&draft.authors, draft.year, &draft.title));
            draft.citation_key = Some(disambiguate_citation_key(&base_key, &mut used_keys));

            let item = draft.into_item(wid, Some(user.id));
            self.insert_new_item_fast_tx(&mut tx, &item).await?;

            if let Some(ref cid) = cid_str {
                sqlx::query(
                    "INSERT OR IGNORE INTO item_collections (item_id, collection_id, added_at) VALUES (?1, ?2, ?3)",
                )
                .bind(item.id.to_string())
                .bind(cid)
                .bind(&now_rfc3339)
                .execute(&mut *tx)
                .await?;
            }

            let payload = serde_json::to_value(&item)?;
            self.enqueue_outbox(&mut tx, wid, "item", item.id, "upsert", 0, &payload)
                .await?;
            created.push(item);
        }

        tx.commit().await?;
        self.maybe_auto_export_bib(wid).await;

        Ok(ImportResult {
            imported: created.len(),
            items: created,
        })
    }

    pub async fn export_items(
        &self,
        wid: Uuid,
        format: ReferenceFormat,
        collection_id: Option<Uuid>,
    ) -> DesktopResult<String> {
        let items = self
            .list_items(
                wid,
                ListItemsParams {
                    collection_id,
                    is_trashed: Some(false),
                    limit: Some(5000),
                    ..Default::default()
                },
            )
            .await?;
        let drafts: Vec<ItemDraft> = items.iter().map(Item::to_draft).collect();
        Ok(export_references(format, &drafts)?)
    }

    pub async fn find_duplicates(&self, wid: Uuid, threshold: f64) -> DesktopResult<Vec<DuplicateCandidate>> {
        let items = self
            .list_items(
                wid,
                ListItemsParams {
                    is_trashed: Some(false),
                    limit: Some(5000),
                    ..Default::default()
                },
            )
            .await?;
        Ok(find_duplicates(
            &items,
            &DedupConfig {
                title_similarity_threshold: threshold.clamp(0.5, 1.0),
            },
        ))
    }

    pub async fn merge_items(
        &self,
        wid: Uuid,
        primary_id: Uuid,
        duplicate_id: Uuid,
    ) -> DesktopResult<Item> {
        if primary_id == duplicate_id {
            return Err(DesktopError::BadRequest("Cannot merge an item with itself".to_string()));
        }
        let primary = self.get_item(wid, primary_id).await?;
        let duplicate = self.get_item(wid, duplicate_id).await?;
        let merged = merge_items(&primary, &duplicate);

        let mut tx = self.pool.begin().await?;
        self.upsert_item_row_tx(&mut tx, &merged).await?;

        sqlx::query("INSERT OR IGNORE INTO item_collections (item_id, collection_id, added_at) SELECT ?1, collection_id, added_at FROM item_collections WHERE item_id = ?2")
            .bind(primary_id.to_string())
            .bind(duplicate_id.to_string())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM item_collections WHERE item_id = ?1")
            .bind(duplicate_id.to_string())
            .execute(&mut *tx)
            .await?;

        sqlx::query("INSERT OR IGNORE INTO item_tags (item_id, tag_id) SELECT ?1, tag_id FROM item_tags WHERE item_id = ?2")
            .bind(primary_id.to_string())
            .bind(duplicate_id.to_string())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM item_tags WHERE item_id = ?1")
            .bind(duplicate_id.to_string())
            .execute(&mut *tx)
            .await?;

        sqlx::query("UPDATE attachments SET item_id = ?1 WHERE item_id = ?2 AND workspace_id = ?3")
            .bind(primary_id.to_string())
            .bind(duplicate_id.to_string())
            .bind(wid.to_string())
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE notes SET item_id = ?1 WHERE item_id = ?2 AND workspace_id = ?3")
            .bind(primary_id.to_string())
            .bind(duplicate_id.to_string())
            .bind(wid.to_string())
            .execute(&mut *tx)
            .await?;

        let now = Utc::now();
        sqlx::query("UPDATE items SET deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2")
            .bind(now.to_rfc3339())
            .bind(duplicate_id.to_string())
            .execute(&mut *tx)
            .await?;
        self.rebuild_item_fts(&mut tx, primary_id).await?;
        self.rebuild_item_fts(&mut tx, duplicate_id).await?;
        self.enqueue_outbox(&mut tx, wid, "item", primary_id, "upsert", primary.version, &serde_json::to_value(&merged)?).await?;
        self.enqueue_outbox(&mut tx, wid, "item", duplicate_id, "delete", duplicate.version, &serde_json::json!({ "id": duplicate_id, "deleted_at": now })).await?;
        tx.commit().await?;

        self.maybe_auto_export_bib(wid).await;
        Ok(merged)
    }

    pub async fn merge_all_duplicates(
        &self,
        wid: Uuid,
        threshold: f64,
    ) -> DesktopResult<MergeAllResult> {
        let clamped = threshold.clamp(0.5, 1.0);
        let items = self
            .list_items(
                wid,
                ListItemsParams {
                    is_trashed: Some(false),
                    limit: Some(10_000),
                    ..Default::default()
                },
            )
            .await?;
        let candidates = find_duplicates(
            &items,
            &DedupConfig {
                title_similarity_threshold: clamped,
            },
        );
        let clusters = group_duplicate_clusters(&items, &candidates);
        if clusters.is_empty() {
            return Ok(MergeAllResult {
                merged_groups: 0,
                removed_count: 0,
                remaining_duplicates: candidates.len(),
            });
        }

        let item_map: std::collections::HashMap<Uuid, &Item> =
            items.iter().map(|i| (i.id, i)).collect();
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let wid_str = wid.to_string();

        let mut tx = self.pool.begin().await?;
        let mut removed_count = 0usize;
        let mut removed_ids = std::collections::HashSet::new();

        for (primary_id, dup_ids) in &clusters {
            let Some(&orig_primary) = item_map.get(primary_id) else {
                continue;
            };
            let mut merged = orig_primary.clone();
            let primary_str = primary_id.to_string();
            for dup_id in dup_ids {
                if let Some(&dup_item) = item_map.get(dup_id) {
                    merged = merge_items(&merged, dup_item);
                    let dup_str = dup_id.to_string();

                    sqlx::query("INSERT OR IGNORE INTO item_collections (item_id, collection_id, added_at) SELECT ?1, collection_id, added_at FROM item_collections WHERE item_id = ?2")
                        .bind(&primary_str)
                        .bind(&dup_str)
                        .execute(&mut *tx)
                        .await?;
                    sqlx::query("DELETE FROM item_collections WHERE item_id = ?1")
                        .bind(&dup_str)
                        .execute(&mut *tx)
                        .await?;

                    sqlx::query("INSERT OR IGNORE INTO item_tags (item_id, tag_id) SELECT ?1, tag_id FROM item_tags WHERE item_id = ?2")
                        .bind(&primary_str)
                        .bind(&dup_str)
                        .execute(&mut *tx)
                        .await?;
                    sqlx::query("DELETE FROM item_tags WHERE item_id = ?1")
                        .bind(&dup_str)
                        .execute(&mut *tx)
                        .await?;

                    sqlx::query("UPDATE attachments SET item_id = ?1 WHERE item_id = ?2 AND workspace_id = ?3")
                        .bind(&primary_str)
                        .bind(&dup_str)
                        .bind(&wid_str)
                        .execute(&mut *tx)
                        .await?;
                    sqlx::query("UPDATE notes SET item_id = ?1 WHERE item_id = ?2 AND workspace_id = ?3")
                        .bind(&primary_str)
                        .bind(&dup_str)
                        .bind(&wid_str)
                        .execute(&mut *tx)
                        .await?;

                    sqlx::query("UPDATE items SET deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2")
                        .bind(&now_str)
                        .bind(&dup_str)
                        .execute(&mut *tx)
                        .await?;
                    sqlx::query("DELETE FROM items_fts WHERE item_id = ?1")
                        .bind(&dup_str)
                        .execute(&mut *tx)
                        .await?;
                    self.enqueue_outbox(
                        &mut tx,
                        wid,
                        "item",
                        *dup_id,
                        "delete",
                        dup_item.version,
                        &serde_json::json!({ "id": dup_id, "deleted_at": now }),
                    )
                    .await?;
                    removed_ids.insert(*dup_id);
                    removed_count += 1;
                }
            }

            self.upsert_item_row_tx(&mut tx, &merged).await?;
            self.enqueue_outbox(
                &mut tx,
                wid,
                "item",
                *primary_id,
                "upsert",
                orig_primary.version,
                &serde_json::to_value(&merged)?,
            )
            .await?;
        }

        tx.commit().await?;
        self.maybe_auto_export_bib(wid).await;

        let remaining_items: Vec<Item> = items
            .into_iter()
            .filter(|i| !removed_ids.contains(&i.id))
            .collect();
        let remaining_duplicates = find_duplicates(
            &remaining_items,
            &DedupConfig {
                title_similarity_threshold: clamped,
            },
        )
        .len();

        Ok(MergeAllResult {
            merged_groups: clusters.len(),
            removed_count,
            remaining_duplicates,
        })
    }

    pub async fn find_item_by_doi(&self, wid: Uuid, doi: &str) -> DesktopResult<Option<Item>> {
        let norm = normalize_doi(doi);
        let row = sqlx::query_as::<_, ItemDbRow>(
            r#"
            SELECT id, workspace_id, item_type, citation_key, title, abstract_text,
                   authors_json, year, date_issued, venue, volume, issue, pages,
                   publisher, doi, isbn, issn, arxiv_id, pmid, url, language,
                   csl_json, extra_json, is_favorite, is_read, is_trashed, trashed_at,
                   version, revision, created_by, created_at, updated_at, deleted_at
            FROM items
            WHERE workspace_id = ?1 AND LOWER(doi) = ?2 AND deleted_at IS NULL
            LIMIT 1
            "#,
        )
        .bind(wid.to_string())
        .bind(norm)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(r) => Ok(Some(r.into_item()?)),
            None => Ok(None),
        }
    }

    // ---- Collections ----

    pub async fn list_collections(&self, wid: Uuid) -> DesktopResult<Vec<Collection>> {
        let rows = sqlx::query_as::<_, (String, String, Option<String>, String, Option<String>, i64, i64, Option<i64>, String, Option<String>)>(
            "SELECT id, workspace_id, parent_id, name, icon, sort_order, version, revision, updated_at, deleted_at FROM collections WHERE workspace_id = ?1 AND deleted_at IS NULL ORDER BY sort_order ASC, name ASC",
        )
        .bind(wid.to_string())
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(Collection {
                id: parse_uuid(&r.0)?,
                workspace_id: parse_uuid(&r.1)?,
                parent_id: r.2.as_deref().and_then(|s| Uuid::parse_str(s).ok()),
                name: r.3,
                icon: r.4,
                sort_order: r.5 as i32,
                version: r.6 as i32,
                revision: r.7,
                updated_at: parse_dt(&r.8),
                deleted_at: r.9.as_deref().map(parse_dt),
            });
        }
        Ok(out)
    }

    pub async fn create_collection(&self, wid: Uuid, input: CreateCollectionInput) -> DesktopResult<Collection> {
        let col = Collection {
            id: Uuid::now_v7(),
            workspace_id: wid,
            parent_id: input.parent_id,
            name: input.name.trim().to_string(),
            icon: input.icon,
            sort_order: 0,
            version: 1,
            revision: None,
            updated_at: Utc::now(),
            deleted_at: None,
        };
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO collections (id, workspace_id, parent_id, name, icon, sort_order, version, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 0, 1, ?6)",
        )
        .bind(col.id.to_string())
        .bind(wid.to_string())
        .bind(col.parent_id.map(|u| u.to_string()))
        .bind(&col.name)
        .bind(&col.icon)
        .bind(col.updated_at.to_rfc3339())
        .execute(&mut *tx)
        .await?;
        self.enqueue_outbox(&mut tx, wid, "collection", col.id, "upsert", 0, &serde_json::to_value(&col)?).await?;
        tx.commit().await?;
        Ok(col)
    }

    pub async fn update_collection(&self, wid: Uuid, cid: Uuid, input: UpdateCollectionInput) -> DesktopResult<Collection> {
        let all = self.list_collections(wid).await?;
        let mut col = all.into_iter().find(|c| c.id == cid).ok_or_else(|| DesktopError::NotFound("Collection not found".to_string()))?;
        let base_version = col.version;
        if let Some(name) = input.name { col.name = name.trim().to_string(); }
        if let Some(parent_id) = input.parent_id { col.parent_id = parent_id; }
        if let Some(icon) = input.icon { col.icon = icon; }
        if let Some(sort_order) = input.sort_order { col.sort_order = sort_order; }
        col.version = col.version.saturating_add(1);
        col.updated_at = Utc::now();

        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE collections SET parent_id = ?1, name = ?2, icon = ?3, sort_order = ?4, version = ?5, updated_at = ?6 WHERE id = ?7 AND workspace_id = ?8")
            .bind(col.parent_id.map(|u| u.to_string()))
            .bind(&col.name)
            .bind(&col.icon)
            .bind(col.sort_order as i64)
            .bind(col.version as i64)
            .bind(col.updated_at.to_rfc3339())
            .bind(cid.to_string())
            .bind(wid.to_string())
            .execute(&mut *tx)
            .await?;
        self.enqueue_outbox(&mut tx, wid, "collection", cid, "upsert", base_version, &serde_json::to_value(&col)?).await?;
        tx.commit().await?;
        Ok(col)
    }

    pub async fn delete_collection(&self, wid: Uuid, cid: Uuid) -> DesktopResult<()> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        let ver: Option<i64> = sqlx::query_scalar("SELECT version FROM collections WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL")
            .bind(cid.to_string())
            .bind(wid.to_string())
            .fetch_optional(&mut *tx)
            .await?;
        let base_ver = ver.ok_or_else(|| DesktopError::NotFound("Collection not found".to_string()))? as i32;
        sqlx::query("UPDATE collections SET deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2")
            .bind(now.to_rfc3339())
            .bind(cid.to_string())
            .execute(&mut *tx)
            .await?;
        self.enqueue_outbox(&mut tx, wid, "collection", cid, "delete", base_ver, &serde_json::json!({ "id": cid, "deleted_at": now })).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn add_item_to_collection(&self, _wid: Uuid, cid: Uuid, item_id: Uuid) -> DesktopResult<()> {
        sqlx::query("INSERT OR IGNORE INTO item_collections (item_id, collection_id, added_at) VALUES (?1, ?2, ?3)")
            .bind(item_id.to_string())
            .bind(cid.to_string())
            .bind(Utc::now().to_rfc3339())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn remove_item_from_collection(&self, _wid: Uuid, cid: Uuid, item_id: Uuid) -> DesktopResult<()> {
        sqlx::query("DELETE FROM item_collections WHERE item_id = ?1 AND collection_id = ?2")
            .bind(item_id.to_string())
            .bind(cid.to_string())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ---- Tags ----

    pub async fn list_tags(&self, wid: Uuid) -> DesktopResult<Vec<Tag>> {
        let rows = sqlx::query_as::<_, (String, String, String, String, i64, Option<i64>, String, Option<String>)>(
            "SELECT id, workspace_id, name, color_hex, version, revision, updated_at, deleted_at FROM tags WHERE workspace_id = ?1 AND deleted_at IS NULL ORDER BY LOWER(name) ASC",
        )
        .bind(wid.to_string())
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(Tag {
                id: parse_uuid(&r.0)?,
                workspace_id: parse_uuid(&r.1)?,
                name: r.2,
                color_hex: r.3,
                version: r.4 as i32,
                revision: r.5,
                updated_at: parse_dt(&r.6),
                deleted_at: r.7.as_deref().map(parse_dt),
            });
        }
        Ok(out)
    }

    pub async fn create_tag(&self, wid: Uuid, input: CreateTagInput) -> DesktopResult<Tag> {
        let tag = Tag {
            id: Uuid::now_v7(),
            workspace_id: wid,
            name: input.name.trim().to_string(),
            color_hex: input.color_hex.trim().to_ascii_lowercase(),
            version: 1,
            revision: None,
            updated_at: Utc::now(),
            deleted_at: None,
        };
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO tags (id, workspace_id, name, color_hex, version, updated_at) VALUES (?1, ?2, ?3, ?4, 1, ?5)")
            .bind(tag.id.to_string())
            .bind(wid.to_string())
            .bind(&tag.name)
            .bind(&tag.color_hex)
            .bind(tag.updated_at.to_rfc3339())
            .execute(&mut *tx)
            .await?;
        self.enqueue_outbox(&mut tx, wid, "tag", tag.id, "upsert", 0, &serde_json::to_value(&tag)?).await?;
        tx.commit().await?;
        Ok(tag)
    }

    pub async fn update_tag(&self, wid: Uuid, tid: Uuid, input: UpdateTagInput) -> DesktopResult<Tag> {
        let all = self.list_tags(wid).await?;
        let mut tag = all.into_iter().find(|t| t.id == tid).ok_or_else(|| DesktopError::NotFound("Tag not found".to_string()))?;
        let base_ver = tag.version;
        if let Some(name) = input.name { tag.name = name.trim().to_string(); }
        if let Some(color) = input.color_hex { tag.color_hex = color.trim().to_ascii_lowercase(); }
        tag.version = tag.version.saturating_add(1);
        tag.updated_at = Utc::now();

        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE tags SET name = ?1, color_hex = ?2, version = ?3, updated_at = ?4 WHERE id = ?5 AND workspace_id = ?6")
            .bind(&tag.name)
            .bind(&tag.color_hex)
            .bind(tag.version as i64)
            .bind(tag.updated_at.to_rfc3339())
            .bind(tid.to_string())
            .bind(wid.to_string())
            .execute(&mut *tx)
            .await?;
        self.enqueue_outbox(&mut tx, wid, "tag", tid, "upsert", base_ver, &serde_json::to_value(&tag)?).await?;
        tx.commit().await?;
        Ok(tag)
    }

    pub async fn delete_tag(&self, wid: Uuid, tid: Uuid) -> DesktopResult<()> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        let ver: Option<i64> = sqlx::query_scalar("SELECT version FROM tags WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL")
            .bind(tid.to_string())
            .bind(wid.to_string())
            .fetch_optional(&mut *tx)
            .await?;
        let base_ver = ver.ok_or_else(|| DesktopError::NotFound("Tag not found".to_string()))? as i32;
        sqlx::query("UPDATE tags SET deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2")
            .bind(now.to_rfc3339())
            .bind(tid.to_string())
            .execute(&mut *tx)
            .await?;
        self.enqueue_outbox(&mut tx, wid, "tag", tid, "delete", base_ver, &serde_json::json!({ "id": tid, "deleted_at": now })).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn add_tag_to_item(&self, _wid: Uuid, tid: Uuid, item_id: Uuid) -> DesktopResult<()> {
        sqlx::query("INSERT OR IGNORE INTO item_tags (item_id, tag_id) VALUES (?1, ?2)")
            .bind(item_id.to_string())
            .bind(tid.to_string())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn remove_tag_from_item(&self, _wid: Uuid, tid: Uuid, item_id: Uuid) -> DesktopResult<()> {
        sqlx::query("DELETE FROM item_tags WHERE item_id = ?1 AND tag_id = ?2")
            .bind(item_id.to_string())
            .bind(tid.to_string())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ---- Attachments ----

    pub async fn list_attachments(&self, wid: Uuid, item_id: Uuid) -> DesktopResult<Vec<Attachment>> {
        let rows = sqlx::query_as::<_, (String, String, String, String, String, i64, String, String, Option<String>, Option<i64>, i64, Option<i64>, String, String, Option<String>)>(
            "SELECT id, workspace_id, item_id, file_name, mime_type, file_size, sha256_hash, storage_key, extracted_text, page_count, version, revision, created_at, updated_at, deleted_at FROM attachments WHERE workspace_id = ?1 AND item_id = ?2 AND deleted_at IS NULL ORDER BY created_at DESC",
        )
        .bind(wid.to_string())
        .bind(item_id.to_string())
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(Attachment {
                id: parse_uuid(&r.0)?,
                workspace_id: parse_uuid(&r.1)?,
                item_id: parse_uuid(&r.2)?,
                file_name: r.3,
                mime_type: r.4,
                file_size: r.5,
                sha256_hash: r.6,
                storage_key: r.7,
                extracted_text: r.8,
                page_count: r.9.map(|p| p as i32),
                version: r.10 as i32,
                revision: r.11,
                created_at: parse_dt(&r.12),
                updated_at: parse_dt(&r.13),
                deleted_at: r.14.as_deref().map(parse_dt),
            });
        }
        Ok(out)
    }

    pub async fn attachment_hash_exists(&self, wid: Uuid, sha256: &str) -> DesktopResult<bool> {
        let exists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM attachments WHERE workspace_id = ?1 AND sha256_hash = ?2 AND deleted_at IS NULL",
        )
        .bind(wid.to_string())
        .bind(sha256)
        .fetch_one(&self.pool)
        .await?;
        Ok(exists > 0)
    }

    pub async fn upload_attachment(
        &self,
        wid: Uuid,
        item_id: Uuid,
        file_name: String,
        mime_type: String,
        bytes: Vec<u8>,
    ) -> DesktopResult<UploadAttachmentResponse> {
        let safe_name = sanitize_attachment_name(&file_name);
        let (normalized_mime, is_pdf) =
            validate_desktop_attachment(&safe_name, &mime_type, &bytes)?;

        let sha256_hash = sha256_bytes(&bytes);
        let (storage_key, deduplicated) = self.put_blob(&sha256_hash, &bytes).await?;

        let mut extracted_text = None;
        let mut page_count = None;
        let mut detected_doi = None;
        let mut detected_arxiv_id = None;
        let mut title_hint = None;
        let mut author_hint = None;
        let mut year_hint = None;
        let mut venue_hint = None;

        if is_pdf {
            let owned = bytes.clone();
            if let Ok(Ok(extraction)) = tokio::task::spawn_blocking(move || extract_pdf_bytes(&owned)).await {
                if !extraction.extracted_text.trim().is_empty() {
                    extracted_text = Some(extraction.extracted_text);
                }
                page_count = Some(extraction.page_count as i32);
                detected_doi = extraction.detected_doi;
                detected_arxiv_id = extraction.detected_arxiv_id;
                title_hint = extraction.title_hint;
                author_hint = extraction.author_hint;
                year_hint = extraction.year_hint;
                venue_hint = extraction.venue_hint;
            }
        }

        let now = Utc::now();
        let attachment = Attachment {
            id: Uuid::now_v7(),
            workspace_id: wid,
            item_id,
            file_name: safe_name,
            mime_type: normalized_mime,
            file_size: bytes.len() as i64,
            sha256_hash,
            storage_key,
            extracted_text,
            page_count,
            version: 1,
            revision: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        };

        let mut tx = self.pool.begin().await?;
        sqlx::query(
            r#"
            INSERT INTO attachments (
                id, workspace_id, item_id, file_name, mime_type, file_size, sha256_hash,
                storage_key, extracted_text, page_count, version, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?11)
            "#,
        )
        .bind(attachment.id.to_string())
        .bind(wid.to_string())
        .bind(item_id.to_string())
        .bind(&attachment.file_name)
        .bind(&attachment.mime_type)
        .bind(attachment.file_size)
        .bind(&attachment.sha256_hash)
        .bind(&attachment.storage_key)
        .bind(&attachment.extracted_text)
        .bind(attachment.page_count.map(|p| p as i64))
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;
        self.rebuild_item_fts(&mut tx, item_id).await?;
        self.enqueue_outbox(&mut tx, wid, "attachment", attachment.id, "upsert", 0, &serde_json::to_value(&attachment)?).await?;
        tx.commit().await?;

        Ok(UploadAttachmentResponse {
            attachment,
            deduplicated,
            detected_doi,
            detected_arxiv_id,
            title_hint,
            author_hint,
            year_hint,
            venue_hint,
            oa_source: None,
            oa_url: None,
        })
    }

    pub async fn read_attachment_bytes(&self, wid: Uuid, id: Uuid) -> DesktopResult<Vec<u8>> {
        let hash: String = sqlx::query_scalar(
            "SELECT sha256_hash FROM attachments WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL",
        )
        .bind(id.to_string())
        .bind(wid.to_string())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DesktopError::NotFound("Attachment not found".to_string()))?;
        self.read_blob(&hash).await
    }

    pub async fn rename_attachment(
        &self,
        wid: Uuid,
        id: Uuid,
        file_name: String,
    ) -> DesktopResult<Attachment> {
        let trimmed = file_name.trim();
        if trimmed.is_empty() {
            return Err(DesktopError::BadRequest("file_name cannot be empty".to_string()));
        }
        let safe_name = sanitize_attachment_name(trimmed);
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        let existing = sqlx::query_as::<
            _,
            (
                String,
                String,
                String,
                String,
                String,
                i64,
                String,
                String,
                Option<String>,
                Option<i64>,
                i64,
                Option<i64>,
                String,
            ),
        >(
            r#"
            SELECT id, workspace_id, item_id, file_name, mime_type, file_size, sha256_hash,
                   storage_key, extracted_text, page_count, version, revision, created_at
            FROM attachments
            WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL
            "#,
        )
        .bind(id.to_string())
        .bind(wid.to_string())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| DesktopError::NotFound("Attachment not found".to_string()))?;

        let next_version = existing.10 + 1;
        sqlx::query(
            "UPDATE attachments SET file_name = ?1, updated_at = ?2, version = ?3 WHERE id = ?4",
        )
        .bind(&safe_name)
        .bind(now.to_rfc3339())
        .bind(next_version)
        .bind(id.to_string())
        .execute(&mut *tx)
        .await?;

        let attachment = Attachment {
            id: parse_uuid(&existing.0)?,
            workspace_id: parse_uuid(&existing.1)?,
            item_id: parse_uuid(&existing.2)?,
            file_name: safe_name,
            mime_type: existing.4,
            file_size: existing.5,
            sha256_hash: existing.6,
            storage_key: existing.7,
            extracted_text: existing.8,
            page_count: existing.9.map(|p| p as i32),
            version: next_version as i32,
            revision: existing.11,
            created_at: parse_dt(&existing.12),
            updated_at: now,
            deleted_at: None,
        };
        self.enqueue_outbox(
            &mut tx,
            wid,
            "attachment",
            attachment.id,
            "upsert",
            existing.10 as i32,
            &serde_json::to_value(&attachment)?,
        )
        .await?;
        tx.commit().await?;
        Ok(attachment)
    }

    pub async fn delete_attachment(&self, wid: Uuid, id: Uuid) -> DesktopResult<()> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as::<_, (String, i64)>(
            "SELECT item_id, version FROM attachments WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL",
        )
        .bind(id.to_string())
        .bind(wid.to_string())
        .fetch_optional(&mut *tx)
        .await?;
        let (item_id_str, ver) = row.ok_or_else(|| DesktopError::NotFound("Attachment not found".to_string()))?;
        sqlx::query("UPDATE attachments SET deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2")
            .bind(now.to_rfc3339())
            .bind(id.to_string())
            .execute(&mut *tx)
            .await?;
        self.rebuild_item_fts(&mut tx, parse_uuid(&item_id_str)?).await?;
        self.enqueue_outbox(&mut tx, wid, "attachment", id, "delete", ver as i32, &serde_json::json!({ "id": id, "deleted_at": now })).await?;
        tx.commit().await?;
        Ok(())
    }

    // ---- Annotations ----

    pub async fn list_annotations(&self, wid: Uuid, attachment_id: Uuid) -> DesktopResult<Vec<Annotation>> {
        let rows = sqlx::query_as::<_, (String, String, String, String, i64, String, String, Option<String>, Option<String>, Option<String>, i64, Option<i64>, String, String, Option<String>)>(
            "SELECT id, workspace_id, attachment_id, annotation_type, page_number, color_hex, position_json, selected_text, comment, created_by, version, revision, created_at, updated_at, deleted_at FROM annotations WHERE workspace_id = ?1 AND attachment_id = ?2 AND deleted_at IS NULL ORDER BY page_number ASC, created_at ASC",
        )
        .bind(wid.to_string())
        .bind(attachment_id.to_string())
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(Annotation {
                id: parse_uuid(&r.0)?,
                workspace_id: parse_uuid(&r.1)?,
                attachment_id: parse_uuid(&r.2)?,
                annotation_type: parse_annotation_type(&r.3),
                page_number: r.4 as i32,
                color_hex: r.5,
                position_json: serde_json::from_str(&r.6).unwrap_or(Value::Object(Default::default())),
                selected_text: r.7,
                comment: r.8,
                created_by: r.9.as_deref().and_then(|s| Uuid::parse_str(s).ok()),
                version: r.10 as i32,
                revision: r.11,
                created_at: parse_dt(&r.12),
                updated_at: parse_dt(&r.13),
                deleted_at: r.14.as_deref().map(parse_dt),
            });
        }
        Ok(out)
    }

    pub async fn create_annotation(
        &self,
        wid: Uuid,
        attachment_id: Uuid,
        input: CreateAnnotationInput,
    ) -> DesktopResult<Annotation> {
        let user = self.get_local_user().await?;
        let now = Utc::now();
        let ann = Annotation {
            id: Uuid::now_v7(),
            workspace_id: wid,
            attachment_id,
            annotation_type: input.annotation_type,
            page_number: input.page_number,
            color_hex: input.color_hex.to_ascii_lowercase(),
            position_json: input.position_json,
            selected_text: input.selected_text,
            comment: input.comment,
            created_by: Some(user.id),
            version: 1,
            revision: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        };
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO annotations (id, workspace_id, attachment_id, annotation_type, page_number, color_hex, position_json, selected_text, comment, created_by, version, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?11)",
        )
        .bind(ann.id.to_string())
        .bind(wid.to_string())
        .bind(attachment_id.to_string())
        .bind(annotation_type_str(ann.annotation_type))
        .bind(ann.page_number as i64)
        .bind(&ann.color_hex)
        .bind(serde_json::to_string(&ann.position_json)?)
        .bind(&ann.selected_text)
        .bind(&ann.comment)
        .bind(user.id.to_string())
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;
        self.enqueue_outbox(&mut tx, wid, "annotation", ann.id, "upsert", 0, &serde_json::to_value(&ann)?).await?;
        tx.commit().await?;
        Ok(ann)
    }

    pub async fn update_annotation(
        &self,
        wid: Uuid,
        id: Uuid,
        input: UpdateAnnotationInput,
    ) -> DesktopResult<Annotation> {
        let aid_str: String = sqlx::query_scalar(
            "SELECT attachment_id FROM annotations WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL",
        )
        .bind(id.to_string())
        .bind(wid.to_string())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DesktopError::NotFound("Annotation not found".to_string()))?;
        let aid = parse_uuid(&aid_str)?;
        let mut ann = self
            .list_annotations(wid, aid)
            .await?
            .into_iter()
            .find(|a| a.id == id)
            .ok_or_else(|| DesktopError::NotFound("Annotation not found".to_string()))?;
        let base_ver = ann.version;
        if let Some(c) = input.color_hex { ann.color_hex = c.to_ascii_lowercase(); }
        if let Some(p) = input.position_json { ann.position_json = p; }
        if let Some(s) = input.selected_text { ann.selected_text = s; }
        if let Some(cm) = input.comment { ann.comment = cm; }
        ann.version = ann.version.saturating_add(1);
        ann.updated_at = Utc::now();

        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE annotations SET color_hex = ?1, position_json = ?2, selected_text = ?3, comment = ?4, version = ?5, updated_at = ?6 WHERE id = ?7")
            .bind(&ann.color_hex)
            .bind(serde_json::to_string(&ann.position_json)?)
            .bind(&ann.selected_text)
            .bind(&ann.comment)
            .bind(ann.version as i64)
            .bind(ann.updated_at.to_rfc3339())
            .bind(id.to_string())
            .execute(&mut *tx)
            .await?;
        self.enqueue_outbox(&mut tx, wid, "annotation", id, "upsert", base_ver, &serde_json::to_value(&ann)?).await?;
        tx.commit().await?;
        Ok(ann)
    }

    pub async fn delete_annotation(&self, wid: Uuid, id: Uuid) -> DesktopResult<()> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        let ver: Option<i64> = sqlx::query_scalar("SELECT version FROM annotations WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL")
            .bind(id.to_string())
            .bind(wid.to_string())
            .fetch_optional(&mut *tx)
            .await?;
        let base_ver = ver.ok_or_else(|| DesktopError::NotFound("Annotation not found".to_string()))? as i32;
        sqlx::query("UPDATE annotations SET deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2")
            .bind(now.to_rfc3339())
            .bind(id.to_string())
            .execute(&mut *tx)
            .await?;
        self.enqueue_outbox(&mut tx, wid, "annotation", id, "delete", base_ver, &serde_json::json!({ "id": id, "deleted_at": now })).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn export_annotations_markdown(&self, wid: Uuid, attachment_id: Uuid) -> DesktopResult<String> {
        let file_name: String = sqlx::query_scalar(
            "SELECT file_name FROM attachments WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL",
        )
        .bind(attachment_id.to_string())
        .bind(wid.to_string())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DesktopError::NotFound("Attachment not found".to_string()))?;
        let anns = self.list_annotations(wid, attachment_id).await?;
        let mut md = format!("# Annotations — {file_name}\n\n");
        for ann in anns {
            let link = format!("sitasia://attachment/{attachment_id}?page={}&annotation={}", ann.page_number, ann.id);
            md.push_str(&format!("## Page {} ({}) [Jump]({link})\n\n", ann.page_number, annotation_type_str(ann.annotation_type)));
            if let Some(selected) = ann.selected_text.as_deref().filter(|s| !s.trim().is_empty()) {
                for line in selected.lines() {
                    md.push_str(&format!("> {line}\n"));
                }
                md.push('\n');
            }
            if let Some(comment) = ann.comment.as_deref().filter(|s| !s.trim().is_empty()) {
                md.push_str(&format!("{comment}\n\n"));
            }
        }
        Ok(md)
    }

    // ---- Notes ----

    pub async fn list_notes(&self, wid: Uuid, item_id: Option<Uuid>) -> DesktopResult<Vec<Note>> {
        let rows = sqlx::query_as::<_, (String, String, Option<String>, String, String, i64, Option<i64>, Option<String>, String, String, Option<String>)>(
            "SELECT id, workspace_id, item_id, title, content_md, version, revision, created_by, created_at, updated_at, deleted_at FROM notes WHERE workspace_id = ?1 AND deleted_at IS NULL AND (?2 IS NULL OR item_id = ?2) ORDER BY updated_at DESC",
        )
        .bind(wid.to_string())
        .bind(item_id.map(|u| u.to_string()))
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(Note {
                id: parse_uuid(&r.0)?,
                workspace_id: parse_uuid(&r.1)?,
                item_id: r.2.as_deref().and_then(|s| Uuid::parse_str(s).ok()),
                title: r.3,
                content_md: r.4,
                version: r.5 as i32,
                revision: r.6,
                created_by: r.7.as_deref().and_then(|s| Uuid::parse_str(s).ok()),
                created_at: parse_dt(&r.8),
                updated_at: parse_dt(&r.9),
                deleted_at: r.10.as_deref().map(parse_dt),
            });
        }
        Ok(out)
    }

    pub async fn create_note(&self, wid: Uuid, input: CreateNoteInput) -> DesktopResult<Note> {
        let user = self.get_local_user().await?;
        let now = Utc::now();
        let note = Note {
            id: Uuid::now_v7(),
            workspace_id: wid,
            item_id: input.item_id,
            title: input.title.trim().to_string(),
            content_md: input.content_md,
            version: 1,
            revision: None,
            created_by: Some(user.id),
            created_at: now,
            updated_at: now,
            deleted_at: None,
        };
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO notes (id, workspace_id, item_id, title, content_md, version, created_by, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, ?7)",
        )
        .bind(note.id.to_string())
        .bind(wid.to_string())
        .bind(note.item_id.map(|u| u.to_string()))
        .bind(&note.title)
        .bind(&note.content_md)
        .bind(user.id.to_string())
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;
        if let Some(iid) = note.item_id {
            self.rebuild_item_fts(&mut tx, iid).await?;
        }
        self.enqueue_outbox(&mut tx, wid, "note", note.id, "upsert", 0, &serde_json::to_value(&note)?).await?;
        tx.commit().await?;
        Ok(note)
    }

    pub async fn update_note(&self, wid: Uuid, id: Uuid, input: UpdateNoteInput) -> DesktopResult<Note> {
        let all = self.list_notes(wid, None).await?;
        let mut note = all.into_iter().find(|n| n.id == id).ok_or_else(|| DesktopError::NotFound("Note not found".to_string()))?;
        let base_ver = note.version;
        let old_item = note.item_id;
        if let Some(item_id) = input.item_id { note.item_id = item_id; }
        if let Some(title) = input.title { note.title = title.trim().to_string(); }
        if let Some(content) = input.content_md { note.content_md = content; }
        note.version = note.version.saturating_add(1);
        note.updated_at = Utc::now();

        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE notes SET item_id = ?1, title = ?2, content_md = ?3, version = ?4, updated_at = ?5 WHERE id = ?6")
            .bind(note.item_id.map(|u| u.to_string()))
            .bind(&note.title)
            .bind(&note.content_md)
            .bind(note.version as i64)
            .bind(note.updated_at.to_rfc3339())
            .bind(id.to_string())
            .execute(&mut *tx)
            .await?;
        if let Some(iid) = old_item { self.rebuild_item_fts(&mut tx, iid).await?; }
        if let Some(iid) = note.item_id { self.rebuild_item_fts(&mut tx, iid).await?; }
        self.enqueue_outbox(&mut tx, wid, "note", id, "upsert", base_ver, &serde_json::to_value(&note)?).await?;
        tx.commit().await?;
        Ok(note)
    }

    pub async fn delete_note(&self, wid: Uuid, id: Uuid) -> DesktopResult<()> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as::<_, (Option<String>, i64)>(
            "SELECT item_id, version FROM notes WHERE id = ?1 AND workspace_id = ?2 AND deleted_at IS NULL",
        )
        .bind(id.to_string())
        .bind(wid.to_string())
        .fetch_optional(&mut *tx)
        .await?;
        let (item_id_opt, ver) = row.ok_or_else(|| DesktopError::NotFound("Note not found".to_string()))?;
        sqlx::query("UPDATE notes SET deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2")
            .bind(now.to_rfc3339())
            .bind(id.to_string())
            .execute(&mut *tx)
            .await?;
        if let Some(iid_str) = item_id_opt {
            self.rebuild_item_fts(&mut tx, parse_uuid(&iid_str)?).await?;
        }
        self.enqueue_outbox(&mut tx, wid, "note", id, "delete", ver as i32, &serde_json::json!({ "id": id, "deleted_at": now })).await?;
        tx.commit().await?;
        Ok(())
    }

    // ---- Citations ----

    pub async fn list_styles(&self, workspace_id: Option<Uuid>) -> DesktopResult<Vec<CitationStyleEntry>> {
        let mut styles: Vec<CitationStyleEntry> = list_builtin_styles()
            .into_iter()
            .map(|(id, name)| CitationStyleEntry {
                id: id.to_string(),
                name: name.to_string(),
                custom: false,
            })
            .collect();

        if let Some(wid) = workspace_id {
            let rows = sqlx::query_as::<_, (String, String)>(
                "SELECT id, name FROM custom_csl_styles WHERE workspace_id = ?1 ORDER BY created_at DESC",
            )
            .bind(wid.to_string())
            .fetch_all(&self.pool)
            .await?;
            for (id, name) in rows {
                styles.push(CitationStyleEntry {
                    id,
                    name,
                    custom: true,
                });
            }
        }
        Ok(styles)
    }

    pub async fn upload_custom_style(
        &self,
        wid: Uuid,
        input: UploadStyleInput,
    ) -> DesktopResult<CustomStyleResponse> {
        let probe = ItemDraft {
            title: "Probe".to_string(),
            ..Default::default()
        };
        format_citations(&[probe], &StyleSource::CustomCslXml(input.csl_xml.clone()), CitationFormat::Plain)?;

        let id = Uuid::now_v7();
        let now = Utc::now();
        sqlx::query("INSERT INTO custom_csl_styles (id, workspace_id, name, csl_id, csl_xml, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
            .bind(id.to_string())
            .bind(wid.to_string())
            .bind(input.name.trim())
            .bind(&input.csl_id)
            .bind(&input.csl_xml)
            .bind(now.to_rfc3339())
            .execute(&self.pool)
            .await?;
        Ok(CustomStyleResponse {
            id,
            workspace_id: wid,
            name: input.name.trim().to_string(),
            created_at: now,
        })
    }

    pub async fn format_citations(&self, input: FormatCitationsInput) -> DesktopResult<FormatCitationsResponse> {
        let mut requested_ids: Vec<Uuid> = Vec::new();
        for iid in &input.item_ids {
            if !requested_ids.contains(iid) {
                requested_ids.push(*iid);
            }
        }
        if let Some(clusters) = &input.clusters {
            for cluster in clusters {
                for entry in cluster {
                    if !requested_ids.contains(&entry.item_id) {
                        requested_ids.push(entry.item_id);
                    }
                }
            }
        }

        if requested_ids.is_empty() {
            return Ok(FormatCitationsResponse {
                style: input.style,
                mode: input.mode,
                in_text: Vec::new(),
                bibliography: Vec::new(),
            });
        }
        let mut drafts = Vec::with_capacity(requested_ids.len());
        let mut id_to_index: std::collections::HashMap<Uuid, usize> =
            std::collections::HashMap::with_capacity(requested_ids.len());
        for iid in &requested_ids {
            let row = sqlx::query_as::<_, ItemDbRow>(
                r#"
                SELECT id, workspace_id, item_type, citation_key, title, abstract_text,
                       authors_json, year, date_issued, venue, volume, issue, pages,
                       publisher, doi, isbn, issn, arxiv_id, pmid, url, language,
                       csl_json, extra_json, is_favorite, is_read, is_trashed, trashed_at,
                       version, revision, created_by, created_at, updated_at, deleted_at
                FROM items WHERE id = ?1 AND deleted_at IS NULL
                "#,
            )
            .bind(iid.to_string())
            .fetch_optional(&self.pool)
            .await?;
            if let Some(r) = row {
                id_to_index.insert(*iid, drafts.len());
                drafts.push(r.into_item()?.to_draft());
            }
        }
        if drafts.is_empty() {
            return Err(DesktopError::NotFound("No matching items found".to_string()));
        }

        let style_source = if let Ok(style_uuid) = Uuid::parse_str(input.style.trim()) {
            let xml = sqlx::query_scalar::<_, String>("SELECT csl_xml FROM custom_csl_styles WHERE id = ?1")
                .bind(style_uuid.to_string())
                .fetch_optional(&self.pool)
                .await?
                .ok_or_else(|| DesktopError::NotFound("Custom CSL style not found".to_string()))?;
            StyleSource::CustomCslXml(xml)
        } else {
            StyleSource::BuiltIn(input.style.clone())
        };

        let output_fmt = input.format.unwrap_or(CitationFormat::Plain);
        let rendered = if let Some(raw_clusters) = &input.clusters {
            let mapped: Vec<Vec<CitationClusterEntry>> = raw_clusters
                .iter()
                .map(|cluster| {
                    cluster
                        .iter()
                        .filter_map(|c| {
                            let &index = id_to_index.get(&c.item_id)?;
                            Some(CitationClusterEntry {
                                index,
                                locator: c.locator.clone(),
                                prefix: c.prefix.clone(),
                                suffix: c.suffix.clone(),
                                suppress_author: c.suppress_author,
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .filter(|c| !c.is_empty())
                .collect();
            format_citation_clusters(
                &drafts,
                &mapped,
                &style_source,
                output_fmt,
                input.locale.as_deref(),
            )?
        } else if input.locale.as_deref().is_some_and(|l| !l.trim().is_empty()) {
            let single_clusters: Vec<Vec<CitationClusterEntry>> = (0..drafts.len())
                .map(|index| {
                    vec![CitationClusterEntry {
                        index,
                        ..Default::default()
                    }]
                })
                .collect();
            format_citation_clusters(
                &drafts,
                &single_clusters,
                &style_source,
                output_fmt,
                input.locale.as_deref(),
            )?
        } else {
            format_citations(&drafts, &style_source, output_fmt)?
        };
        let (in_text, bibliography) = match input.mode {
            Some(CitationMode::InText) => (rendered.in_text, Vec::new()),
            Some(CitationMode::Bibliography) => (Vec::new(), rendered.bibliography),
            None => (rendered.in_text, rendered.bibliography),
        };
        Ok(FormatCitationsResponse {
            style: input.style,
            mode: input.mode,
            in_text,
            bibliography,
        })
    }

    // ---- FTS5 Search ----

    pub async fn search_items(&self, wid: Uuid, params: SearchParams) -> DesktopResult<SearchResponse> {
        let query_text = params.q.trim().to_string();
        let limit = params.limit.unwrap_or(100).clamp(1, 500);
        let offset = params.offset.unwrap_or(0).max(0);

        let Some(fts_query) = sanitize_fts5_query(&query_text) else {
            let items = self
                .list_items(
                    wid,
                    ListItemsParams {
                        collection_id: params.collection_id,
                        tag_id: params.tag_id,
                        is_trashed: Some(false),
                        limit: Some(limit),
                        offset: Some(offset),
                        ..Default::default()
                    },
                )
                .await?;
            return Ok(SearchResponse {
                query: query_text,
                hits: items
                    .into_iter()
                    .map(|item| SearchHit {
                        item,
                        rank: 1.0,
                        matched_sources: vec![],
                    })
                    .collect(),
            });
        };

        #[derive(sqlx::FromRow)]
        struct SearchDbRow {
            id: String,
            workspace_id: String,
            item_type: String,
            citation_key: String,
            title: String,
            abstract_text: Option<String>,
            authors_json: String,
            year: Option<i64>,
            date_issued: Option<String>,
            venue: Option<String>,
            volume: Option<String>,
            issue: Option<String>,
            pages: Option<String>,
            publisher: Option<String>,
            doi: Option<String>,
            isbn: Option<String>,
            issn: Option<String>,
            arxiv_id: Option<String>,
            pmid: Option<String>,
            url: Option<String>,
            language: Option<String>,
            csl_json: String,
            extra_json: String,
            is_favorite: i64,
            is_read: i64,
            is_trashed: i64,
            trashed_at: Option<String>,
            version: i64,
            revision: Option<i64>,
            created_by: Option<String>,
            created_at: String,
            updated_at: String,
            deleted_at: Option<String>,
            score: f64,
            notes_text: String,
            extracted_text: String,
        }

        // Single JOIN eliminates the N+1 get_item() lookup per FTS5 hit.
        let rows = sqlx::query_as::<_, SearchDbRow>(
            r#"
            SELECT
                i.id, i.workspace_id, i.item_type, i.citation_key, i.title, i.abstract_text,
                i.authors_json, i.year, i.date_issued, i.venue, i.volume, i.issue, i.pages,
                i.publisher, i.doi, i.isbn, i.issn, i.arxiv_id, i.pmid, i.url, i.language,
                i.csl_json, i.extra_json, i.is_favorite, i.is_read, i.is_trashed, i.trashed_at,
                i.version, i.revision, i.created_by, i.created_at, i.updated_at, i.deleted_at,
                bm25(items_fts) AS score,
                f.notes_text,
                f.extracted_text
            FROM items_fts f
            INNER JOIN items i ON i.id = f.item_id
            WHERE f.workspace_id = ?1
              AND items_fts MATCH ?2
              AND i.deleted_at IS NULL
              AND i.is_trashed = 0
              AND (?3 IS NULL OR EXISTS (SELECT 1 FROM item_collections ic WHERE ic.item_id = i.id AND ic.collection_id = ?3))
              AND (?4 IS NULL OR EXISTS (SELECT 1 FROM item_tags it WHERE it.item_id = i.id AND it.tag_id = ?4))
              AND (?5 IS NULL OR i.year >= ?5)
              AND (?6 IS NULL OR i.year <= ?6)
            ORDER BY score ASC
            LIMIT ?7 OFFSET ?8
            "#,
        )
        .bind(wid.to_string())
        .bind(&fts_query)
        .bind(params.collection_id.map(|u| u.to_string()))
        .bind(params.tag_id.map(|u| u.to_string()))
        .bind(params.year_from.map(|y| y as i64))
        .bind(params.year_to.map(|y| y as i64))
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;

        let needles: Vec<String> = query_text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(|t| t.to_lowercase())
            .collect();

        let mut hits = Vec::with_capacity(rows.len());
        for r in rows {
            let bm25_score = r.score;
            let notes_text = r.notes_text;
            let extracted_text = r.extracted_text;
            let item = ItemDbRow {
                id: r.id,
                workspace_id: r.workspace_id,
                item_type: r.item_type,
                citation_key: r.citation_key,
                title: r.title,
                abstract_text: r.abstract_text,
                authors_json: r.authors_json,
                year: r.year,
                date_issued: r.date_issued,
                venue: r.venue,
                volume: r.volume,
                issue: r.issue,
                pages: r.pages,
                publisher: r.publisher,
                doi: r.doi,
                isbn: r.isbn,
                issn: r.issn,
                arxiv_id: r.arxiv_id,
                pmid: r.pmid,
                url: r.url,
                language: r.language,
                csl_json: r.csl_json,
                extra_json: r.extra_json,
                is_favorite: r.is_favorite,
                is_read: r.is_read,
                is_trashed: r.is_trashed,
                trashed_at: r.trashed_at,
                version: r.version,
                revision: r.revision,
                created_by: r.created_by,
                created_at: r.created_at,
                updated_at: r.updated_at,
                deleted_at: r.deleted_at,
                has_pdf: None,
            }
            .into_item()?;

            let notes_l = notes_text.to_lowercase();
            let pdf_l = extracted_text.to_lowercase();
            let item_blob = format!(
                "{} {} {} {} {}",
                item.title,
                build_authors_text(&item.authors),
                item.venue.as_deref().unwrap_or_default(),
                item.abstract_text.as_deref().unwrap_or_default(),
                item.doi.as_deref().unwrap_or_default()
            )
            .to_lowercase();

            let mut matched_sources = Vec::new();
            if needles.iter().any(|n| item_blob.contains(n)) {
                matched_sources.push("item".to_string());
            }
            if needles.iter().any(|n| notes_l.contains(n)) {
                matched_sources.push("note".to_string());
            }
            if needles.iter().any(|n| pdf_l.contains(n)) {
                matched_sources.push("attachment".to_string());
            }
            hits.push(SearchHit {
                item,
                rank: (-bm25_score) as f32,
                matched_sources,
            });
        }

        Ok(SearchResponse {
            query: query_text,
            hits,
        })
    }

    // ---- Sync helpers ----

    pub async fn get_sync_cursor(&self, wid: Uuid) -> DesktopResult<i64> {
        let rev = sqlx::query_scalar::<_, i64>(
            "SELECT last_revision FROM sync_state WHERE workspace_id = ?1",
        )
        .bind(wid.to_string())
        .fetch_optional(&self.pool)
        .await?
        .unwrap_or(0);
        Ok(rev)
    }

    pub async fn set_sync_cursor(&self, wid: Uuid, rev: i64) -> DesktopResult<()> {
        sqlx::query(
            r#"
            INSERT INTO sync_state (workspace_id, last_revision, last_synced_at, last_error)
            VALUES (?1, ?2, ?3, NULL)
            ON CONFLICT(workspace_id) DO UPDATE SET last_revision = excluded.last_revision, last_synced_at = excluded.last_synced_at, last_error = NULL
            "#,
        )
        .bind(wid.to_string())
        .bind(rev)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn count_pending_outbox(&self, wid: Uuid) -> DesktopResult<i64> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sync_outbox WHERE workspace_id = ?1",
        )
        .bind(wid.to_string())
        .fetch_one(&self.pool)
        .await?;
        Ok(count)
    }

    pub async fn pending_outbox(&self, wid: Uuid) -> DesktopResult<Vec<PushMutation>> {
        let rows = sqlx::query_as::<_, (String, String, String, i64, String)>(
            "SELECT entity_type, entity_id, operation, base_version, payload_json FROM sync_outbox WHERE workspace_id = ?1 ORDER BY seq ASC",
        )
        .bind(wid.to_string())
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for (entity_type, entity_id, operation, base_version, payload_str) in rows {
            out.push(PushMutation {
                entity_type,
                entity_id: parse_uuid(&entity_id)?,
                operation,
                base_version: base_version as i32,
                payload_json: serde_json::from_str(&payload_str)?,
            });
        }
        Ok(out)
    }

    pub async fn apply_remote_sync_entry(&self, wid: Uuid, entry: &SyncLogEntry) -> DesktopResult<()> {
        let mut tx = self.pool.begin().await?;
        match entry.entity_type.as_str() {
            "item" => {
                if entry.operation == "delete" {
                    let now = Utc::now().to_rfc3339();
                    sqlx::query("UPDATE items SET deleted_at = ?1, revision = ?2 WHERE id = ?3 AND workspace_id = ?4")
                        .bind(now)
                        .bind(entry.revision)
                        .bind(entry.entity_id.to_string())
                        .bind(wid.to_string())
                        .execute(&mut *tx)
                        .await?;
                    self.rebuild_item_fts(&mut tx, entry.entity_id).await?;
                } else {
                    let mut item: Item = serde_json::from_value(entry.payload_json.clone())?;
                    item.workspace_id = wid;
                    item.revision = Some(entry.revision);
                    self.upsert_item_row_tx(&mut tx, &item).await?;
                }
            }
            "collection" => {
                if entry.operation == "delete" {
                    sqlx::query("UPDATE collections SET deleted_at = ?1, revision = ?2 WHERE id = ?3")
                        .bind(Utc::now().to_rfc3339())
                        .bind(entry.revision)
                        .bind(entry.entity_id.to_string())
                        .execute(&mut *tx)
                        .await?;
                } else {
                    let col: Collection = serde_json::from_value(entry.payload_json.clone())?;
                    sqlx::query(
                        "INSERT INTO collections (id, workspace_id, parent_id, name, icon, sort_order, version, revision, updated_at, deleted_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) ON CONFLICT(id) DO UPDATE SET parent_id=excluded.parent_id, name=excluded.name, icon=excluded.icon, sort_order=excluded.sort_order, version=excluded.version, revision=excluded.revision, updated_at=excluded.updated_at, deleted_at=excluded.deleted_at",
                    )
                    .bind(col.id.to_string())
                    .bind(wid.to_string())
                    .bind(col.parent_id.map(|u| u.to_string()))
                    .bind(&col.name)
                    .bind(&col.icon)
                    .bind(col.sort_order as i64)
                    .bind(col.version as i64)
                    .bind(entry.revision)
                    .bind(col.updated_at.to_rfc3339())
                    .bind(col.deleted_at.map(|d| d.to_rfc3339()))
                    .execute(&mut *tx)
                    .await?;
                }
            }
            "tag" => {
                if entry.operation == "delete" {
                    sqlx::query("UPDATE tags SET deleted_at = ?1, revision = ?2 WHERE id = ?3")
                        .bind(Utc::now().to_rfc3339())
                        .bind(entry.revision)
                        .bind(entry.entity_id.to_string())
                        .execute(&mut *tx)
                        .await?;
                } else {
                    let tag: Tag = serde_json::from_value(entry.payload_json.clone())?;
                    sqlx::query(
                        "INSERT INTO tags (id, workspace_id, name, color_hex, version, revision, updated_at, deleted_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT(id) DO UPDATE SET name=excluded.name, color_hex=excluded.color_hex, version=excluded.version, revision=excluded.revision, updated_at=excluded.updated_at, deleted_at=excluded.deleted_at",
                    )
                    .bind(tag.id.to_string())
                    .bind(wid.to_string())
                    .bind(&tag.name)
                    .bind(&tag.color_hex)
                    .bind(tag.version as i64)
                    .bind(entry.revision)
                    .bind(tag.updated_at.to_rfc3339())
                    .bind(tag.deleted_at.map(|d| d.to_rfc3339()))
                    .execute(&mut *tx)
                    .await?;
                }
            }
            "note" => {
                if entry.operation == "delete" {
                    let item_opt: Option<Option<String>> = sqlx::query_scalar("SELECT item_id FROM notes WHERE id = ?1")
                        .bind(entry.entity_id.to_string())
                        .fetch_optional(&mut *tx)
                        .await?;
                    sqlx::query("UPDATE notes SET deleted_at = ?1, revision = ?2 WHERE id = ?3")
                        .bind(Utc::now().to_rfc3339())
                        .bind(entry.revision)
                        .bind(entry.entity_id.to_string())
                        .execute(&mut *tx)
                        .await?;
                    if let Some(Some(iid_str)) = item_opt {
                        self.rebuild_item_fts(&mut tx, parse_uuid(&iid_str)?).await?;
                    }
                } else {
                    let note: Note = serde_json::from_value(entry.payload_json.clone())?;
                    sqlx::query(
                        "INSERT INTO notes (id, workspace_id, item_id, title, content_md, version, revision, created_by, created_at, updated_at, deleted_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) ON CONFLICT(id) DO UPDATE SET item_id=excluded.item_id, title=excluded.title, content_md=excluded.content_md, version=excluded.version, revision=excluded.revision, updated_at=excluded.updated_at, deleted_at=excluded.deleted_at",
                    )
                    .bind(note.id.to_string())
                    .bind(wid.to_string())
                    .bind(note.item_id.map(|u| u.to_string()))
                    .bind(&note.title)
                    .bind(&note.content_md)
                    .bind(note.version as i64)
                    .bind(entry.revision)
                    .bind(note.created_by.map(|u| u.to_string()))
                    .bind(note.created_at.to_rfc3339())
                    .bind(note.updated_at.to_rfc3339())
                    .bind(note.deleted_at.map(|d| d.to_rfc3339()))
                    .execute(&mut *tx)
                    .await?;
                    if let Some(iid) = note.item_id {
                        self.rebuild_item_fts(&mut tx, iid).await?;
                    }
                }
            }
            _ => {}
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn mark_sync_accepted(&self, wid: Uuid, accepted: &[AcceptedMutation]) -> DesktopResult<()> {
        let mut tx = self.pool.begin().await?;
        for acc in accepted {
            sqlx::query("DELETE FROM sync_outbox WHERE workspace_id = ?1 AND entity_type = ?2 AND entity_id = ?3")
                .bind(wid.to_string())
                .bind(&acc.entity_type)
                .bind(acc.entity_id.to_string())
                .execute(&mut *tx)
                .await?;
            let table = match acc.entity_type.as_str() {
                "item" => Some("items"),
                "collection" => Some("collections"),
                "tag" => Some("tags"),
                "attachment" => Some("attachments"),
                "annotation" => Some("annotations"),
                "note" => Some("notes"),
                _ => None,
            };
            if let Some(tbl) = table {
                let sql = format!("UPDATE {tbl} SET version = ?1, revision = ?2 WHERE id = ?3 AND workspace_id = ?4");
                sqlx::query(&sql)
                    .bind(acc.version as i64)
                    .bind(acc.revision)
                    .bind(acc.entity_id.to_string())
                    .bind(wid.to_string())
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn apply_sync_conflict_resolution(
        &self,
        wid: Uuid,
        conflict: &SyncConflict,
        resolved: &Value,
    ) -> DesktopResult<()> {
        let synthetic = SyncLogEntry {
            revision: conflict.server_version as i64,
            entity_type: conflict.entity_type.clone(),
            entity_id: conflict.entity_id,
            operation: "upsert".to_string(),
            payload_json: resolved.clone(),
            created_at: Utc::now(),
        };
        self.apply_remote_sync_entry(wid, &synthetic).await
    }
}
