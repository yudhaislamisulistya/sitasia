use axum::extract::{Multipart, Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, head, post};
use axum::{Json, Router};
use bytes::Bytes;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sitasia_core::models::{
    format_pdf_filename, Attachment, Author, WorkspaceRole, DEFAULT_PDF_FILENAME_TEMPLATE,
};
use sitasia_core::pdf::{extract_pdf_bytes, sha256_bytes};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{require_workspace_role, AuthUser};
use crate::routes::sync::append_sync_log;
use crate::state::AppState;
use crate::storage::validate_sha256_hex;

/// Parsed inclusive HTTP byte range `[start, end_inclusive]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end_inclusive: u64,
}

/// Parse a single HTTP `Range: bytes=...` header value against `total_size`.
pub fn parse_byte_range(header_val: &str, total_size: u64) -> Result<ByteRange, ApiError> {
    let spec = header_val
        .trim()
        .strip_prefix("bytes=")
        .ok_or_else(|| ApiError::RangeNotSatisfiable(total_size))?
        .trim();

    if spec.contains(',') || total_size == 0 {
        return Err(ApiError::RangeNotSatisfiable(total_size));
    }

    let (start_str, end_str) = spec
        .split_once('-')
        .ok_or_else(|| ApiError::RangeNotSatisfiable(total_size))?;
    let start_str = start_str.trim();
    let end_str = end_str.trim();

    match (start_str.is_empty(), end_str.is_empty()) {
        (false, false) => {
            let start = start_str
                .parse::<u64>()
                .map_err(|_| ApiError::RangeNotSatisfiable(total_size))?;
            let end = end_str
                .parse::<u64>()
                .map_err(|_| ApiError::RangeNotSatisfiable(total_size))?;
            if start >= total_size || end < start {
                return Err(ApiError::RangeNotSatisfiable(total_size));
            }
            Ok(ByteRange {
                start,
                end_inclusive: end.min(total_size - 1),
            })
        }
        (false, true) => {
            let start = start_str
                .parse::<u64>()
                .map_err(|_| ApiError::RangeNotSatisfiable(total_size))?;
            if start >= total_size {
                return Err(ApiError::RangeNotSatisfiable(total_size));
            }
            Ok(ByteRange {
                start,
                end_inclusive: total_size - 1,
            })
        }
        (true, false) => {
            let suffix_len = end_str
                .parse::<u64>()
                .map_err(|_| ApiError::RangeNotSatisfiable(total_size))?;
            if suffix_len == 0 {
                return Err(ApiError::RangeNotSatisfiable(total_size));
            }
            let start = total_size.saturating_sub(suffix_len);
            Ok(ByteRange {
                start,
                end_inclusive: total_size - 1,
            })
        }
        (true, true) => Err(ApiError::RangeNotSatisfiable(total_size)),
    }
}

fn sanitize_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("attachment.pdf");
    let cleaned: String = base
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .filter(|c| !matches!(c, '"' | '\\' | '/' | ':' | '*' | '?' | '<' | '>' | '|'))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "attachment.pdf".to_string()
    } else if trimmed.len() > 200 {
        trimmed[..200].to_string()
    } else {
        trimmed.to_string()
    }
}

/// Check whether a buffer contains a PDF magic header (`%PDF-`) within the first 1 KiB.
pub fn has_pdf_magic(data: &[u8]) -> bool {
    let prefix = &data[..data.len().min(1024)];
    prefix.windows(5).any(|w| w == b"%PDF-")
}

/// Strictly validate an uploaded attachment's MIME type and magic bytes.
/// Returns `(normalized_mime, is_pdf)`.
pub fn validate_attachment_upload(
    file_name: &str,
    mime: &str,
    data: &[u8],
) -> ApiResult<(String, bool)> {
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
        return Err(ApiError::bad_request(format!(
            "Rejected disallowed attachment MIME type '{lower}'"
        )));
    }

    if lower == "application/pdf" || lower_name.ends_with(".pdf") {
        if !has_pdf_magic(data) {
            return Err(ApiError::bad_request(
                "Invalid PDF file: missing %PDF- header signature",
            ));
        }
        return Ok(("application/pdf".to_string(), true));
    }

    if lower == "image/png" {
        if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(ApiError::bad_request(
                "Invalid PNG file: missing PNG header signature",
            ));
        }
        return Ok(("image/png".to_string(), false));
    }

    if lower == "image/jpeg" {
        if !data.starts_with(b"\xFF\xD8\xFF") {
            return Err(ApiError::bad_request(
                "Invalid JPEG file: missing JPEG header signature",
            ));
        }
        return Ok(("image/jpeg".to_string(), false));
    }

    if lower == "image/webp" {
        if !(data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP") {
            return Err(ApiError::bad_request(
                "Invalid WebP file: missing RIFF/WEBP header signature",
            ));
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
        return Err(ApiError::bad_request(
            "Unsupported binary attachment format (expected PDF or PNG/JPEG/WebP image)",
        ));
    }

    if matches!(
        lower.as_str(),
        "text/plain" | "text/markdown" | "application/json" | "application/x-bibtex"
    ) {
        return Ok((lower, false));
    }

    Err(ApiError::bad_request(format!(
        "Unsupported attachment MIME type '{lower}'"
    )))
}

