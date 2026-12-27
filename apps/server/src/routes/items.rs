use std::collections::HashSet;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sitasia_core::dedup::{
    find_duplicates, group_duplicate_clusters, merge_items, DedupConfig, DuplicateCandidate,
    MergeAllResult,
};
use sitasia_core::lookup::retraction::{apply_retraction_to_extra, RetractionStatus};
use sitasia_core::models::{
    disambiguate_citation_key, generate_citation_key, normalize_doi, Author, Item, ItemDraft,
    ItemType, WorkspaceRole,
};
use sitasia_core::parsers::{export_references, parse_references, ReferenceFormat};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{require_workspace_role, AuthUser};
use crate::routes::sync::append_sync_log;
use crate::state::AppState;

#[derive(Debug, sqlx::FromRow)]
pub struct ItemRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub item_type: String,
    pub citation_key: String,
    pub title: String,
    pub abstract_text: Option<String>,
    pub authors_json: Value,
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
    #[sqlx(default)]
    pub has_pdf: Option<bool>,
}

impl From<ItemRow> for Item {
    fn from(r: ItemRow) -> Self {
        let authors: Vec<Author> = serde_json::from_value(r.authors_json).unwrap_or_default();
        Self {
            id: r.id,
            workspace_id: r.workspace_id,
            item_type: ItemType::from_csl_str(&r.item_type),
            citation_key: r.citation_key,
            title: r.title,
            abstract_text: r.abstract_text,
            authors,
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
            has_pdf: r.has_pdf,
        }
    }
}

pub fn build_authors_text(authors: &[Author]) -> String {
    authors
        .iter()
        .map(Author::display_name)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Deserialize, Default)]
pub struct ListItemsQuery {
    pub collection_id: Option<Uuid>,
    pub tag_id: Option<Uuid>,
    pub is_favorite: Option<bool>,
    pub is_read: Option<bool>,
    pub is_trashed: Option<bool>,
    pub has_pdf: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

const ITEM_SELECT_COLS: &str = r#"
    i.id, i.workspace_id, i.item_type, i.citation_key, i.title, i.abstract_text,
    i.authors_json, i.year, i.date_issued, i.venue, i.volume, i.issue, i.pages,
    i.publisher, i.doi, i.isbn, i.issn, i.arxiv_id, i.pmid, i.url, i.language,
    i.csl_json, i.extra_json, i.is_favorite, i.is_read, i.is_trashed, i.trashed_at,
    i.version, i.revision, i.created_by, i.created_at, i.updated_at, i.deleted_at
"#;

async fn list_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Query(q): Query<ListItemsQuery>,
) -> ApiResult<Json<Vec<Item>>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let limit = q.limit.unwrap_or(100).clamp(1, 2000);
    let offset = q.offset.unwrap_or(0).max(0);
    let is_trashed = q.is_trashed.unwrap_or(false);

    let sql = format!(
        r#"
        SELECT {ITEM_SELECT_COLS},
               EXISTS (
                   SELECT 1 FROM attachments a
                   WHERE a.item_id = i.id AND a.deleted_at IS NULL AND a.mime_type = 'application/pdf'
               ) AS has_pdf
        FROM items i
        WHERE i.workspace_id = $1
          AND i.deleted_at IS NULL
          AND i.is_trashed = $2
          AND ($3::boolean IS NULL OR i.is_favorite = $3)
          AND ($4::boolean IS NULL OR i.is_read = $4)
          AND ($5::uuid IS NULL OR EXISTS (
              SELECT 1 FROM item_collections ic
              WHERE ic.item_id = i.id AND ic.collection_id = $5
          ))
          AND ($6::uuid IS NULL OR EXISTS (
              SELECT 1 FROM item_tags it
              WHERE it.item_id = i.id AND it.tag_id = $6
          ))
          AND ($7::boolean IS NULL OR EXISTS (
              SELECT 1 FROM attachments a
              WHERE a.item_id = i.id AND a.deleted_at IS NULL AND a.mime_type = 'application/pdf'
          ) = $7)
        ORDER BY i.updated_at DESC
        LIMIT $8 OFFSET $9
        "#
    );

    let rows = sqlx::query_as::<_, ItemRow>(&sql)
        .bind(wid)
        .bind(is_trashed)
        .bind(q.is_favorite)
        .bind(q.is_read)
        .bind(q.collection_id)
        .bind(q.tag_id)
        .bind(q.has_pdf)
        .bind(limit)
        .bind(offset)
        .fetch_all(&state.pool)
        .await?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

