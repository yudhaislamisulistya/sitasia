use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll};

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::IntoResponse;
use axum::routing::{get, patch};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use futures_core::Stream;
use serde::Deserialize;
use serde_json::Value;
use sitasia_core::models::{Annotation, AnnotationType, WorkspaceRole};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{require_workspace_role, AuthUser};
use crate::routes::sync::append_sync_log;
use crate::state::{AnnotationEvent, AppState};

fn parse_annotation_type(raw: &str) -> AnnotationType {
    match raw.trim().to_ascii_lowercase().as_str() {
        "note" => AnnotationType::Note,
        "area" => AnnotationType::Area,
        _ => AnnotationType::Highlight,
    }
}

fn annotation_type_str(t: AnnotationType) -> &'static str {
    match t {
        AnnotationType::Highlight => "highlight",
        AnnotationType::Note => "note",
        AnnotationType::Area => "area",
    }
}

#[derive(sqlx::FromRow)]
struct AnnotationRow {
    id: Uuid,
    workspace_id: Uuid,
    attachment_id: Uuid,
    annotation_type: String,
    page_number: i32,
    color_hex: String,
    position_json: Value,
    selected_text: Option<String>,
    comment: Option<String>,
    created_by: Option<Uuid>,
    version: i32,
    revision: Option<i64>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<AnnotationRow> for Annotation {
    fn from(r: AnnotationRow) -> Self {
        Self {
            id: r.id,
            workspace_id: r.workspace_id,
            attachment_id: r.attachment_id,
            annotation_type: parse_annotation_type(&r.annotation_type),
            page_number: r.page_number,
            color_hex: r.color_hex,
            position_json: r.position_json,
            selected_text: r.selected_text,
            comment: r.comment,
            created_by: r.created_by,
            version: r.version,
            revision: r.revision,
            created_at: r.created_at,
            updated_at: r.updated_at,
            deleted_at: r.deleted_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateAnnotationRequest {
    pub annotation_type: AnnotationType,
    pub page_number: i32,
    pub color_hex: Option<String>,
    pub position_json: Option<Value>,
    pub selected_text: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAnnotationRequest {
    pub color_hex: Option<String>,
    pub position_json: Option<Value>,
    pub selected_text: Option<Option<String>>,
    pub comment: Option<Option<String>>,
}

async fn list_annotations(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, aid)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<Annotation>>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let rows = sqlx::query_as::<_, AnnotationRow>(
        r#"
        SELECT id, workspace_id, attachment_id, annotation_type, page_number, color_hex,
               position_json, selected_text, comment, created_by, version, revision,
               created_at, updated_at, deleted_at
        FROM annotations
        WHERE workspace_id = $1 AND attachment_id = $2 AND deleted_at IS NULL
        ORDER BY page_number ASC, created_at ASC
        "#,
    )
    .bind(wid)
    .bind(aid)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

async fn create_annotation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, aid)): Path<(Uuid, Uuid)>,
    Json(req): Json<CreateAnnotationRequest>,
) -> ApiResult<(StatusCode, Json<Annotation>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;
    if req.page_number < 1 {
        return Err(ApiError::bad_request("page_number must be >= 1"));
    }

    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM attachments WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL)",
    )
    .bind(aid)
    .bind(wid)
    .fetch_one(&state.pool)
    .await?;
    if !exists {
        return Err(ApiError::not_found("Attachment not found"));
    }

    let now = Utc::now();
    let mut ann = Annotation {
        id: Uuid::now_v7(),
        workspace_id: wid,
        attachment_id: aid,
        annotation_type: req.annotation_type,
        page_number: req.page_number,
        color_hex: req
            .color_hex
            .unwrap_or_else(|| "#facc15".to_string())
            .to_ascii_lowercase(),
        position_json: req
            .position_json
            .unwrap_or_else(|| Value::Object(serde_json::Map::new())),
        selected_text: req.selected_text,
        comment: req.comment,
        created_by: Some(auth.id),
        version: 1,
        revision: None,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO annotations (
            id, workspace_id, attachment_id, annotation_type, page_number, color_hex,
            position_json, selected_text, comment, created_by, version, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 1, $11, $11)
        "#,
    )
    .bind(ann.id)
    .bind(ann.workspace_id)
    .bind(ann.attachment_id)
    .bind(annotation_type_str(ann.annotation_type))
    .bind(ann.page_number)
    .bind(&ann.color_hex)
    .bind(&ann.position_json)
    .bind(&ann.selected_text)
    .bind(&ann.comment)
    .bind(ann.created_by)
    .bind(ann.created_at)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "annotation",
        ann.id,
        "upsert",
        serde_json::to_value(&ann).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE annotations SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(ann.id)
        .execute(&mut *tx)
        .await?;
    ann.revision = Some(rev);

    tx.commit().await?;
    let _ = state.annotation_tx.send(AnnotationEvent {
        workspace_id: wid,
        attachment_id: aid,
        event_type: "created".to_string(),
        annotation: Some(ann.clone()),
        deleted_id: None,
        actor_id: auth.id,
    });
    Ok((StatusCode::CREATED, Json(ann)))
}