#[derive(sqlx::FromRow)]
struct AttachmentRow {
    id: Uuid,
    workspace_id: Uuid,
    item_id: Uuid,
    file_name: String,
    mime_type: String,
    file_size: i64,
    sha256_hash: String,
    storage_key: String,
    extracted_text: Option<String>,
    page_count: Option<i32>,
    version: i32,
    revision: Option<i64>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<AttachmentRow> for Attachment {
    fn from(r: AttachmentRow) -> Self {
        Self {
            id: r.id,
            workspace_id: r.workspace_id,
            item_id: r.item_id,
            file_name: r.file_name,
            mime_type: r.mime_type,
            file_size: r.file_size,
            sha256_hash: r.sha256_hash,
            storage_key: r.storage_key,
            extracted_text: r.extracted_text,
            page_count: r.page_count,
            version: r.version,
            revision: r.revision,
            created_at: r.created_at,
            updated_at: r.updated_at,
            deleted_at: r.deleted_at,
        }
    }
}

async fn head_blob(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(sha256): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let valid = validate_sha256_hex(&sha256)?;
    if !state.blobs.exists(&valid).await? {
        return Err(ApiError::not_found("Blob not found"));
    }
    let size = state.blobs.size(&valid).await?;
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    if let Ok(etag) = HeaderValue::from_str(&format!("\"{valid}\"")) {
        headers.insert(header::ETAG, etag);
    }
    Ok((StatusCode::OK, headers))
}

async fn list_attachments(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, item_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<Attachment>>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let rows = sqlx::query_as::<_, AttachmentRow>(
        r#"
        SELECT id, workspace_id, item_id, file_name, mime_type, file_size, sha256_hash,
               storage_key, extracted_text, page_count, version, revision, created_at,
               updated_at, deleted_at
        FROM attachments
        WHERE workspace_id = $1 AND item_id = $2 AND deleted_at IS NULL
        ORDER BY created_at DESC
        "#,
    )
    .bind(wid)
    .bind(item_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

#[derive(Debug, Serialize)]
pub struct UploadAttachmentResponse {
    pub attachment: Attachment,
    pub deduplicated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detected_doi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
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
    pub grobid_tei_xml: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_url: Option<String>,
}

async fn try_grobid_header(
    client: &reqwest::Client,
    grobid_url: &str,
    pdf_bytes: Bytes,
    file_name: &str,
) -> Option<String> {
    let url = format!("{grobid_url}/api/processHeaderDocument");
    let part = reqwest::multipart::Part::bytes(pdf_bytes.to_vec())
        .file_name(file_name.to_string())
        .mime_str("application/pdf")
        .ok()?;
    let form = reqwest::multipart::Form::new().part("input", part);
    let resp = client
        .post(url)
        .multipart(form)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .ok()?;
    if resp.status().is_success() {
        resp.text().await.ok()
    } else {
        None
    }
}

async fn upload_attachment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, item_id)): Path<(Uuid, Uuid)>,
    mut multipart: Multipart,
) -> ApiResult<(StatusCode, Json<UploadAttachmentResponse>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let item_exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM items WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL)",
    )
    .bind(item_id)
    .bind(wid)
    .fetch_one(&state.pool)
    .await?;
    if !item_exists {
        return Err(ApiError::not_found("Item not found"));
    }

    let max_bytes = state.config.max_upload_bytes;
    let mut file_name: Option<String> = None;
    let mut mime_type: Option<String> = None;
    let mut file_bytes: Option<Vec<u8>> = None;

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::bad_request(format!("Invalid multipart payload: {e}")))?
    {
        let field_name = field.name().unwrap_or_default().to_string();
        if field_name == "file" || file_bytes.is_none() {
            file_name = field.file_name().map(sanitize_file_name);
            mime_type = field.content_type().map(|s| s.to_string());

            let mut buf = Vec::new();
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|e| ApiError::bad_request(format!("Failed reading upload stream: {e}")))?
            {
                if buf.len().saturating_add(chunk.len()) > max_bytes {
                    return Err(ApiError::PayloadTooLarge(format!(
                        "Uploaded file exceeds maximum allowed size of {max_bytes} bytes"
                    )));
                }
                buf.extend_from_slice(&chunk);
            }
            file_bytes = Some(buf);
            if field_name == "file" {
                break;
            }
        }
    }

    let raw_bytes = file_bytes.ok_or_else(|| ApiError::bad_request("Missing file field"))?;
    if raw_bytes.is_empty() {
        return Err(ApiError::bad_request("Uploaded file is empty"));
    }

    let resolved_name = file_name.unwrap_or_else(|| "attachment.pdf".to_string());
    let resolved_mime = mime_type.unwrap_or_else(|| {
        if has_pdf_magic(&raw_bytes) {
            "application/pdf".to_string()
        } else {
            "application/octet-stream".to_string()
        }
    });

    let (normalized_mime, is_pdf) =
        validate_attachment_upload(&resolved_name, &resolved_mime, &raw_bytes)?;

    let sha256_hash = sha256_bytes(&raw_bytes);
    let deduplicated = state.blobs.exists(&sha256_hash).await?;
    let payload_bytes = Bytes::from(raw_bytes);
    let storage_key = state.blobs.put(&sha256_hash, payload_bytes.clone()).await?;

    let mut extracted_text = None;
    let mut page_count = None;
    let mut detected_doi = None;
    let mut detected_arxiv_id = None;
    let mut title_hint = None;
    let mut author_hint = None;
    let mut year_hint = None;
    let mut venue_hint = None;
    let mut grobid_tei_xml = None;

    if is_pdf {
        let pdf_for_extract = payload_bytes.clone();
        if let Ok(Ok(extraction)) =
            tokio::task::spawn_blocking(move || extract_pdf_bytes(&pdf_for_extract)).await
        {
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

        if let Some(grobid_url) = &state.config.grobid_url {
            grobid_tei_xml =
                try_grobid_header(&state.http_client, grobid_url, payload_bytes.clone(), &resolved_name)
                    .await;
        }
    }

    let now = Utc::now();
    let mut attachment = Attachment {
        id: Uuid::now_v7(),
        workspace_id: wid,
        item_id,
        file_name: resolved_name,
        mime_type: normalized_mime,
        file_size: payload_bytes.len() as i64,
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

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO attachments (
            id, workspace_id, item_id, file_name, mime_type, file_size, sha256_hash,
            storage_key, extracted_text, page_count, version, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 1, $11, $11)
        "#,
    )
    .bind(attachment.id)
    .bind(attachment.workspace_id)
    .bind(attachment.item_id)
    .bind(&attachment.file_name)
    .bind(&attachment.mime_type)
    .bind(attachment.file_size)
    .bind(&attachment.sha256_hash)
    .bind(&attachment.storage_key)
    .bind(&attachment.extracted_text)
    .bind(attachment.page_count)
    .bind(attachment.created_at)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "attachment",
        attachment.id,
        "upsert",
        serde_json::to_value(&attachment).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE attachments SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(attachment.id)
        .execute(&mut *tx)
        .await?;
    attachment.revision = Some(rev);

    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(UploadAttachmentResponse {
            attachment,
            deduplicated,
            detected_doi,
            detected_arxiv_id,
            title_hint,
            author_hint,
            year_hint,
            venue_hint,
            grobid_tei_xml,
            oa_source: None,
            oa_url: None,
        }),
    ))
}