pub async fn insert_item_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item: &mut Item,
) -> ApiResult<()> {
    let authors_json = serde_json::to_value(&item.authors)
        .map_err(|e| ApiError::internal(format!("Failed to serialize authors: {e}")))?;
    let authors_text = build_authors_text(&item.authors);

    sqlx::query(
        r#"
        INSERT INTO items (
            id, workspace_id, item_type, citation_key, title, abstract_text,
            authors_json, authors_text, year, date_issued, venue, volume, issue,
            pages, publisher, doi, isbn, issn, arxiv_id, pmid, url, language,
            csl_json, extra_json, is_favorite, is_read, is_trashed, trashed_at,
            version, created_by, created_at, updated_at, deleted_at
        ) VALUES (
            $1, $2, $3, $4, $5, $6,
            $7, $8, $9, $10, $11, $12, $13,
            $14, $15, $16, $17, $18, $19, $20, $21, $22,
            $23, $24, $25, $26, $27, $28,
            $29, $30, $31, $32, $33
        )
        "#,
    )
    .bind(item.id)
    .bind(item.workspace_id)
    .bind(item.item_type.as_csl_str())
    .bind(&item.citation_key)
    .bind(&item.title)
    .bind(&item.abstract_text)
    .bind(authors_json)
    .bind(authors_text)
    .bind(item.year)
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
    .bind(&item.csl_json)
    .bind(&item.extra_json)
    .bind(item.is_favorite)
    .bind(item.is_read)
    .bind(item.is_trashed)
    .bind(item.trashed_at)
    .bind(item.version)
    .bind(item.created_by)
    .bind(item.created_at)
    .bind(item.updated_at)
    .bind(item.deleted_at)
    .execute(&mut **tx)
    .await?;

    let rev = append_sync_log(
        tx,
        item.workspace_id,
        "item",
        item.id,
        "upsert",
        serde_json::to_value(&*item).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE items SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(item.id)
        .execute(&mut **tx)
        .await?;
    item.revision = Some(rev);

    Ok(())
}

async fn create_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(draft): Json<ItemDraft>,
) -> ApiResult<(StatusCode, Json<Item>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;
    if draft.title.trim().is_empty() {
        return Err(ApiError::bad_request("Item title cannot be empty"));
    }

    let mut item = draft.into_item(wid, Some(auth.id));
    let mut tx = state.pool.begin().await?;
    insert_item_tx(&mut tx, &mut item).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(item)))
}

async fn get_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Item>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let sql = format!(
        "SELECT {ITEM_SELECT_COLS} FROM items i WHERE i.id = $1 AND i.workspace_id = $2 AND i.deleted_at IS NULL"
    );
    let row = sqlx::query_as::<_, ItemRow>(&sql)
        .bind(id)
        .bind(wid)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Item not found"))?;

    Ok(Json(row.into()))
}

