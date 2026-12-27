use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;
use sitasia_core::lookup::citation_graph::CitationGraph;
use sitasia_core::lookup::paper_search::{PaperSearchQuery, PaperSearchResponse};
use sitasia_core::models::ItemDraft;

use crate::error::{ApiError, ApiResult};
use crate::middleware::AuthUser;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct LookupRequest {
    pub identifier: String,
}

async fn lookup_identifier(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(req): Json<LookupRequest>,
) -> ApiResult<Json<ItemDraft>> {
    let trimmed = req.identifier.trim();
    if trimmed.is_empty() {
        return Err(ApiError::bad_request("Identifier cannot be empty"));
    }
    let draft = state.lookup.lookup_identifier(trimmed).await?;
    Ok(Json(draft))
}

#[derive(Debug, Deserialize)]
pub struct LookupTitleRequest {
    pub title: String,
}

async fn lookup_by_title(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(req): Json<LookupTitleRequest>,
) -> ApiResult<Json<Option<ItemDraft>>> {
    let trimmed = req.title.trim();
    if trimmed.is_empty() {
        return Err(ApiError::bad_request("Title cannot be empty"));
    }
    let draft = state.lookup.lookup_by_title(trimmed).await?;
    Ok(Json(draft))
}

#[derive(Debug, Deserialize)]
pub struct CitationGraphRequest {
    pub doi: Option<String>,
    pub title: Option<String>,
    pub max_per_group: Option<usize>,
}

async fn fetch_citation_graph(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(req): Json<CitationGraphRequest>,
) -> ApiResult<Json<CitationGraph>> {
    let has_doi = req.doi.as_deref().is_some_and(|s| !s.trim().is_empty());
    let has_title = req.title.as_deref().is_some_and(|s| !s.trim().is_empty());
    if !has_doi && !has_title {
        return Err(ApiError::bad_request(
            "Provide a DOI or title to build a citation graph",
        ));
    }
    let graph = state
        .lookup
        .fetch_citation_graph(
            req.doi.as_deref(),
            req.title.as_deref(),
            req.max_per_group.unwrap_or(6),
        )
        .await?;
    Ok(Json(graph))
}

async fn search_papers(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(mut req): Json<PaperSearchQuery>,
) -> ApiResult<Json<PaperSearchResponse>> {
    if req.query.trim().is_empty() {
        return Err(ApiError::bad_request("Search query cannot be empty"));
    }
    if req
        .s2_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        req.s2_api_key = state.config.semantic_scholar_api_key.clone();
    }
    let resp = state.lookup.search_papers(&req).await?;
    Ok(Json(resp))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/lookup/identifier", post(lookup_identifier))
        .route("/lookup/title", post(lookup_by_title))
        .route("/lookup/search", post(search_papers))
        .route("/lookup/citation-graph", post(fetch_citation_graph))
}
