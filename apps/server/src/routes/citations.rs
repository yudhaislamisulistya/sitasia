use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sitasia_core::citation::{
    format_citation_clusters, format_citations, list_builtin_styles, CitationClusterEntry,
    CitationFormat, CitationMode, StyleSource,
};
use sitasia_core::models::{Item, ItemDraft, WorkspaceRole};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{require_workspace_role, AuthUser};
use crate::routes::items::ItemRow;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct StyleEntry {
    pub id: String,
    pub name: String,
    pub custom: bool,
}

#[derive(Debug, Deserialize)]
pub struct ListStylesQuery {
    pub workspace_id: Option<Uuid>,
}

async fn list_styles(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ListStylesQuery>,
) -> ApiResult<Json<Vec<StyleEntry>>> {
    let mut styles: Vec<StyleEntry> = list_builtin_styles()
        .into_iter()
        .map(|(id, name)| StyleEntry {
            id: id.to_string(),
            name: name.to_string(),
            custom: false,
        })
        .collect();

    if let Some(wid) = q.workspace_id {
        require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;
        let rows = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, name FROM custom_csl_styles WHERE workspace_id = $1 ORDER BY created_at DESC",
        )
        .bind(wid)
        .fetch_all(&state.pool)
        .await?;
        for (id, name) in rows {
            styles.push(StyleEntry {
                id: id.to_string(),
                name,
                custom: true,
            });
        }
    }

    Ok(Json(styles))
}

#[derive(Debug, Deserialize)]
pub struct UploadCslStyleRequest {
    pub name: String,
    pub csl_id: Option<String>,
    pub csl_xml: String,
}

