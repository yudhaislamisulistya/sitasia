use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;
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

pub fn router() -> Router<AppState> {
    Router::new().route("/lookup/identifier", post(lookup_identifier))
}
