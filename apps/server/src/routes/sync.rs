use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sitasia_core::models::{
    generate_citation_key, normalize_doi, Annotation, AnnotationType, Attachment, Collection,
    Item, Note, Tag, WorkspaceRole,
};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{require_workspace_role, AuthUser};
use crate::routes::items::{insert_item_tx, update_item_row_tx, ItemRow};
use crate::state::AppState;

/// Append a mutation entry to `sync_log` and return its monotonic `revision`.
pub async fn append_sync_log(
    tx: &mut Transaction<'_, Postgres>,
    workspace_id: Uuid,
    entity_type: &str,
    entity_id: Uuid,
    operation: &str,
    payload_json: Value,
) -> ApiResult<i64> {
    let rev = sqlx::query_scalar::<_, i64>(
        r#"
        INSERT INTO sync_log (workspace_id, entity_type, entity_id, operation, payload_json)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING revision
        "#,
    )
    .bind(workspace_id)
    .bind(entity_type)
    .bind(entity_id)
    .bind(operation)
    .bind(payload_json)
    .fetch_one(&mut **tx)
    .await?;

    Ok(rev)
}

#[derive(Debug, Deserialize)]
pub struct PullQuery {
    pub since_revision: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SyncLogEntry {
    pub revision: i64,
    pub entity_type: String,
    pub entity_id: Uuid,
    pub operation: String,
    pub payload_json: Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct PullResponse {
    pub current_revision: i64,
    pub has_more: bool,
    pub changes: Vec<SyncLogEntry>,
}

async fn pull_changes(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Query(q): Query<PullQuery>,
) -> ApiResult<Json<PullResponse>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let since = q.since_revision.unwrap_or(0).max(0);
    let limit = q.limit.unwrap_or(500).clamp(1, 1000);

    let rows = sqlx::query_as::<_, (i64, String, Uuid, String, Value, DateTime<Utc>)>(
        r#"
        SELECT revision, entity_type, entity_id, operation, payload_json, created_at
        FROM sync_log
        WHERE workspace_id = $1 AND revision > $2
        ORDER BY revision ASC
        LIMIT $3
        "#,
    )
    .bind(wid)
    .bind(since)
    .bind(limit + 1)
    .fetch_all(&state.pool)
    .await?;

    let has_more = rows.len() as i64 > limit;
    let changes: Vec<SyncLogEntry> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| SyncLogEntry {
            revision: r.0,
            entity_type: r.1,
            entity_id: r.2,
            operation: r.3,
            payload_json: r.4,
            created_at: r.5,
        })
        .collect();

    let current_revision = sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(MAX(revision), 0) FROM sync_log WHERE workspace_id = $1",
    )
    .bind(wid)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(PullResponse {
        current_revision,
        has_more,
        changes,
    }))
}

#[derive(Debug, Deserialize)]
pub struct PushMutation {
    pub entity_type: String,
    pub entity_id: Uuid,
    pub operation: String,
    pub base_version: i32,
    pub payload_json: Value,
}

#[derive(Debug, Deserialize)]
pub struct PushRequest {
    pub mutations: Vec<PushMutation>,
}

#[derive(Debug, Serialize)]
pub struct AcceptedMutation {
    pub entity_type: String,
    pub entity_id: Uuid,
    pub version: i32,
    pub revision: i64,
}

#[derive(Debug, Serialize)]
pub struct SyncConflict {
    pub entity_type: String,
    pub entity_id: Uuid,
    pub base_version: i32,
    pub server_version: i32,
    pub server_payload: Value,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct PushResponse {
    pub current_revision: i64,
    pub accepted: Vec<AcceptedMutation>,
    pub conflicts: Vec<SyncConflict>,
}

fn annotation_type_str(t: AnnotationType) -> &'static str {
    match t {
        AnnotationType::Highlight => "highlight",
        AnnotationType::Note => "note",
        AnnotationType::Area => "area",
    }
}