async fn update_annotation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateAnnotationRequest>,
) -> ApiResult<Json<Annotation>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, AnnotationRow>(
        r#"
        SELECT id, workspace_id, attachment_id, annotation_type, page_number, color_hex,
               position_json, selected_text, comment, created_by, version, revision,
               created_at, updated_at, deleted_at
        FROM annotations
        WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL
        FOR UPDATE
        "#,
    )
    .bind(id)
    .bind(wid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Annotation not found"))?;

    let mut ann: Annotation = row.into();
    if let Some(color) = req.color_hex {
        ann.color_hex = color.to_ascii_lowercase();
    }
    if let Some(pos) = req.position_json {
        ann.position_json = pos;
    }
    if let Some(txt) = req.selected_text {
        ann.selected_text = txt;
    }
    if let Some(comment) = req.comment {
        ann.comment = comment;
    }
    ann.version = ann.version.saturating_add(1);
    ann.updated_at = Utc::now();

    sqlx::query(
        r#"
        UPDATE annotations
        SET color_hex = $1, position_json = $2, selected_text = $3, comment = $4,
            version = $5, updated_at = $6
        WHERE id = $7 AND workspace_id = $8
        "#,
    )
    .bind(&ann.color_hex)
    .bind(&ann.position_json)
    .bind(&ann.selected_text)
    .bind(&ann.comment)
    .bind(ann.version)
    .bind(ann.updated_at)
    .bind(id)
    .bind(wid)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "annotation",
        id,
        "upsert",
        serde_json::to_value(&ann).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE annotations SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    ann.revision = Some(rev);

    tx.commit().await?;
    let _ = state.annotation_tx.send(AnnotationEvent {
        workspace_id: wid,
        attachment_id: ann.attachment_id,
        event_type: "updated".to_string(),
        annotation: Some(ann.clone()),
        deleted_id: None,
        actor_id: auth.id,
    });
    Ok(Json(ann))
}

async fn delete_annotation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let now = Utc::now();
    let mut tx = state.pool.begin().await?;
    let (attachment_id, version): (Uuid, i32) = sqlx::query_as(
        r#"
        UPDATE annotations
        SET deleted_at = $1, updated_at = $1, version = version + 1
        WHERE id = $2 AND workspace_id = $3 AND deleted_at IS NULL
        RETURNING attachment_id, version
        "#,
    )
    .bind(now)
    .bind(id)
    .bind(wid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Annotation not found"))?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "annotation",
        id,
        "delete",
        serde_json::json!({ "id": id, "deleted_at": now, "version": version }),
    )
    .await?;
    sqlx::query("UPDATE annotations SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    let _ = state.annotation_tx.send(AnnotationEvent {
        workspace_id: wid,
        attachment_id,
        event_type: "deleted".to_string(),
        annotation: None,
        deleted_id: Some(id),
        actor_id: auth.id,
    });
    Ok(StatusCode::NO_CONTENT)
}

async fn export_annotations_markdown(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, aid)): Path<(Uuid, Uuid)>,
) -> ApiResult<impl IntoResponse> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let file_name = sqlx::query_scalar::<_, String>(
        "SELECT file_name FROM attachments WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL",
    )
    .bind(aid)
    .bind(wid)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Attachment not found"))?;

    let rows = sqlx::query_as::<_, AnnotationRow>(
        r#"
        SELECT id, workspace_id, attachment_id, annotation_type, page_number, color_hex,
               position_json, selected_text, comment, created_by, version, revision,
               created_at, updated_at, deleted_at
        FROM annotations
        WHERE workspace_id = $1 AND attachment_id = $2 AND deleted_at IS NULL
        ORDER BY page_number ASC, created_at ASC
        "#,
    )
    .bind(wid)
    .bind(aid)
    .fetch_all(&state.pool)
    .await?;

    let mut md = format!("# Annotations — {file_name}\n\n");
    for row in rows {
        let link = format!("sitasia://attachment/{aid}?page={}&annotation={}", row.page_number, row.id);
        md.push_str(&format!(
            "## Page {} ({}) [Jump]({link})\n\n",
            row.page_number, row.annotation_type
        ));
        if let Some(selected) = row.selected_text.as_deref().filter(|s| !s.trim().is_empty()) {
            for line in selected.lines() {
                md.push_str(&format!("> {line}\n"));
            }
            md.push('\n');
        }
        if let Some(comment) = row.comment.as_deref().filter(|s| !s.trim().is_empty()) {
            md.push_str(&format!("{comment}\n\n"));
        }
    }

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/markdown; charset=utf-8"),
    );
    Ok((StatusCode::OK, headers, md))
}

struct MpscEventStream(mpsc::Receiver<Result<Event, Infallible>>);

impl Stream for MpscEventStream {
    type Item = Result<Event, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

async fn stream_annotations(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, aid)): Path<(Uuid, Uuid)>,
) -> ApiResult<impl IntoResponse> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let mut rx = state.annotation_tx.subscribe();
    let (tx, mpsc_rx) = mpsc::channel(64);
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    if ev.workspace_id == wid && ev.attachment_id == aid {
                        if let Ok(data) = serde_json::to_string(&ev) {
                            let event = Event::default().event("annotation").data(data);
                            if tx.send(Ok(event)).await.is_err() {
                                break;
                            }
                        }
                    }
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            }
        }
    });

    Ok(Sse::new(MpscEventStream(mpsc_rx)).keep_alive(KeepAlive::default()))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/workspaces/{wid}/attachments/{aid}/annotations",
            get(list_annotations).post(create_annotation),
        )
        .route(
            "/workspaces/{wid}/attachments/{aid}/annotations/stream",
            get(stream_annotations),
        )
        .route(
            "/workspaces/{wid}/attachments/{aid}/annotations/markdown",
            get(export_annotations_markdown),
        )
        .route(
            "/workspaces/{wid}/annotations/{id}",
            patch(update_annotation).delete(delete_annotation),
        )
}