async fn fetch_open_access_pdf(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, item_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<UploadAttachmentResponse>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let item_meta = sqlx::query_as::<
        _,
        (
            String,
            Value,
            Option<i32>,
            Option<String>,
            Option<String>,
            Option<String>,
        ),
    >(
        r#"
        SELECT title, authors_json, year, venue, doi, arxiv_id
        FROM items
        WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL
        "#,
    )
    .bind(item_id)
    .bind(wid)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Item not found"))?;

    let (title, authors_json, year, venue, doi, arxiv_id) = item_meta;
    let has_doi = doi.as_deref().is_some_and(|s| !s.trim().is_empty());
    let has_arxiv = arxiv_id.as_deref().is_some_and(|s| !s.trim().is_empty());
    if !has_doi && !has_arxiv {
        return Err(ApiError::bad_request(
            "Reference has no DOI or arXiv ID to look up an Open Access PDF",
        ));
    }

    let candidate = state
        .lookup
        .find_open_access_pdf(doi.as_deref(), arxiv_id.as_deref())
        .await?
        .ok_or_else(|| {
            ApiError::not_found(
                "No legal Open Access PDF found via arXiv, OpenAlex, or Unpaywall",
            )
        })?;

    let raw_bytes = state
        .lookup
        .download_open_access_pdf(&candidate, state.config.max_upload_bytes)
        .await?;

    let authors: Vec<Author> = serde_json::from_value(authors_json).unwrap_or_default();
    let formatted_name = format_pdf_filename(
        DEFAULT_PDF_FILENAME_TEMPLATE,
        &authors,
        year,
        &title,
        venue.as_deref(),
    );
    let resolved_name = sanitize_file_name(&formatted_name);
    let (normalized_mime, _is_pdf) =
        validate_attachment_upload(&resolved_name, "application/pdf", &raw_bytes)?;

    let sha256_hash = sha256_bytes(&raw_bytes);
    let deduplicated = state.blobs.exists(&sha256_hash).await?;
    let payload_bytes = Bytes::from(raw_bytes);
    let storage_key = state.blobs.put(&sha256_hash, payload_bytes.clone()).await?;

    let mut extracted_text = None;
    let mut page_count = None;
    let mut detected_doi = None;
    let mut detected_arxiv_id = None;
    let pdf_for_extract = payload_bytes.clone();
    if let Ok(Ok(extraction)) =
        tokio::task::spawn_blocking(move || extract_pdf_bytes(&pdf_for_extract)).await
    {
        if !extraction.extracted_text.trim().is_empty() {
            extracted_text = Some(extraction.extracted_text);
        }
        page_count = Some(extraction.page_count as i32);
        detected_doi = extraction.detected_doi;
        detected_arxiv_id = extraction.detected_arxiv_id;
    }

    let now = Utc::now();
    let mut attachment = Attachment {
        id: Uuid::now_v7(),
        workspace_id: wid,
        item_id,
        file_name: resolved_name,
        mime_type: normalized_mime,
        file_size: payload_bytes.len() as i64,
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

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO attachments (
            id, workspace_id, item_id, file_name, mime_type, file_size, sha256_hash,
            storage_key, extracted_text, page_count, version, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 1, $11, $11)
        "#,
    )
    .bind(attachment.id)
    .bind(attachment.workspace_id)
    .bind(attachment.item_id)
    .bind(&attachment.file_name)
    .bind(&attachment.mime_type)
    .bind(attachment.file_size)
    .bind(&attachment.sha256_hash)
    .bind(&attachment.storage_key)
    .bind(&attachment.extracted_text)
    .bind(attachment.page_count)
    .bind(attachment.created_at)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "attachment",
        attachment.id,
        "upsert",
        serde_json::to_value(&attachment).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE attachments SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(attachment.id)
        .execute(&mut *tx)
        .await?;
    attachment.revision = Some(rev);
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(UploadAttachmentResponse {
            attachment,
            deduplicated,
            detected_doi,
            detected_arxiv_id,
            title_hint: None,
            author_hint: None,
            year_hint: None,
            venue_hint: None,
            grobid_tei_xml: None,
            oa_source: Some(candidate.source),
            oa_url: Some(candidate.url),
        }),
    ))
}