async fn push_mutations(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<PushRequest>,
) -> ApiResult<Json<PushResponse>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let mut accepted = Vec::new();
    let mut conflicts = Vec::new();

    for m in req.mutations {
        let op = m.operation.trim().to_ascii_lowercase();
        let etype = m.entity_type.trim().to_ascii_lowercase();
        if op != "upsert" && op != "delete" {
            return Err(ApiError::bad_request(format!(
                "Unsupported sync operation '{op}' (expected upsert or delete)"
            )));
        }

        let mut tx = state.pool.begin().await?;
        let outcome = match etype.as_str() {
            "item" => apply_item_mutation(&mut tx, wid, auth.id, &m, &op).await?,
            "collection" => apply_collection_mutation(&mut tx, wid, &m, &op).await?,
            "tag" => apply_tag_mutation(&mut tx, wid, &m, &op).await?,
            "note" => apply_note_mutation(&mut tx, wid, auth.id, &m, &op).await?,
            "attachment" => apply_attachment_mutation(&mut tx, wid, &m, &op).await?,
            "annotation" => apply_annotation_mutation(&mut tx, wid, auth.id, &m, &op).await?,
            other => {
                return Err(ApiError::bad_request(format!(
                    "Unsupported sync entity_type '{other}'"
                )))
            }
        };

        match outcome {
            MutationOutcome::Accepted(acc) => {
                tx.commit().await?;
                accepted.push(acc);
            }
            MutationOutcome::Conflict(conflict) => {
                tx.rollback().await?;
                conflicts.push(conflict);
            }
        }
    }

    let current_revision = sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(MAX(revision), 0) FROM sync_log WHERE workspace_id = $1",
    )
    .bind(wid)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(PushResponse {
        current_revision,
        accepted,
        conflicts,
    }))
}

enum MutationOutcome {
    Accepted(AcceptedMutation),
    Conflict(SyncConflict),
}

async fn apply_item_mutation(
    tx: &mut Transaction<'_, Postgres>,
    wid: Uuid,
    user_id: Uuid,
    m: &PushMutation,
    op: &str,
) -> ApiResult<MutationOutcome> {
    let existing = sqlx::query_as::<_, ItemRow>(
        r#"
        SELECT id, workspace_id, item_type, citation_key, title, abstract_text,
               authors_json, year, date_issued, venue, volume, issue, pages,
               publisher, doi, isbn, issn, arxiv_id, pmid, url, language,
               csl_json, extra_json, is_favorite, is_read, is_trashed, trashed_at,
               version, revision, created_by, created_at, updated_at, deleted_at
        FROM items
        WHERE id = $1 AND workspace_id = $2
        FOR UPDATE
        "#,
    )
    .bind(m.entity_id)
    .bind(wid)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(row) = existing {
        let server_item: Item = row.into();
        if server_item.version != m.base_version {
            return Ok(MutationOutcome::Conflict(SyncConflict {
                entity_type: "item".to_string(),
                entity_id: m.entity_id,
                base_version: m.base_version,
                server_version: server_item.version,
                server_payload: serde_json::to_value(&server_item).unwrap_or_default(),
                reason: "Version mismatch".to_string(),
            }));
        }

        let now = Utc::now();
        if op == "delete" {
            let new_version = server_item.version.saturating_add(1);
            sqlx::query("UPDATE items SET deleted_at = $1, updated_at = $1, version = $2 WHERE id = $3")
                .bind(now)
                .bind(new_version)
                .bind(m.entity_id)
                .execute(&mut **tx)
                .await?;
            let rev = append_sync_log(
                tx,
                wid,
                "item",
                m.entity_id,
                "delete",
                serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": new_version }),
            )
            .await?;
            sqlx::query("UPDATE items SET revision = $1 WHERE id = $2")
                .bind(rev)
                .bind(m.entity_id)
                .execute(&mut **tx)
                .await?;
            return Ok(MutationOutcome::Accepted(AcceptedMutation {
                entity_type: "item".to_string(),
                entity_id: m.entity_id,
                version: new_version,
                revision: rev,
            }));
        }

        let mut incoming: Item = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid item payload: {e}")))?;
        incoming.id = m.entity_id;
        incoming.workspace_id = wid;
        incoming.doi = incoming
            .doi
            .map(|d| normalize_doi(&d))
            .filter(|d| !d.is_empty());
        if incoming.citation_key.trim().is_empty() {
            incoming.citation_key =
                generate_citation_key(&incoming.authors, incoming.year, &incoming.title);
        }
        incoming.version = server_item.version.saturating_add(1);
        incoming.updated_at = now;
        incoming.deleted_at = None;
        update_item_row_tx(tx, &mut incoming).await?;

        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "item".to_string(),
            entity_id: m.entity_id,
            version: incoming.version,
            revision: incoming.revision.unwrap_or(0),
        }))
    } else if op == "upsert" {
        let mut incoming: Item = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid item payload: {e}")))?;
        incoming.id = m.entity_id;
        incoming.workspace_id = wid;
        incoming.created_by = Some(user_id);
        incoming.doi = incoming
            .doi
            .map(|d| normalize_doi(&d))
            .filter(|d| !d.is_empty());
        if incoming.citation_key.trim().is_empty() {
            incoming.citation_key =
                generate_citation_key(&incoming.authors, incoming.year, &incoming.title);
        }
        incoming.refresh_csl_json();
        incoming.version = 1;
        incoming.updated_at = Utc::now();
        incoming.deleted_at = None;
        insert_item_tx(tx, &mut incoming).await?;

        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "item".to_string(),
            entity_id: m.entity_id,
            version: incoming.version,
            revision: incoming.revision.unwrap_or(0),
        }))
    } else {
        let rev = append_sync_log(
            tx,
            wid,
            "item",
            m.entity_id,
            "delete",
            serde_json::json!({ "id": m.entity_id, "deleted_at": Utc::now(), "version": m.base_version + 1 }),
        )
        .await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "item".to_string(),
            entity_id: m.entity_id,
            version: m.base_version + 1,
            revision: rev,
        }))
    }
}

