use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sitasia_core::models::{Tag, WorkspaceRole};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{require_workspace_role, AuthUser};
use crate::routes::sync::append_sync_log;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct CreateTagRequest {
    pub name: String,
    pub color_hex: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTagRequest {
    pub name: Option<String>,
    pub color_hex: Option<String>,
}

#[derive(sqlx::FromRow)]
struct TagRow {
    id: Uuid,
    workspace_id: Uuid,
    name: String,
    color_hex: String,
    version: i32,
    revision: Option<i64>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<TagRow> for Tag {
    fn from(r: TagRow) -> Self {
        Self {
            id: r.id,
            workspace_id: r.workspace_id,
            name: r.name,
            color_hex: r.color_hex,
            version: r.version,
            revision: r.revision,
            updated_at: r.updated_at,
            deleted_at: r.deleted_at,
        }
    }
}

fn normalize_color(raw: Option<&str>) -> ApiResult<String> {
    let color = raw.unwrap_or("#6366f1").trim();
    if color.len() == 7
        && color.starts_with('#')
        && color.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
    {
        Ok(color.to_ascii_lowercase())
    } else {
        Err(ApiError::bad_request("color_hex must be formatted as #rrggbb"))
    }
}

async fn list_tags(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
) -> ApiResult<Json<Vec<Tag>>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let rows = sqlx::query_as::<_, TagRow>(
        r#"
        SELECT id, workspace_id, name, color_hex, version, revision, updated_at, deleted_at
        FROM tags
        WHERE workspace_id = $1 AND deleted_at IS NULL
        ORDER BY LOWER(name) ASC
        "#,
    )
    .bind(wid)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

async fn create_tag(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<CreateTagRequest>,
) -> ApiResult<(StatusCode, Json<Tag>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let name = req.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("Tag name cannot be empty"));
    }
    let color_hex = normalize_color(req.color_hex.as_deref())?;
    let id = Uuid::now_v7();
    let now = Utc::now();

    let mut tx = state.pool.begin().await?;
    let mut tag = Tag {
        id,
        workspace_id: wid,
        name: name.to_string(),
        color_hex,
        version: 1,
        revision: None,
        updated_at: now,
        deleted_at: None,
    };

    sqlx::query(
        r#"
        INSERT INTO tags (id, workspace_id, name, color_hex, version, updated_at)
        VALUES ($1, $2, $3, $4, 1, $5)
        "#,
    )
    .bind(tag.id)
    .bind(tag.workspace_id)
    .bind(&tag.name)
    .bind(&tag.color_hex)
    .bind(tag.updated_at)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "tag",
        tag.id,
        "upsert",
        serde_json::to_value(&tag).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE tags SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(tag.id)
        .execute(&mut *tx)
        .await?;
    tag.revision = Some(rev);

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(tag)))
}

async fn update_tag(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, tid)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateTagRequest>,
) -> ApiResult<Json<Tag>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, TagRow>(
        r#"
        SELECT id, workspace_id, name, color_hex, version, revision, updated_at, deleted_at
        FROM tags
        WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL
        FOR UPDATE
        "#,
    )
    .bind(tid)
    .bind(wid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Tag not found"))?;

    let mut tag: Tag = row.into();
    if let Some(name) = req.name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(ApiError::bad_request("Tag name cannot be empty"));
        }
        tag.name = trimmed.to_string();
    }
    if let Some(color) = req.color_hex {
        tag.color_hex = normalize_color(Some(&color))?;
    }
    tag.version = tag.version.saturating_add(1);
    tag.updated_at = Utc::now();

    sqlx::query(
        r#"
        UPDATE tags
        SET name = $1, color_hex = $2, version = $3, updated_at = $4
        WHERE id = $5 AND workspace_id = $6
        "#,
    )
    .bind(&tag.name)
    .bind(&tag.color_hex)
    .bind(tag.version)
    .bind(tag.updated_at)
    .bind(tid)
    .bind(wid)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "tag",
        tid,
        "upsert",
        serde_json::to_value(&tag).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE tags SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(tid)
        .execute(&mut *tx)
        .await?;
    tag.revision = Some(rev);

    tx.commit().await?;
    Ok(Json(tag))
}

async fn delete_tag(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, tid)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let now = Utc::now();
    let mut tx = state.pool.begin().await?;
    let version = sqlx::query_scalar::<_, i32>(
        r#"
        UPDATE tags
        SET deleted_at = $1, updated_at = $1, version = version + 1
        WHERE id = $2 AND workspace_id = $3 AND deleted_at IS NULL
        RETURNING version
        "#,
    )
    .bind(now)
    .bind(tid)
    .bind(wid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Tag not found"))?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "tag",
        tid,
        "delete",
        serde_json::json!({ "id": tid, "deleted_at": now, "version": version }),
    )
    .await?;
    sqlx::query("UPDATE tags SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(tid)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_tag_to_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, tid, item_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let exists_tag = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM tags WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL)",
    )
    .bind(tid)
    .bind(wid)
    .fetch_one(&state.pool)
    .await?;
    if !exists_tag {
        return Err(ApiError::not_found("Tag not found"));
    }

    let exists_item = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM items WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL)",
    )
    .bind(item_id)
    .bind(wid)
    .fetch_one(&state.pool)
    .await?;
    if !exists_item {
        return Err(ApiError::not_found("Item not found"));
    }

    sqlx::query(
        r#"
        INSERT INTO item_tags (item_id, tag_id)
        VALUES ($1, $2)
        ON CONFLICT (item_id, tag_id) DO NOTHING
        "#,
    )
    .bind(item_id)
    .bind(tid)
    .execute(&state.pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

async fn remove_tag_from_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, tid, item_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    sqlx::query(
        r#"
        DELETE FROM item_tags it
        USING tags t
        WHERE it.tag_id = t.id
          AND t.workspace_id = $1
          AND it.tag_id = $2
          AND it.item_id = $3
        "#,
    )
    .bind(wid)
    .bind(tid)
    .bind(item_id)
    .execute(&state.pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/workspaces/{wid}/tags", get(list_tags).post(create_tag))
        .route(
            "/workspaces/{wid}/tags/{tid}",
            patch(update_tag).delete(delete_tag),
        )
        .route(
            "/workspaces/{wid}/tags/{tid}/items/{item_id}",
            post(add_tag_to_item).delete(remove_tag_from_item),
        )
}