async fn download_attachment_file(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
    req_headers: HeaderMap,
) -> ApiResult<impl IntoResponse> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let row = sqlx::query_as::<_, AttachmentRow>(
        r#"
        SELECT id, workspace_id, item_id, file_name, mime_type, file_size, sha256_hash,
               storage_key, extracted_text, page_count, version, revision, created_at,
               updated_at, deleted_at
        FROM attachments
        WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .bind(wid)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Attachment not found"))?;

    let total_size = state.blobs.size(&row.sha256_hash).await?;
    let mut headers = HeaderMap::new();
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(ct) = HeaderValue::from_str(&row.mime_type) {
        headers.insert(header::CONTENT_TYPE, ct);
    }
    if let Ok(etag) = HeaderValue::from_str(&format!("\"{}\"", row.sha256_hash)) {
        headers.insert(header::ETAG, etag);
    }
    let safe_name = sanitize_file_name(&row.file_name);
    let disposition = if matches!(
        row.mime_type.as_str(),
        "application/pdf" | "image/png" | "image/jpeg" | "image/webp"
    ) {
        "inline"
    } else {
        "attachment"
    };
    if let Ok(cd) = HeaderValue::from_str(&format!("{disposition}; filename=\"{safe_name}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, cd);
    }

    if let Some(range_val) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        let range = parse_byte_range(range_val, total_size)?;
        let (chunk, total) = state
            .blobs
            .get_range(&row.sha256_hash, range.start, range.end_inclusive)
            .await?;
        let actual_end = range.start + chunk.len() as u64 - 1;
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from(chunk.len()));
        if let Ok(cr) =
            HeaderValue::from_str(&format!("bytes {}-{}/{}", range.start, actual_end, total))
        {
            headers.insert(header::CONTENT_RANGE, cr);
        }
        return Ok((StatusCode::PARTIAL_CONTENT, headers, chunk));
    }

    let bytes = state.blobs.get(&row.sha256_hash).await?;
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(bytes.len()));
    Ok((StatusCode::OK, headers, bytes))
}