async fn apply_collection_mutation(
    tx: &mut Transaction<'_, Postgres>,
    wid: Uuid,
    m: &PushMutation,
    op: &str,
) -> ApiResult<MutationOutcome> {
    let existing = sqlx::query_as::<_, (i32, Option<Uuid>, String, Option<String>, i32, DateTime<Utc>, Option<DateTime<Utc>>)>(
        "SELECT version, parent_id, name, icon, sort_order, updated_at, deleted_at FROM collections WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(m.entity_id)
    .bind(wid)
    .fetch_optional(&mut **tx)
    .await?;

    let now = Utc::now();
    if let Some((ver, parent_id, name, icon, sort_order, updated_at, deleted_at)) = existing {
        if ver != m.base_version {
            return Ok(MutationOutcome::Conflict(SyncConflict {
                entity_type: "collection".to_string(),
                entity_id: m.entity_id,
                base_version: m.base_version,
                server_version: ver,
                server_payload: serde_json::json!({
                    "id": m.entity_id, "workspace_id": wid, "parent_id": parent_id,
                    "name": name, "icon": icon, "sort_order": sort_order,
                    "version": ver, "updated_at": updated_at, "deleted_at": deleted_at
                }),
                reason: "Version mismatch".to_string(),
            }));
        }
        let new_ver = ver.saturating_add(1);
        if op == "delete" {
            sqlx::query("UPDATE collections SET deleted_at = $1, updated_at = $1, version = $2 WHERE id = $3")
                .bind(now)
                .bind(new_ver)
                .bind(m.entity_id)
                .execute(&mut **tx)
                .await?;
            let rev = append_sync_log(
                tx,
                wid,
                "collection",
                m.entity_id,
                "delete",
                serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": new_ver }),
            )
            .await?;
            sqlx::query("UPDATE collections SET revision = $1 WHERE id = $2")
                .bind(rev)
                .bind(m.entity_id)
                .execute(&mut **tx)
                .await?;
            return Ok(MutationOutcome::Accepted(AcceptedMutation {
                entity_type: "collection".to_string(),
                entity_id: m.entity_id,
                version: new_ver,
                revision: rev,
            }));
        }

        let mut col: Collection = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid collection payload: {e}")))?;
        col.id = m.entity_id;
        col.workspace_id = wid;
        col.version = new_ver;
        col.updated_at = now;
        col.deleted_at = None;
        sqlx::query(
            "UPDATE collections SET parent_id = $1, name = $2, icon = $3, sort_order = $4, version = $5, updated_at = $6, deleted_at = NULL WHERE id = $7",
        )
        .bind(col.parent_id)
        .bind(&col.name)
        .bind(&col.icon)
        .bind(col.sort_order)
        .bind(col.version)
        .bind(col.updated_at)
        .bind(col.id)
        .execute(&mut **tx)
        .await?;
        let rev = append_sync_log(
            tx,
            wid,
            "collection",
            col.id,
            "upsert",
            serde_json::to_value(&col).unwrap_or_default(),
        )
        .await?;
        sqlx::query("UPDATE collections SET revision = $1 WHERE id = $2")
            .bind(rev)
            .bind(col.id)
            .execute(&mut **tx)
            .await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "collection".to_string(),
            entity_id: col.id,
            version: new_ver,
            revision: rev,
        }))
    } else if op == "upsert" {
        let mut col: Collection = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid collection payload: {e}")))?;
        col.id = m.entity_id;
        col.workspace_id = wid;
        col.version = 1;
        col.updated_at = now;
        col.deleted_at = None;
        sqlx::query(
            "INSERT INTO collections (id, workspace_id, parent_id, name, icon, sort_order, version, updated_at) VALUES ($1, $2, $3, $4, $5, $6, 1, $7)",
        )
        .bind(col.id)
        .bind(wid)
        .bind(col.parent_id)
        .bind(&col.name)
        .bind(&col.icon)
        .bind(col.sort_order)
        .bind(now)
        .execute(&mut **tx)
        .await?;
        let rev = append_sync_log(
            tx,
            wid,
            "collection",
            col.id,
            "upsert",
            serde_json::to_value(&col).unwrap_or_default(),
        )
        .await?;
        sqlx::query("UPDATE collections SET revision = $1 WHERE id = $2")
            .bind(rev)
            .bind(col.id)
            .execute(&mut **tx)
            .await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "collection".to_string(),
            entity_id: col.id,
            version: 1,
            revision: rev,
        }))
    } else {
        let rev = append_sync_log(
            tx,
            wid,
            "collection",
            m.entity_id,
            "delete",
            serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": m.base_version + 1 }),
        )
        .await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "collection".to_string(),
            entity_id: m.entity_id,
            version: m.base_version + 1,
            revision: rev,
        }))
    }
}

