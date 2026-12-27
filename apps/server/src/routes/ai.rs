use axum::extract::{Path, State};
use axum::routing::post;
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;
use sitasia_core::ai::{
    ask_paper_question, chunk_pdf_pages, extract_structured_summary, hybrid_semantic_search,
    AiAnswer, AiConfig, ContextChunk, SemanticCandidate, SemanticSearchResponse,
    StructuredPaperSummary,
};
use sitasia_core::models::{Note, WorkspaceRole};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{require_workspace_role, AuthUser};
use crate::routes::sync::append_sync_log;
use crate::state::AppState;

async fn collect_item_chunks(
    state: &AppState,
    wid: Uuid,
    item_id: Uuid,
) -> ApiResult<(String, Vec<ContextChunk>)> {
    let item = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT title, abstract_text FROM items WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL",
    )
    .bind(item_id)
    .bind(wid)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Item not found"))?;

    let (title, abstract_text) = item;
    let mut chunks = Vec::new();
    if let Some(abs) = abstract_text.as_deref().filter(|s| !s.trim().is_empty()) {
        chunks.push(ContextChunk {
            source: "Abstract".to_string(),
            page_number: None,
            text: abs.trim().to_string(),
            score: 0.0,
        });
    }

    let extracted_rows = sqlx::query_scalar::<_, String>(
        r#"
        SELECT extracted_text
        FROM attachments
        WHERE workspace_id = $1 AND item_id = $2 AND deleted_at IS NULL AND extracted_text IS NOT NULL
        "#,
    )
    .bind(wid)
    .bind(item_id)
    .fetch_all(&state.pool)
    .await?;

    for text in extracted_rows {
        if !text.trim().is_empty() {
            chunks.extend(chunk_pdf_pages(&text, 1400));
        }
    }

    let note_rows = sqlx::query_as::<_, (String, String)>(
        r#"
        SELECT title, content_md
        FROM notes
        WHERE workspace_id = $1 AND item_id = $2 AND deleted_at IS NULL
        "#,
    )
    .bind(wid)
    .bind(item_id)
    .fetch_all(&state.pool)
    .await?;

    for (note_title, content) in note_rows {
        if !content.trim().is_empty() {
            chunks.push(ContextChunk {
                source: format!("Note: {note_title}"),
                page_number: None,
                text: content.trim().to_string(),
                score: 0.0,
            });
        }
    }

    Ok((title, chunks))
}

#[derive(Debug, Deserialize)]
pub struct AiAskRequest {
    pub question: String,
    pub config: AiConfig,
}

async fn ai_ask_paper(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, item_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<AiAskRequest>,
) -> ApiResult<Json<AiAnswer>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;
    let (title, chunks) = collect_item_chunks(&state, wid, item_id).await?;
    let answer = ask_paper_question(&state.http_client, &req.config, &title, &req.question, &chunks)
        .await?;
    Ok(Json(answer))
}

#[derive(Debug, Deserialize)]
pub struct AiSummarizeRequest {
    pub config: AiConfig,
    pub save_as_note: Option<bool>,
}

async fn ai_summarize_paper(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, item_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<AiSummarizeRequest>,
) -> ApiResult<Json<StructuredPaperSummary>> {
    let save_as_note = req.save_as_note.unwrap_or(false);
    let required_role = if save_as_note {
        WorkspaceRole::Editor
    } else {
        WorkspaceRole::Viewer
    };
    require_workspace_role(&state.pool, wid, auth.id, required_role).await?;

    let (title, chunks) = collect_item_chunks(&state, wid, item_id).await?;
    let summary =
        extract_structured_summary(&state.http_client, &req.config, &title, &chunks).await?;

    if save_as_note {
        let now = Utc::now();
        let mut note = Note {
            id: Uuid::now_v7(),
            workspace_id: wid,
            item_id: Some(item_id),
            title: format!("AI Summary: {}", title.chars().take(48).collect::<String>()),
            content_md: summary.markdown.clone(),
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
    }

    Ok(Json(summary))
}

#[derive(Debug, Deserialize)]
pub struct AiSemanticSearchRequest {
    pub query: String,
    pub config: Option<AiConfig>,
    pub limit: Option<usize>,
}

async fn ai_semantic_search(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<AiSemanticSearchRequest>,
) -> ApiResult<Json<SemanticSearchResponse>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;
    let limit = req.limit.unwrap_or(25).clamp(1, 100);

    let rows = sqlx::query_as::<_, (Uuid, String, Option<String>, Option<String>)>(
        r#"
        SELECT i.id,
               i.title,
               i.abstract_text,
               (
                   SELECT string_agg(part, E'\n')
                   FROM (
                       SELECT left(n.content_md, 400) AS part
                       FROM notes n
                       WHERE n.item_id = i.id AND n.workspace_id = $1 AND n.deleted_at IS NULL
                       UNION ALL
                       SELECT left(a.extracted_text, 600) AS part
                       FROM attachments a
                       WHERE a.item_id = i.id AND a.workspace_id = $1 AND a.deleted_at IS NULL AND a.extracted_text IS NOT NULL
                   ) sub
               ) AS extra_text
        FROM items i
        WHERE i.workspace_id = $1 AND i.deleted_at IS NULL AND i.is_trashed = FALSE
        ORDER BY i.updated_at DESC
        LIMIT 300
        "#,
    )
    .bind(wid)
    .fetch_all(&state.pool)
    .await?;

    let candidates: Vec<SemanticCandidate> = rows
        .into_iter()
        .map(|(item_id, title, abs, extra)| {
            let mut text = String::new();
            if let Some(a) = abs.as_deref().filter(|s| !s.trim().is_empty()) {
                text.push_str(a.trim());
            }
            if let Some(e) = extra.as_deref().filter(|s| !s.trim().is_empty()) {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(e.trim());
            }
            SemanticCandidate {
                item_id,
                title,
                text,
            }
        })
        .collect();

    let res = hybrid_semantic_search(
        &state.http_client,
        req.config.as_ref(),
        &req.query,
        &candidates,
        limit,
    )
    .await;
    Ok(Json(res))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/workspaces/{wid}/items/{id}/ai/ask", post(ai_ask_paper))
        .route(
            "/workspaces/{wid}/items/{id}/ai/summarize",
            post(ai_summarize_paper),
        )
        .route(
            "/workspaces/{wid}/ai/semantic-search",
            post(ai_semantic_search),
        )
}