async fn delete_attachment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let now = Utc::now();
    let mut tx = state.pool.begin().await?;
    let version = sqlx::query_scalar::<_, i32>(
        r#"
        UPDATE attachments
        SET deleted_at = $1, updated_at = $1, version = version + 1
        WHERE id = $2 AND workspace_id = $3 AND deleted_at IS NULL
        RETURNING version
        "#,
    )
    .bind(now)
    .bind(id)
    .bind(wid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Attachment not found"))?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "attachment",
        id,
        "delete",
        serde_json::json!({ "id": id, "deleted_at": now, "version": version }),
    )
    .await?;
    sqlx::query("UPDATE attachments SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct RenameAttachmentRequest {
    file_name: String,
}

async fn rename_attachment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
    Json(body): Json<RenameAttachmentRequest>,
) -> ApiResult<Json<Attachment>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let raw = body.file_name.trim();
    if raw.is_empty() {
        return Err(ApiError::bad_request("file_name cannot be empty"));
    }
    let clean_name = sanitize_file_name(raw);

    let now = Utc::now();
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<
        _,
        (
            Uuid,
            Uuid,
            Uuid,
            String,
            String,
            i64,
            String,
            String,
            Option<String>,
            Option<i32>,
            i32,
            Option<i64>,
            DateTime<Utc>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
        ),
    >(
        r#"
        UPDATE attachments
        SET file_name = $1, updated_at = $2, version = version + 1
        WHERE id = $3 AND workspace_id = $4 AND deleted_at IS NULL
        RETURNING id, workspace_id, item_id, file_name, mime_type, file_size, sha256_hash,
                  storage_key, extracted_text, page_count, version, revision, created_at,
                  updated_at, deleted_at
        "#,
    )
    .bind(&clean_name)
    .bind(now)
    .bind(id)
    .bind(wid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Attachment not found"))?;

    let mut attachment = Attachment {
        id: row.0,
        workspace_id: row.1,
        item_id: row.2,
        file_name: row.3,
        mime_type: row.4,
        file_size: row.5,
        sha256_hash: row.6,
        storage_key: row.7,
        extracted_text: row.8,
        page_count: row.9,
        version: row.10,
        revision: row.11,
        created_at: row.12,
        updated_at: row.13,
        deleted_at: row.14,
    };

    let rev = append_sync_log(
        &mut tx,
        wid,
        "attachment",
        attachment.id,
        "upsert",
        serde_json::to_value(&attachment).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE attachments SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(attachment.id)
        .execute(&mut *tx)
        .await?;
    attachment.revision = Some(rev);

    tx.commit().await?;
    Ok(Json(attachment))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/blobs/{sha256}", head(head_blob))
        .route(
            "/workspaces/{wid}/items/{item_id}/attachments",
            get(list_attachments).post(upload_attachment),
        )
        .route(
            "/workspaces/{wid}/items/{item_id}/attachments/fetch-oa",
            post(fetch_open_access_pdf),
        )
        .route(
            "/workspaces/{wid}/attachments/{id}/file",
            get(download_attachment_file),
        )
        .route(
            "/workspaces/{wid}/attachments/{id}",
            delete(delete_attachment).patch(rename_attachment),
        )
}