async fn apply_tag_mutation(
    tx: &mut Transaction<'_, Postgres>,
    wid: Uuid,
    m: &PushMutation,
    op: &str,
) -> ApiResult<MutationOutcome> {
    let existing = sqlx::query_as::<_, (i32, String, String, DateTime<Utc>, Option<DateTime<Utc>>)>(
        "SELECT version, name, color_hex, updated_at, deleted_at FROM tags WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(m.entity_id)
    .bind(wid)
    .fetch_optional(&mut **tx)
    .await?;

    let now = Utc::now();
    if let Some((ver, name, color_hex, updated_at, deleted_at)) = existing {
        if ver != m.base_version {
            return Ok(MutationOutcome::Conflict(SyncConflict {
                entity_type: "tag".to_string(),
                entity_id: m.entity_id,
                base_version: m.base_version,
                server_version: ver,
                server_payload: serde_json::json!({
                    "id": m.entity_id, "workspace_id": wid, "name": name,
                    "color_hex": color_hex, "version": ver,
                    "updated_at": updated_at, "deleted_at": deleted_at
                }),
                reason: "Version mismatch".to_string(),
            }));
        }
        let new_ver = ver.saturating_add(1);
        if op == "delete" {
            sqlx::query("UPDATE tags SET deleted_at = $1, updated_at = $1, version = $2 WHERE id = $3")
                .bind(now)
                .bind(new_ver)
                .bind(m.entity_id)
                .execute(&mut **tx)
                .await?;
            let rev = append_sync_log(
                tx,
                wid,
                "tag",
                m.entity_id,
                "delete",
                serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": new_ver }),
            )
            .await?;
            sqlx::query("UPDATE tags SET revision = $1 WHERE id = $2")
                .bind(rev)
                .bind(m.entity_id)
                .execute(&mut **tx)
                .await?;
            return Ok(MutationOutcome::Accepted(AcceptedMutation {
                entity_type: "tag".to_string(),
                entity_id: m.entity_id,
                version: new_ver,
                revision: rev,
            }));
        }

        let mut tag: Tag = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid tag payload: {e}")))?;
        tag.id = m.entity_id;
        tag.workspace_id = wid;
        tag.version = new_ver;
        tag.updated_at = now;
        tag.deleted_at = None;
        sqlx::query("UPDATE tags SET name = $1, color_hex = $2, version = $3, updated_at = $4, deleted_at = NULL WHERE id = $5")
            .bind(&tag.name)
            .bind(&tag.color_hex)
            .bind(tag.version)
            .bind(now)
            .bind(tag.id)
            .execute(&mut **tx)
            .await?;
        let rev = append_sync_log(tx, wid, "tag", tag.id, "upsert", serde_json::to_value(&tag).unwrap_or_default()).await?;
        sqlx::query("UPDATE tags SET revision = $1 WHERE id = $2")
            .bind(rev)
            .bind(tag.id)
            .execute(&mut **tx)
            .await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "tag".to_string(),
            entity_id: tag.id,
            version: new_ver,
            revision: rev,
        }))
    } else if op == "upsert" {
        let mut tag: Tag = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid tag payload: {e}")))?;
        tag.id = m.entity_id;
        tag.workspace_id = wid;
        tag.version = 1;
        tag.updated_at = now;
        tag.deleted_at = None;
        sqlx::query("INSERT INTO tags (id, workspace_id, name, color_hex, version, updated_at) VALUES ($1, $2, $3, $4, 1, $5)")
            .bind(tag.id)
            .bind(wid)
            .bind(&tag.name)
            .bind(&tag.color_hex)
            .bind(now)
            .execute(&mut **tx)
            .await?;
        let rev = append_sync_log(tx, wid, "tag", tag.id, "upsert", serde_json::to_value(&tag).unwrap_or_default()).await?;
        sqlx::query("UPDATE tags SET revision = $1 WHERE id = $2")
            .bind(rev)
            .bind(tag.id)
            .execute(&mut **tx)
            .await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "tag".to_string(),
            entity_id: tag.id,
            version: 1,
            revision: rev,
        }))
    } else {
        let rev = append_sync_log(tx, wid, "tag", m.entity_id, "delete", serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": m.base_version + 1 })).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "tag".to_string(),
            entity_id: m.entity_id,
            version: m.base_version + 1,
            revision: rev,
        }))
    }
}