#[derive(Debug, Deserialize)]
pub struct UpdateItemRequest {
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

pub async fn update_item_row_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item: &mut Item,
) -> ApiResult<()> {
    let authors_json = serde_json::to_value(&item.authors)
        .map_err(|e| ApiError::internal(format!("Failed to serialize authors: {e}")))?;
    let authors_text = build_authors_text(&item.authors);
    item.refresh_csl_json();

    sqlx::query(
        r#"
        UPDATE items SET
            item_type = $1, citation_key = $2, title = $3, abstract_text = $4,
            authors_json = $5, authors_text = $6, year = $7, date_issued = $8,
            venue = $9, volume = $10, issue = $11, pages = $12, publisher = $13,
            doi = $14, isbn = $15, issn = $16, arxiv_id = $17, pmid = $18,
            url = $19, language = $20, csl_json = $21, extra_json = $22,
            is_favorite = $23, is_read = $24, is_trashed = $25, trashed_at = $26,
            version = $27, updated_at = $28, deleted_at = $29
        WHERE id = $30 AND workspace_id = $31
        "#,
    )
    .bind(item.item_type.as_csl_str())
    .bind(&item.citation_key)
    .bind(&item.title)
    .bind(&item.abstract_text)
    .bind(authors_json)
    .bind(authors_text)
    .bind(item.year)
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
    .bind(&item.csl_json)
    .bind(&item.extra_json)
    .bind(item.is_favorite)
    .bind(item.is_read)
    .bind(item.is_trashed)
    .bind(item.trashed_at)
    .bind(item.version)
    .bind(item.updated_at)
    .bind(item.deleted_at)
    .bind(item.id)
    .bind(item.workspace_id)
    .execute(&mut **tx)
    .await?;

    let op = if item.deleted_at.is_some() {
        "delete"
    } else {
        "upsert"
    };
    let rev = append_sync_log(
        tx,
        item.workspace_id,
        "item",
        item.id,
        op,
        serde_json::to_value(&*item).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE items SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(item.id)
        .execute(&mut **tx)
        .await?;
    item.revision = Some(rev);

    Ok(())
}

async fn update_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateItemRequest>,
) -> ApiResult<Json<Item>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let mut tx = state.pool.begin().await?;
    let sql = format!(
        "SELECT {ITEM_SELECT_COLS} FROM items i WHERE i.id = $1 AND i.workspace_id = $2 AND i.deleted_at IS NULL FOR UPDATE"
    );
    let row = sqlx::query_as::<_, ItemRow>(&sql)
        .bind(id)
        .bind(wid)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::not_found("Item not found"))?;

    let mut item: Item = row.into();
    if let Some(t) = req.item_type {
        item.item_type = t;
    }
    if let Some(k) = req.citation_key {
        let trimmed = k.trim();
        if !trimmed.is_empty() {
            item.citation_key = trimmed.to_string();
        }
    }
    if let Some(title) = req.title {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(ApiError::bad_request("Item title cannot be empty"));
        }
        item.title = trimmed.to_string();
    }
    if let Some(v) = req.abstract_text {
        item.abstract_text = v;
    }
    if let Some(v) = req.authors {
        item.authors = v;
    }
    if let Some(v) = req.year {
        item.year = v;
    }
    if let Some(v) = req.date_issued {
        item.date_issued = v;
    }
    if let Some(v) = req.venue {
        item.venue = v;
    }
    if let Some(v) = req.volume {
        item.volume = v;
    }
    if let Some(v) = req.issue {
        item.issue = v;
    }
    if let Some(v) = req.pages {
        item.pages = v;
    }
    if let Some(v) = req.publisher {
        item.publisher = v;
    }
    if let Some(v) = req.doi {
        item.doi = v.map(|d| normalize_doi(&d)).filter(|d| !d.is_empty());
    }
    if let Some(v) = req.isbn {
        item.isbn = v;
    }
    if let Some(v) = req.issn {
        item.issn = v;
    }
    if let Some(v) = req.arxiv_id {
        item.arxiv_id = v;
    }
    if let Some(v) = req.pmid {
        item.pmid = v;
    }
    if let Some(v) = req.url {
        item.url = v;
    }
    if let Some(v) = req.language {
        item.language = v;
    }
    if let Some(v) = req.extra_json {
        item.extra_json = v;
    }
    if let Some(v) = req.is_favorite {
        item.is_favorite = v;
    }
    if let Some(v) = req.is_read {
        item.is_read = v;
    }
    if let Some(trashed) = req.is_trashed {
        item.is_trashed = trashed;
        item.trashed_at = trashed.then(Utc::now);
    }
    if item.citation_key.trim().is_empty() {
        item.citation_key = generate_citation_key(&item.authors, item.year, &item.title);
    }
    item.version = item.version.saturating_add(1);
    item.updated_at = Utc::now();

    update_item_row_tx(&mut tx, &mut item).await?;
    tx.commit().await?;
    Ok(Json(item))
}

