use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sitasia_core::models::{Author, Item, ItemType, WorkspaceRole};
use uuid::Uuid;

use crate::error::ApiResult;
use crate::middleware::{require_workspace_role, AuthUser};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub collection_id: Option<Uuid>,
    pub tag_id: Option<Uuid>,
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SearchHit {
    pub item: Item,
    pub rank: f32,
    pub matched_sources: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub hits: Vec<SearchHit>,
}

#[derive(sqlx::FromRow)]
struct SearchRow {
    id: Uuid,
    workspace_id: Uuid,
    item_type: String,
    citation_key: String,
    title: String,
    abstract_text: Option<String>,
    authors_json: Value,
    year: Option<i32>,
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
    csl_json: Value,
    extra_json: Value,
    is_favorite: bool,
    is_read: bool,
    is_trashed: bool,
    trashed_at: Option<DateTime<Utc>>,
    version: i32,
    revision: Option<i64>,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    rank: f32,
    matched_item: bool,
    matched_note: bool,
    matched_attachment: bool,
}

async fn search_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<SearchResponse>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let query_text = q.q.unwrap_or_default().trim().to_string();
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let offset = q.offset.unwrap_or(0).max(0);

    let rows = if query_text.is_empty() {
        sqlx::query_as::<_, SearchRow>(
            r#"
            SELECT
                i.id, i.workspace_id, i.item_type, i.citation_key, i.title, i.abstract_text,
                i.authors_json, i.year, i.date_issued, i.venue, i.volume, i.issue, i.pages,
                i.publisher, i.doi, i.isbn, i.issn, i.arxiv_id, i.pmid, i.url, i.language,
                i.csl_json, i.extra_json, i.is_favorite, i.is_read, i.is_trashed, i.trashed_at,
                i.version, i.revision, i.created_by, i.created_at, i.updated_at, i.deleted_at,
                1.0::real AS rank,
                FALSE AS matched_item,
                FALSE AS matched_note,
                FALSE AS matched_attachment
            FROM items i
            WHERE i.workspace_id = $1
              AND i.deleted_at IS NULL
              AND i.is_trashed = FALSE
              AND ($2::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM item_collections ic
                  WHERE ic.item_id = i.id AND ic.collection_id = $2
              ))
              AND ($3::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM item_tags it
                  WHERE it.item_id = i.id AND it.tag_id = $3
              ))
              AND ($4::int IS NULL OR i.year >= $4)
              AND ($5::int IS NULL OR i.year <= $5)
            ORDER BY i.updated_at DESC
            LIMIT $6 OFFSET $7
            "#,
        )
        .bind(wid)
        .bind(q.collection_id)
        .bind(q.tag_id)
        .bind(q.year_from)
        .bind(q.year_to)
        .bind(limit)
        .bind(offset)
        .fetch_all(&state.pool)
        .await?
    } else {
        // CTE UNION lets PostgreSQL use Bitmap Index Scans across all three GIN indexes
        // instead of evaluating OR EXISTS across every row in the workspace.
        sqlx::query_as::<_, SearchRow>(
            r#"
            WITH tsq AS (
                SELECT websearch_to_tsquery('simple', $2) AS q
            ),
            matched_ids AS (
                SELECT i.id, TRUE AS matched_item, FALSE AS matched_note, FALSE AS matched_attachment
                FROM items i, tsq
                WHERE i.workspace_id = $1
                  AND i.deleted_at IS NULL
                  AND i.is_trashed = FALSE
                  AND i.search_vector @@ tsq.q
                UNION ALL
                SELECT n.item_id AS id, FALSE, TRUE, FALSE
                FROM notes n, tsq
                WHERE n.workspace_id = $1
                  AND n.item_id IS NOT NULL
                  AND n.deleted_at IS NULL
                  AND n.search_vector @@ tsq.q
                UNION ALL
                SELECT a.item_id AS id, FALSE, FALSE, TRUE
                FROM attachments a, tsq
                WHERE a.workspace_id = $1
                  AND a.deleted_at IS NULL
                  AND a.search_vector @@ tsq.q
            ),
            agg AS (
                SELECT
                    id,
                    BOOL_OR(matched_item) AS matched_item,
                    BOOL_OR(matched_note) AS matched_note,
                    BOOL_OR(matched_attachment) AS matched_attachment
                FROM matched_ids
                GROUP BY id
            )
            SELECT
                i.id, i.workspace_id, i.item_type, i.citation_key, i.title, i.abstract_text,
                i.authors_json, i.year, i.date_issued, i.venue, i.volume, i.issue, i.pages,
                i.publisher, i.doi, i.isbn, i.issn, i.arxiv_id, i.pmid, i.url, i.language,
                i.csl_json, i.extra_json, i.is_favorite, i.is_read, i.is_trashed, i.trashed_at,
                i.version, i.revision, i.created_by, i.created_at, i.updated_at, i.deleted_at,
                GREATEST(
                    CASE WHEN agg.matched_item THEN ts_rank(i.search_vector, tsq.q) ELSE 0.0 END,
                    CASE WHEN agg.matched_note THEN COALESCE((
                        SELECT MAX(ts_rank(n.search_vector, tsq.q))
                        FROM notes n
                        WHERE n.item_id = i.id AND n.workspace_id = i.workspace_id AND n.deleted_at IS NULL
                    ), 0.0) ELSE 0.0 END,
                    CASE WHEN agg.matched_attachment THEN COALESCE((
                        SELECT MAX(ts_rank(a.search_vector, tsq.q))
                        FROM attachments a
                        WHERE a.item_id = i.id AND a.workspace_id = i.workspace_id AND a.deleted_at IS NULL
                    ), 0.0) ELSE 0.0 END
                )::real AS rank,
                agg.matched_item,
                agg.matched_note,
                agg.matched_attachment
            FROM agg
            INNER JOIN items i ON i.id = agg.id
            CROSS JOIN tsq
            WHERE i.workspace_id = $1
              AND i.deleted_at IS NULL
              AND i.is_trashed = FALSE
              AND ($3::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM item_collections ic
                  WHERE ic.item_id = i.id AND ic.collection_id = $3
              ))
              AND ($4::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM item_tags it
                  WHERE it.item_id = i.id AND it.tag_id = $4
              ))
              AND ($5::int IS NULL OR i.year >= $5)
              AND ($6::int IS NULL OR i.year <= $6)
            ORDER BY rank DESC, i.updated_at DESC
            LIMIT $7 OFFSET $8
            "#,
        )
        .bind(wid)
        .bind(&query_text)
        .bind(q.collection_id)
        .bind(q.tag_id)
        .bind(q.year_from)
        .bind(q.year_to)
        .bind(limit)
        .bind(offset)
        .fetch_all(&state.pool)
        .await?
    };

    let hits = rows
        .into_iter()
        .map(|r| {
            let mut matched_sources = Vec::new();
            if r.matched_item {
                matched_sources.push("item");
            }
            if r.matched_note {
                matched_sources.push("note");
            }
            if r.matched_attachment {
                matched_sources.push("attachment");
            }
            let authors: Vec<Author> = serde_json::from_value(r.authors_json).unwrap_or_default();
            let item = Item {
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
                has_pdf: None,
            };
            SearchHit {
                item,
                rank: r.rank,
                matched_sources,
            }
        })
        .collect();

    Ok(Json(SearchResponse {
        query: query_text,
        hits,
    }))
}

pub fn router() -> Router<AppState> {
    Router::new().route("/workspaces/{wid}/search", get(search_items))
}