async fn apply_note_mutation(
    tx: &mut Transaction<'_, Postgres>,
    wid: Uuid,
    user_id: Uuid,
    m: &PushMutation,
    op: &str,
) -> ApiResult<MutationOutcome> {
    let existing = sqlx::query_as::<_, (i32, Option<Uuid>, String, String, DateTime<Utc>, Option<DateTime<Utc>>)>(
        "SELECT version, item_id, title, content_md, updated_at, deleted_at FROM notes WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(m.entity_id)
    .bind(wid)
    .fetch_optional(&mut **tx)
    .await?;

    let now = Utc::now();
    if let Some((ver, item_id, title, content_md, updated_at, deleted_at)) = existing {
        if ver != m.base_version {
            return Ok(MutationOutcome::Conflict(SyncConflict {
                entity_type: "note".to_string(),
                entity_id: m.entity_id,
                base_version: m.base_version,
                server_version: ver,
                server_payload: serde_json::json!({
                    "id": m.entity_id, "workspace_id": wid, "item_id": item_id,
                    "title": title, "content_md": content_md, "version": ver,
                    "updated_at": updated_at, "deleted_at": deleted_at
                }),
                reason: "Version mismatch".to_string(),
            }));
        }
        let new_ver = ver.saturating_add(1);
        if op == "delete" {
            sqlx::query("UPDATE notes SET deleted_at = $1, updated_at = $1, version = $2 WHERE id = $3")
                .bind(now)
                .bind(new_ver)
                .bind(m.entity_id)
                .execute(&mut **tx)
                .await?;
            let rev = append_sync_log(tx, wid, "note", m.entity_id, "delete", serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": new_ver })).await?;
            sqlx::query("UPDATE notes SET revision = $1 WHERE id = $2").bind(rev).bind(m.entity_id).execute(&mut **tx).await?;
            return Ok(MutationOutcome::Accepted(AcceptedMutation {
                entity_type: "note".to_string(),
                entity_id: m.entity_id,
                version: new_ver,
                revision: rev,
            }));
        }

        let mut note: Note = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid note payload: {e}")))?;
        note.id = m.entity_id;
        note.workspace_id = wid;
        note.version = new_ver;
        note.updated_at = now;
        note.deleted_at = None;
        sqlx::query("UPDATE notes SET item_id = $1, title = $2, content_md = $3, version = $4, updated_at = $5, deleted_at = NULL WHERE id = $6")
            .bind(note.item_id)
            .bind(&note.title)
            .bind(&note.content_md)
            .bind(note.version)
            .bind(now)
            .bind(note.id)
            .execute(&mut **tx)
            .await?;
        let rev = append_sync_log(tx, wid, "note", note.id, "upsert", serde_json::to_value(&note).unwrap_or_default()).await?;
        sqlx::query("UPDATE notes SET revision = $1 WHERE id = $2").bind(rev).bind(note.id).execute(&mut **tx).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "note".to_string(),
            entity_id: note.id,
            version: new_ver,
            revision: rev,
        }))
    } else if op == "upsert" {
        let mut note: Note = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid note payload: {e}")))?;
        note.id = m.entity_id;
        note.workspace_id = wid;
        note.created_by = Some(user_id);
        note.version = 1;
        note.updated_at = now;
        note.deleted_at = None;
        sqlx::query("INSERT INTO notes (id, workspace_id, item_id, title, content_md, version, created_by, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, 1, $6, $7, $7)")
            .bind(note.id)
            .bind(wid)
            .bind(note.item_id)
            .bind(&note.title)
            .bind(&note.content_md)
            .bind(user_id)
            .bind(now)
            .execute(&mut **tx)
            .await?;
        let rev = append_sync_log(tx, wid, "note", note.id, "upsert", serde_json::to_value(&note).unwrap_or_default()).await?;
        sqlx::query("UPDATE notes SET revision = $1 WHERE id = $2").bind(rev).bind(note.id).execute(&mut **tx).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "note".to_string(),
            entity_id: note.id,
            version: 1,
            revision: rev,
        }))
    } else {
        let rev = append_sync_log(tx, wid, "note", m.entity_id, "delete", serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": m.base_version + 1 })).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "note".to_string(),
            entity_id: m.entity_id,
            version: m.base_version + 1,
            revision: rev,
        }))
    }
}