async fn delete_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let now = Utc::now();
    let mut tx = state.pool.begin().await?;
    let version = sqlx::query_scalar::<_, i32>(
        r#"
        UPDATE items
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
    .ok_or_else(|| ApiError::not_found("Item not found"))?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "item",
        id,
        "delete",
        serde_json::json!({ "id": id, "deleted_at": now, "version": version }),
    )
    .await?;
    sqlx::query("UPDATE items SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct ImportItemsRequest {
    pub format: ReferenceFormat,
    pub content: String,
    pub collection_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct ImportItemsResponse {
    pub imported: usize,
    pub items: Vec<Item>,
}

async fn import_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<ImportItemsRequest>,
) -> ApiResult<(StatusCode, Json<ImportItemsResponse>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let drafts = parse_references(req.format, &req.content)?;
    if drafts.is_empty() {
        return Ok((
            StatusCode::OK,
            Json(ImportItemsResponse {
                imported: 0,
                items: Vec::new(),
            }),
        ));
    }

    let mut tx = state.pool.begin().await?;
    let existing_keys: Vec<String> = sqlx::query_scalar(
        "SELECT citation_key FROM items WHERE workspace_id = $1 AND deleted_at IS NULL",
    )
    .bind(wid)
    .fetch_all(&mut *tx)
    .await?;
    let mut used_keys: HashSet<String> = existing_keys
        .into_iter()
        .map(|k| k.trim().to_ascii_lowercase())
        .filter(|k| !k.is_empty())
        .collect();

    let mut created = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let mut item = draft.into_item(wid, Some(auth.id));
        let unique_key = disambiguate_citation_key(&item.citation_key, &mut used_keys);
        if unique_key != item.citation_key {
            item.citation_key = unique_key;
            item.refresh_csl_json();
        }
        insert_item_tx(&mut tx, &mut item).await?;

        if let Some(cid) = req.collection_id {
            sqlx::query(
                r#"
                INSERT INTO item_collections (item_id, collection_id, added_at)
                VALUES ($1, $2, NOW())
                ON CONFLICT (item_id, collection_id) DO NOTHING
                "#,
            )
            .bind(item.id)
            .bind(cid)
            .execute(&mut *tx)
            .await?;
        }
        created.push(item);
    }

    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(ImportItemsResponse {
            imported: created.len(),
            items: created,
        }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct ExportItemsQuery {
    pub format: String,
    pub collection_id: Option<Uuid>,
}

async fn export_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Query(q): Query<ExportItemsQuery>,
) -> ApiResult<impl IntoResponse> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let (format, content_type, filename) = match q.format.trim().to_ascii_lowercase().as_str() {
        "bibtex" | "bib" => (
            ReferenceFormat::BibTeX,
            "application/x-bibtex; charset=utf-8",
            "sitasia-library.bib",
        ),
        "ris" => (
            ReferenceFormat::Ris,
            "application/x-research-info-systems; charset=utf-8",
            "sitasia-library.ris",
        ),
        "csljson" | "csl-json" | "json" => (
            ReferenceFormat::CslJson,
            "application/json; charset=utf-8",
            "sitasia-library.json",
        ),
        "endnotexml" | "endnote-xml" | "endnote" | "xml" => (
            ReferenceFormat::EndNoteXml,
            "application/xml; charset=utf-8",
            "sitasia-library.xml",
        ),
        "latex" | "tex" | "thebibliography" => (
            ReferenceFormat::Latex,
            "application/x-tex; charset=utf-8",
            "sitasia-library.tex",
        ),
        other => {
            return Err(ApiError::bad_request(format!(
                "Unsupported export format '{other}' (expected bibtex, ris, csljson, endnotexml, or latex)"
            )))
        }
    };

    let sql = format!(
        r#"
        SELECT {ITEM_SELECT_COLS}
        FROM items i
        WHERE i.workspace_id = $1
          AND i.deleted_at IS NULL
          AND i.is_trashed = FALSE
          AND ($2::uuid IS NULL OR EXISTS (
              SELECT 1 FROM item_collections ic
              WHERE ic.item_id = i.id AND ic.collection_id = $2
          ))
        ORDER BY i.citation_key ASC
        "#
    );

    let rows = sqlx::query_as::<_, ItemRow>(&sql)
        .bind(wid)
        .bind(q.collection_id)
        .fetch_all(&state.pool)
        .await?;

    let drafts: Vec<ItemDraft> = rows
        .into_iter()
        .map(|r| Item::from(r).to_draft())
        .collect();
    let exported = export_references(format, &drafts)?;

    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, cd);
    }

    Ok((StatusCode::OK, headers, exported))
}