#[derive(Debug, Serialize)]
pub struct CustomCslStyleResponse {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub csl_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

async fn upload_custom_style(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<UploadCslStyleRequest>,
) -> ApiResult<(StatusCode, Json<CustomCslStyleResponse>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let name = req.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("Style name cannot be empty"));
    }
    const MAX_CSL_XML_BYTES: usize = 2 * 1024 * 1024;
    if req.csl_xml.len() > MAX_CSL_XML_BYTES {
        return Err(ApiError::PayloadTooLarge(
            "Custom CSL XML exceeds maximum allowed size of 2 MiB".to_string(),
        ));
    }
    let lower_xml = req.csl_xml.to_ascii_lowercase();
    if lower_xml.contains("<!doctype") || lower_xml.contains("<!entity") {
        return Err(ApiError::bad_request(
            "CSL XML must not contain DOCTYPE or ENTITY declarations",
        ));
    }

    // Validate CSL XML using sitasia-core's hayagriva parser before persisting.
    let probe = ItemDraft {
        title: "Validation Probe".to_string(),
        ..Default::default()
    };
    format_citations(
        &[probe],
        &StyleSource::CustomCslXml(req.csl_xml.clone()),
        CitationFormat::Plain,
    )?;

    let id = Uuid::now_v7();
    let now = Utc::now();
    sqlx::query(
        r#"
        INSERT INTO custom_csl_styles (id, workspace_id, name, csl_id, csl_xml, created_by, created_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(id)
    .bind(wid)
    .bind(name)
    .bind(&req.csl_id)
    .bind(&req.csl_xml)
    .bind(auth.id)
    .bind(now)
    .execute(&state.pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(CustomCslStyleResponse {
            id,
            workspace_id: wid,
            name: name.to_string(),
            csl_id: req.csl_id,
            created_at: now,
        }),
    ))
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

#[derive(Debug, Deserialize)]
pub struct FormatCitationsRequest {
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

#[derive(Debug, Serialize)]
pub struct FormatCitationsResponse {
    pub style: String,
    pub mode: Option<CitationMode>,
    pub in_text: Vec<String>,
    pub bibliography: Vec<String>,
}

async fn format_citations_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<FormatCitationsRequest>,
) -> ApiResult<Json<FormatCitationsResponse>> {
    let mut requested_ids: Vec<Uuid> = Vec::new();
    for id in &req.item_ids {
        if !requested_ids.contains(id) {
            requested_ids.push(*id);
        }
    }
    if let Some(clusters) = &req.clusters {
        for cluster in clusters {
            for entry in cluster {
                if !requested_ids.contains(&entry.item_id) {
                    requested_ids.push(entry.item_id);
                }
            }
        }
    }

    if requested_ids.is_empty() {
        return Ok(Json(FormatCitationsResponse {
            style: req.style,
            mode: req.mode,
            in_text: Vec::new(),
            bibliography: Vec::new(),
        }));
    }

    let rows = sqlx::query_as::<_, ItemRow>(
        r#"
        SELECT i.id, i.workspace_id, i.item_type, i.citation_key, i.title, i.abstract_text,
               i.authors_json, i.year, i.date_issued, i.venue, i.volume, i.issue, i.pages,
               i.publisher, i.doi, i.isbn, i.issn, i.arxiv_id, i.pmid, i.url, i.language,
               i.csl_json, i.extra_json, i.is_favorite, i.is_read, i.is_trashed, i.trashed_at,
               i.version, i.revision, i.created_by, i.created_at, i.updated_at, i.deleted_at
        FROM items i
        INNER JOIN workspace_members m ON m.workspace_id = i.workspace_id AND m.user_id = $1
        WHERE i.id = ANY($2)
          AND i.deleted_at IS NULL
        "#,
    )
    .bind(auth.id)
    .bind(&requested_ids)
    .fetch_all(&state.pool)
    .await?;

    // Preserve caller-requested item order and map UUID -> draft index.
    let mut drafts = Vec::with_capacity(requested_ids.len());
    let mut id_to_index: HashMap<Uuid, usize> = HashMap::with_capacity(requested_ids.len());
    for wanted in &requested_ids {
        if let Some(row) = rows.iter().find(|r| r.id == *wanted) {
            let item = Item::from(ItemRow {
                id: row.id,
                workspace_id: row.workspace_id,
                item_type: row.item_type.clone(),
                citation_key: row.citation_key.clone(),
                title: row.title.clone(),
                abstract_text: row.abstract_text.clone(),
                authors_json: row.authors_json.clone(),
                year: row.year,
                date_issued: row.date_issued.clone(),
                venue: row.venue.clone(),
                volume: row.volume.clone(),
                issue: row.issue.clone(),
                pages: row.pages.clone(),
                publisher: row.publisher.clone(),
                doi: row.doi.clone(),
                isbn: row.isbn.clone(),
                issn: row.issn.clone(),
                arxiv_id: row.arxiv_id.clone(),
                pmid: row.pmid.clone(),
                url: row.url.clone(),
                language: row.language.clone(),
                csl_json: row.csl_json.clone(),
                extra_json: row.extra_json.clone(),
                is_favorite: row.is_favorite,
                is_read: row.is_read,
                is_trashed: row.is_trashed,
                trashed_at: row.trashed_at,
                version: row.version,
                revision: row.revision,
                created_by: row.created_by,
                created_at: row.created_at,
                updated_at: row.updated_at,
                deleted_at: row.deleted_at,
                has_pdf: row.has_pdf,
            });
            id_to_index.insert(*wanted, drafts.len());
            drafts.push(item.to_draft());
        }
    }

    if drafts.is_empty() {
        return Err(ApiError::not_found("No accessible items found for the given item_ids"));
    }

    let style_source = if let Ok(style_uuid) = Uuid::parse_str(req.style.trim()) {
        let xml = sqlx::query_scalar::<_, String>(
            r#"
            SELECT s.csl_xml
            FROM custom_csl_styles s
            INNER JOIN workspace_members m ON m.workspace_id = s.workspace_id AND m.user_id = $1
            WHERE s.id = $2
              AND ($3::uuid IS NULL OR s.workspace_id = $3)
            "#,
        )
        .bind(auth.id)
        .bind(style_uuid)
        .bind(req.workspace_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Custom CSL style not found"))?;
        StyleSource::CustomCslXml(xml)
    } else {
        StyleSource::BuiltIn(req.style.clone())
    };

    let output_fmt = req.format.unwrap_or(CitationFormat::Plain);
    let rendered = if let Some(raw_clusters) = &req.clusters {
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
            req.locale.as_deref(),
        )?
    } else if req.locale.as_deref().is_some_and(|l| !l.trim().is_empty()) {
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
            req.locale.as_deref(),
        )?
    } else {
        format_citations(&drafts, &style_source, output_fmt)?
    };

    let (in_text, bibliography) = match req.mode {
        Some(CitationMode::InText) => (rendered.in_text, Vec::new()),
        Some(CitationMode::Bibliography) => (Vec::new(), rendered.bibliography),
        None => (rendered.in_text, rendered.bibliography),
    };

    Ok(Json(FormatCitationsResponse {
        style: req.style,
        mode: req.mode,
        in_text,
        bibliography,
    }))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/citations/styles", get(list_styles))
        .route(
            "/workspaces/{wid}/citations/styles",
            post(upload_custom_style),
        )
        .route("/citations/format", post(format_citations_handler))
}