async fn apply_attachment_mutation(
    tx: &mut Transaction<'_, Postgres>,
    wid: Uuid,
    m: &PushMutation,
    op: &str,
) -> ApiResult<MutationOutcome> {
    let existing = sqlx::query_as::<_, (i32, Uuid, String, String, DateTime<Utc>, Option<DateTime<Utc>>)>(
        "SELECT version, item_id, file_name, sha256_hash, updated_at, deleted_at FROM attachments WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(m.entity_id)
    .bind(wid)
    .fetch_optional(&mut **tx)
    .await?;

    let now = Utc::now();
    if let Some((ver, item_id, file_name, sha256_hash, updated_at, deleted_at)) = existing {
        if ver != m.base_version {
            return Ok(MutationOutcome::Conflict(SyncConflict {
                entity_type: "attachment".to_string(),
                entity_id: m.entity_id,
                base_version: m.base_version,
                server_version: ver,
                server_payload: serde_json::json!({
                    "id": m.entity_id, "workspace_id": wid, "item_id": item_id,
                    "file_name": file_name, "sha256_hash": sha256_hash,
                    "version": ver, "updated_at": updated_at, "deleted_at": deleted_at
                }),
                reason: "Version mismatch".to_string(),
            }));
        }
        let new_ver = ver.saturating_add(1);
        if op == "delete" {
            sqlx::query("UPDATE attachments SET deleted_at = $1, updated_at = $1, version = $2 WHERE id = $3")
                .bind(now)
                .bind(new_ver)
                .bind(m.entity_id)
                .execute(&mut **tx)
                .await?;
            let rev = append_sync_log(tx, wid, "attachment", m.entity_id, "delete", serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": new_ver })).await?;
            sqlx::query("UPDATE attachments SET revision = $1 WHERE id = $2").bind(rev).bind(m.entity_id).execute(&mut **tx).await?;
            return Ok(MutationOutcome::Accepted(AcceptedMutation {
                entity_type: "attachment".to_string(),
                entity_id: m.entity_id,
                version: new_ver,
                revision: rev,
            }));
        }

        let mut att: Attachment = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid attachment payload: {e}")))?;
        att.id = m.entity_id;
        att.workspace_id = wid;
        att.version = new_ver;
        att.updated_at = now;
        att.deleted_at = None;
        sqlx::query("UPDATE attachments SET file_name = $1, extracted_text = $2, page_count = $3, version = $4, updated_at = $5, deleted_at = NULL WHERE id = $6")
            .bind(&att.file_name)
            .bind(&att.extracted_text)
            .bind(att.page_count)
            .bind(att.version)
            .bind(now)
            .bind(att.id)
            .execute(&mut **tx)
            .await?;
        let rev = append_sync_log(tx, wid, "attachment", att.id, "upsert", serde_json::to_value(&att).unwrap_or_default()).await?;
        sqlx::query("UPDATE attachments SET revision = $1 WHERE id = $2").bind(rev).bind(att.id).execute(&mut **tx).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "attachment".to_string(),
            entity_id: att.id,
            version: new_ver,
            revision: rev,
        }))
    } else if op == "upsert" {
        let mut att: Attachment = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid attachment payload: {e}")))?;
        att.id = m.entity_id;
        att.workspace_id = wid;
        att.version = 1;
        att.updated_at = now;
        att.deleted_at = None;
        sqlx::query("INSERT INTO attachments (id, workspace_id, item_id, file_name, mime_type, file_size, sha256_hash, storage_key, extracted_text, page_count, version, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 1, $11, $11)")
            .bind(att.id)
            .bind(wid)
            .bind(att.item_id)
            .bind(&att.file_name)
            .bind(&att.mime_type)
            .bind(att.file_size)
            .bind(&att.sha256_hash)
            .bind(&att.storage_key)
            .bind(&att.extracted_text)
            .bind(att.page_count)
            .bind(now)
            .execute(&mut **tx)
            .await?;
        let rev = append_sync_log(tx, wid, "attachment", att.id, "upsert", serde_json::to_value(&att).unwrap_or_default()).await?;
        sqlx::query("UPDATE attachments SET revision = $1 WHERE id = $2").bind(rev).bind(att.id).execute(&mut **tx).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "attachment".to_string(),
            entity_id: att.id,
            version: 1,
            revision: rev,
        }))
    } else {
        let rev = append_sync_log(tx, wid, "attachment", m.entity_id, "delete", serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": m.base_version + 1 })).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "attachment".to_string(),
            entity_id: m.entity_id,
            version: m.base_version + 1,
            revision: rev,
        }))
    }
}