#[derive(Debug, Deserialize)]
pub struct DuplicatesQuery {
    pub threshold: Option<f64>,
}

async fn get_duplicates(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Query(q): Query<DuplicatesQuery>,
) -> ApiResult<Json<Vec<DuplicateCandidate>>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let sql = format!(
        "SELECT {ITEM_SELECT_COLS} FROM items i WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND i.is_trashed = FALSE"
    );
    let rows = sqlx::query_as::<_, ItemRow>(&sql)
        .bind(wid)
        .fetch_all(&state.pool)
        .await?;
    let items: Vec<Item> = rows.into_iter().map(Into::into).collect();

    let cfg = DedupConfig {
        title_similarity_threshold: q.threshold.unwrap_or(0.88).clamp(0.5, 1.0),
    };
    Ok(Json(find_duplicates(&items, &cfg)))
}

#[derive(Debug, Deserialize)]
pub struct MergeItemsRequest {
    pub primary_id: Uuid,
    pub duplicate_id: Uuid,
}

async fn merge_duplicate_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<MergeItemsRequest>,
) -> ApiResult<Json<Item>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;
    if req.primary_id == req.duplicate_id {
        return Err(ApiError::bad_request("Cannot merge an item with itself"));
    }

    let mut tx = state.pool.begin().await?;
    let sql = format!(
        "SELECT {ITEM_SELECT_COLS} FROM items i WHERE i.id = $1 AND i.workspace_id = $2 AND i.deleted_at IS NULL FOR UPDATE"
    );
    let primary: Item = sqlx::query_as::<_, ItemRow>(&sql)
        .bind(req.primary_id)
        .bind(wid)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::not_found("Primary item not found"))?
        .into();
    let secondary: Item = sqlx::query_as::<_, ItemRow>(&sql)
        .bind(req.duplicate_id)
        .bind(wid)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::not_found("Duplicate item not found"))?
        .into();

    let mut merged = merge_items(&primary, &secondary);
    update_item_row_tx(&mut tx, &mut merged).await?;

    // Reassign collections, tags, attachments, and notes from duplicate to primary.
    sqlx::query(
        r#"
        INSERT INTO item_collections (item_id, collection_id, added_at)
        SELECT $1, collection_id, added_at FROM item_collections WHERE item_id = $2
        ON CONFLICT (item_id, collection_id) DO NOTHING
        "#,
    )
    .bind(req.primary_id)
    .bind(req.duplicate_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM item_collections WHERE item_id = $1")
        .bind(req.duplicate_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        r#"
        INSERT INTO item_tags (item_id, tag_id)
        SELECT $1, tag_id FROM item_tags WHERE item_id = $2
        ON CONFLICT (item_id, tag_id) DO NOTHING
        "#,
    )
    .bind(req.primary_id)
    .bind(req.duplicate_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM item_tags WHERE item_id = $1")
        .bind(req.duplicate_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE attachments SET item_id = $1, updated_at = NOW() WHERE item_id = $2 AND workspace_id = $3")
        .bind(req.primary_id)
        .bind(req.duplicate_id)
        .bind(wid)
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE notes SET item_id = $1, updated_at = NOW() WHERE item_id = $2 AND workspace_id = $3")
        .bind(req.primary_id)
        .bind(req.duplicate_id)
        .bind(wid)
        .execute(&mut *tx)
        .await?;

    let now = Utc::now();
    let dup_version = sqlx::query_scalar::<_, i32>(
        "UPDATE items SET deleted_at = $1, updated_at = $1, version = version + 1 WHERE id = $2 RETURNING version",
    )
    .bind(now)
    .bind(req.duplicate_id)
    .fetch_one(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "item",
        req.duplicate_id,
        "delete",
        serde_json::json!({ "id": req.duplicate_id, "deleted_at": now, "version": dup_version }),
    )
    .await?;
    sqlx::query("UPDATE items SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(req.duplicate_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(Json(merged))
}

#[derive(Debug, Deserialize)]
pub struct MergeAllDuplicatesRequest {
    pub threshold: Option<f64>,
}

async fn merge_all_duplicate_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<MergeAllDuplicatesRequest>,
) -> ApiResult<Json<MergeAllResult>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;
    let clamped = req.threshold.unwrap_or(0.88).clamp(0.5, 1.0);

    let mut tx = state.pool.begin().await?;
    let sql = format!(
        "SELECT {ITEM_SELECT_COLS} FROM items i WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND i.is_trashed = FALSE FOR UPDATE"
    );
    let rows = sqlx::query_as::<_, ItemRow>(&sql)
        .bind(wid)
        .fetch_all(&mut *tx)
        .await?;
    let items: Vec<Item> = rows.into_iter().map(Into::into).collect();
    let candidates = find_duplicates(
        &items,
        &DedupConfig {
            title_similarity_threshold: clamped,
        },
    );
    let clusters = group_duplicate_clusters(&items, &candidates);
    if clusters.is_empty() {
        tx.commit().await?;
        return Ok(Json(MergeAllResult {
            merged_groups: 0,
            removed_count: 0,
            remaining_duplicates: candidates.len(),
        }));
    }

    let item_map: std::collections::HashMap<Uuid, &Item> =
        items.iter().map(|i| (i.id, i)).collect();
    let now = Utc::now();
    let mut removed_count = 0usize;
    let mut removed_ids = HashSet::new();

    for (primary_id, dup_ids) in &clusters {
        let Some(&orig_primary) = item_map.get(primary_id) else {
            continue;
        };
        let mut merged = orig_primary.clone();
        for dup_id in dup_ids {
            let Some(&dup_item) = item_map.get(dup_id) else {
                continue;
            };
            merged = merge_items(&merged, dup_item);

            sqlx::query(
                r#"
                INSERT INTO item_collections (item_id, collection_id, added_at)
                SELECT $1, collection_id, added_at FROM item_collections WHERE item_id = $2
                ON CONFLICT (item_id, collection_id) DO NOTHING
                "#,
            )
            .bind(primary_id)
            .bind(dup_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("DELETE FROM item_collections WHERE item_id = $1")
                .bind(dup_id)
                .execute(&mut *tx)
                .await?;

            sqlx::query(
                r#"
                INSERT INTO item_tags (item_id, tag_id)
                SELECT $1, tag_id FROM item_tags WHERE item_id = $2
                ON CONFLICT (item_id, tag_id) DO NOTHING
                "#,
            )
            .bind(primary_id)
            .bind(dup_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("DELETE FROM item_tags WHERE item_id = $1")
                .bind(dup_id)
                .execute(&mut *tx)
                .await?;

            sqlx::query("UPDATE attachments SET item_id = $1, updated_at = NOW() WHERE item_id = $2 AND workspace_id = $3")
                .bind(primary_id)
                .bind(dup_id)
                .bind(wid)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE notes SET item_id = $1, updated_at = NOW() WHERE item_id = $2 AND workspace_id = $3")
                .bind(primary_id)
                .bind(dup_id)
                .bind(wid)
                .execute(&mut *tx)
                .await?;

            let dup_version = sqlx::query_scalar::<_, i32>(
                "UPDATE items SET deleted_at = $1, updated_at = $1, version = version + 1 WHERE id = $2 RETURNING version",
            )
            .bind(now)
            .bind(dup_id)
            .fetch_one(&mut *tx)
            .await?;
            let rev = append_sync_log(
                &mut tx,
                wid,
                "item",
                *dup_id,
                "delete",
                serde_json::json!({ "id": dup_id, "deleted_at": now, "version": dup_version }),
            )
            .await?;
            sqlx::query("UPDATE items SET revision = $1 WHERE id = $2")
                .bind(rev)
                .bind(dup_id)
                .execute(&mut *tx)
                .await?;

            removed_ids.insert(*dup_id);
            removed_count += 1;
        }
        update_item_row_tx(&mut tx, &mut merged).await?;
    }

    tx.commit().await?;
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

    Ok(Json(MergeAllResult {
        merged_groups: clusters.len(),
        removed_count,
        remaining_duplicates,
    }))
}

#[derive(Debug, Serialize)]
pub struct CheckRetractionResponse {
    pub item: Item,
    pub status: RetractionStatus,
}

async fn check_item_retraction(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<CheckRetractionResponse>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let sql = format!(
        "SELECT {ITEM_SELECT_COLS} FROM items i WHERE i.id = $1 AND i.workspace_id = $2 AND i.deleted_at IS NULL"
    );
    let existing: Item = sqlx::query_as::<_, ItemRow>(&sql)
        .bind(id)
        .bind(wid)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Item not found"))?
        .into();

    let doi = existing
        .doi
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request("Reference has no DOI to check retraction status"))?
        .to_string();

    let status = state.lookup.check_retraction(&doi).await?;

    let mut tx = state.pool.begin().await?;
    let lock_sql = format!(
        "SELECT {ITEM_SELECT_COLS} FROM items i WHERE i.id = $1 AND i.workspace_id = $2 AND i.deleted_at IS NULL FOR UPDATE"
    );
    let mut item: Item = sqlx::query_as::<_, ItemRow>(&lock_sql)
        .bind(id)
        .bind(wid)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::not_found("Item not found"))?
        .into();

    apply_retraction_to_extra(&mut item.extra_json, &status);
    update_item_row_tx(&mut tx, &mut item).await?;
    tx.commit().await?;

    Ok(Json(CheckRetractionResponse { item, status }))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/workspaces/{wid}/items",
            get(list_items).post(create_item),
        )
        .route("/workspaces/{wid}/items/import", post(import_items))
        .route("/workspaces/{wid}/items/export", get(export_items))
        .route("/workspaces/{wid}/items/duplicates", get(get_duplicates))
        .route(
            "/workspaces/{wid}/items/duplicates/merge-all",
            post(merge_all_duplicate_items),
        )
        .route("/workspaces/{wid}/items/merge", post(merge_duplicate_items))
        .route(
            "/workspaces/{wid}/items/{id}",
            get(get_item).patch(update_item).delete(delete_item),
        )
        .route(
            "/workspaces/{wid}/items/{id}/check-retraction",
            post(check_item_retraction),
        )
}
