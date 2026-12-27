use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sitasia_core::models::{Note, WorkspaceRole};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{require_workspace_role, AuthUser};
use crate::routes::sync::append_sync_log;
use crate::state::AppState;

#[derive(sqlx::FromRow)]
struct NoteRow {
    id: Uuid,
    workspace_id: Uuid,
    item_id: Option<Uuid>,
    title: String,
    content_md: String,
    version: i32,
    revision: Option<i64>,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<NoteRow> for Note {
    fn from(r: NoteRow) -> Self {
        Self {
            id: r.id,
            workspace_id: r.workspace_id,
            item_id: r.item_id,
            title: r.title,
            content_md: r.content_md,
            version: r.version,
            revision: r.revision,
            created_by: r.created_by,
            created_at: r.created_at,
            updated_at: r.updated_at,
            deleted_at: r.deleted_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ListNotesQuery {
    pub item_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateNoteRequest {
    pub item_id: Option<Uuid>,
    pub title: String,
    pub content_md: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateNoteRequest {
    pub item_id: Option<Option<Uuid>>,
    pub title: Option<String>,
    pub content_md: Option<String>,
}

async fn list_notes(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Query(q): Query<ListNotesQuery>,
) -> ApiResult<Json<Vec<Note>>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let rows = sqlx::query_as::<_, NoteRow>(
        r#"
        SELECT id, workspace_id, item_id, title, content_md, version, revision,
               created_by, created_at, updated_at, deleted_at
        FROM notes
        WHERE workspace_id = $1
          AND deleted_at IS NULL
          AND ($2::uuid IS NULL OR item_id = $2)
        ORDER BY updated_at DESC
        "#,
    )
    .bind(wid)
    .bind(q.item_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

async fn create_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<CreateNoteRequest>,
) -> ApiResult<(StatusCode, Json<Note>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;
    let title = req.title.trim();
    if title.is_empty() {
        return Err(ApiError::bad_request("Note title cannot be empty"));
    }

    let now = Utc::now();
    let mut note = Note {
        id: Uuid::now_v7(),
        workspace_id: wid,
        item_id: req.item_id,
        title: title.to_string(),
        content_md: req.content_md.unwrap_or_default(),
        version: 1,
        revision: None,
        created_by: Some(auth.id),
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO notes (
            id, workspace_id, item_id, title, content_md, version, created_by, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, 1, $6, $7, $7)
        "#,
    )
    .bind(note.id)
    .bind(note.workspace_id)
    .bind(note.item_id)
    .bind(&note.title)
    .bind(&note.content_md)
    .bind(note.created_by)
    .bind(note.created_at)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "note",
        note.id,
        "upsert",
        serde_json::to_value(&note).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE notes SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(note.id)
        .execute(&mut *tx)
        .await?;
    note.revision = Some(rev);

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(note)))
}

async fn get_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Note>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let row = sqlx::query_as::<_, NoteRow>(
        r#"
        SELECT id, workspace_id, item_id, title, content_md, version, revision,
               created_by, created_at, updated_at, deleted_at
        FROM notes
        WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .bind(wid)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Note not found"))?;

    Ok(Json(row.into()))
}

async fn update_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateNoteRequest>,
) -> ApiResult<Json<Note>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, NoteRow>(
        r#"
        SELECT id, workspace_id, item_id, title, content_md, version, revision,
               created_by, created_at, updated_at, deleted_at
        FROM notes
        WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL
        FOR UPDATE
        "#,
    )
    .bind(id)
    .bind(wid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Note not found"))?;

    let mut note: Note = row.into();
    if let Some(item_id) = req.item_id {
        note.item_id = item_id;
    }
    if let Some(title) = req.title {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(ApiError::bad_request("Note title cannot be empty"));
        }
        note.title = trimmed.to_string();
    }
    if let Some(content_md) = req.content_md {
        note.content_md = content_md;
    }
    note.version = note.version.saturating_add(1);
    note.updated_at = Utc::now();

    sqlx::query(
        r#"
        UPDATE notes
        SET item_id = $1, title = $2, content_md = $3, version = $4, updated_at = $5
        WHERE id = $6 AND workspace_id = $7
        "#,
    )
    .bind(note.item_id)
    .bind(&note.title)
    .bind(&note.content_md)
    .bind(note.version)
    .bind(note.updated_at)
    .bind(id)
    .bind(wid)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "note",
        id,
        "upsert",
        serde_json::to_value(&note).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE notes SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    note.revision = Some(rev);

    tx.commit().await?;
    Ok(Json(note))
}

async fn delete_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let now = Utc::now();
    let mut tx = state.pool.begin().await?;
    let version = sqlx::query_scalar::<_, i32>(
        r#"
        UPDATE notes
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
    .ok_or_else(|| ApiError::not_found("Note not found"))?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "note",
        id,
        "delete",
        serde_json::json!({ "id": id, "deleted_at": now, "version": version }),
    )
    .await?;
    sqlx::query("UPDATE notes SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/workspaces/{wid}/notes", get(list_notes).post(create_note))
        .route(
            "/workspaces/{wid}/notes/{id}",
            get(get_note).patch(update_note).delete(delete_note),
        )
}