async fn apply_annotation_mutation(
    tx: &mut Transaction<'_, Postgres>,
    wid: Uuid,
    user_id: Uuid,
    m: &PushMutation,
    op: &str,
) -> ApiResult<MutationOutcome> {
    let existing = sqlx::query_as::<_, (i32, Uuid, i32, Option<String>, DateTime<Utc>, Option<DateTime<Utc>>)>(
        "SELECT version, attachment_id, page_number, comment, updated_at, deleted_at FROM annotations WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
    )
    .bind(m.entity_id)
    .bind(wid)
    .fetch_optional(&mut **tx)
    .await?;

    let now = Utc::now();
    if let Some((ver, attachment_id, page_number, comment, updated_at, deleted_at)) = existing {
        if ver != m.base_version {
            return Ok(MutationOutcome::Conflict(SyncConflict {
                entity_type: "annotation".to_string(),
                entity_id: m.entity_id,
                base_version: m.base_version,
                server_version: ver,
                server_payload: serde_json::json!({
                    "id": m.entity_id, "workspace_id": wid, "attachment_id": attachment_id,
                    "page_number": page_number, "comment": comment, "version": ver,
                    "updated_at": updated_at, "deleted_at": deleted_at
                }),
                reason: "Version mismatch".to_string(),
            }));
        }
        let new_ver = ver.saturating_add(1);
        if op == "delete" {
            sqlx::query("UPDATE annotations SET deleted_at = $1, updated_at = $1, version = $2 WHERE id = $3")
                .bind(now)
                .bind(new_ver)
                .bind(m.entity_id)
                .execute(&mut **tx)
                .await?;
            let rev = append_sync_log(tx, wid, "annotation", m.entity_id, "delete", serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": new_ver })).await?;
            sqlx::query("UPDATE annotations SET revision = $1 WHERE id = $2").bind(rev).bind(m.entity_id).execute(&mut **tx).await?;
            return Ok(MutationOutcome::Accepted(AcceptedMutation {
                entity_type: "annotation".to_string(),
                entity_id: m.entity_id,
                version: new_ver,
                revision: rev,
            }));
        }

        let mut ann: Annotation = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid annotation payload: {e}")))?;
        ann.id = m.entity_id;
        ann.workspace_id = wid;
        ann.version = new_ver;
        ann.updated_at = now;
        ann.deleted_at = None;
        sqlx::query("UPDATE annotations SET color_hex = $1, position_json = $2, selected_text = $3, comment = $4, version = $5, updated_at = $6, deleted_at = NULL WHERE id = $7")
            .bind(&ann.color_hex)
            .bind(&ann.position_json)
            .bind(&ann.selected_text)
            .bind(&ann.comment)
            .bind(ann.version)
            .bind(now)
            .bind(ann.id)
            .execute(&mut **tx)
            .await?;
        let rev = append_sync_log(tx, wid, "annotation", ann.id, "upsert", serde_json::to_value(&ann).unwrap_or_default()).await?;
        sqlx::query("UPDATE annotations SET revision = $1 WHERE id = $2").bind(rev).bind(ann.id).execute(&mut **tx).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "annotation".to_string(),
            entity_id: ann.id,
            version: new_ver,
            revision: rev,
        }))
    } else if op == "upsert" {
        let mut ann: Annotation = serde_json::from_value(m.payload_json.clone())
            .map_err(|e| ApiError::bad_request(format!("Invalid annotation payload: {e}")))?;
        ann.id = m.entity_id;
        ann.workspace_id = wid;
        ann.created_by = Some(user_id);
        ann.version = 1;
        ann.updated_at = now;
        ann.deleted_at = None;
        sqlx::query("INSERT INTO annotations (id, workspace_id, attachment_id, annotation_type, page_number, color_hex, position_json, selected_text, comment, created_by, version, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 1, $11, $11)")
            .bind(ann.id)
            .bind(wid)
            .bind(ann.attachment_id)
            .bind(annotation_type_str(ann.annotation_type))
            .bind(ann.page_number)
            .bind(&ann.color_hex)
            .bind(&ann.position_json)
            .bind(&ann.selected_text)
            .bind(&ann.comment)
            .bind(user_id)
            .bind(now)
            .execute(&mut **tx)
            .await?;
        let rev = append_sync_log(tx, wid, "annotation", ann.id, "upsert", serde_json::to_value(&ann).unwrap_or_default()).await?;
        sqlx::query("UPDATE annotations SET revision = $1 WHERE id = $2").bind(rev).bind(ann.id).execute(&mut **tx).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "annotation".to_string(),
            entity_id: ann.id,
            version: 1,
            revision: rev,
        }))
    } else {
        let rev = append_sync_log(tx, wid, "annotation", m.entity_id, "delete", serde_json::json!({ "id": m.entity_id, "deleted_at": now, "version": m.base_version + 1 })).await?;
        Ok(MutationOutcome::Accepted(AcceptedMutation {
            entity_type: "annotation".to_string(),
            entity_id: m.entity_id,
            version: m.base_version + 1,
            revision: rev,
        }))
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/workspaces/{wid}/sync/pull", get(pull_changes))
        .route("/workspaces/{wid}/sync/push", post(push_mutations))
}
