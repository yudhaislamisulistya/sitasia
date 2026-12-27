use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sitasia_core::models::{Collection, WorkspaceRole};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{require_workspace_role, AuthUser};
use crate::routes::sync::append_sync_log;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct CreateCollectionRequest {
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub icon: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCollectionRequest {
    pub name: Option<String>,
    pub parent_id: Option<Option<Uuid>>,
    pub icon: Option<Option<String>>,
    pub sort_order: Option<i32>,
}

#[derive(sqlx::FromRow)]
struct CollectionRow {
    id: Uuid,
    workspace_id: Uuid,
    parent_id: Option<Uuid>,
    name: String,
    icon: Option<String>,
    sort_order: i32,
    version: i32,
    revision: Option<i64>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<CollectionRow> for Collection {
    fn from(r: CollectionRow) -> Self {
        Self {
            id: r.id,
            workspace_id: r.workspace_id,
            parent_id: r.parent_id,
            name: r.name,
            icon: r.icon,
            sort_order: r.sort_order,
            version: r.version,
            revision: r.revision,
            updated_at: r.updated_at,
            deleted_at: r.deleted_at,
        }
    }
}

async fn list_collections(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
) -> ApiResult<Json<Vec<Collection>>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let rows = sqlx::query_as::<_, CollectionRow>(
        r#"
        SELECT id, workspace_id, parent_id, name, icon, sort_order, version, revision, updated_at, deleted_at
        FROM collections
        WHERE workspace_id = $1 AND deleted_at IS NULL
        ORDER BY sort_order ASC, name ASC
        "#,
    )
    .bind(wid)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

async fn create_collection(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<CreateCollectionRequest>,
) -> ApiResult<(StatusCode, Json<Collection>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let name = req.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("Collection name cannot be empty"));
    }

    let id = Uuid::now_v7();
    let now = Utc::now();
    let sort_order = req.sort_order.unwrap_or(0);

    let mut tx = state.pool.begin().await?;
    let mut collection = Collection {
        id,
        workspace_id: wid,
        parent_id: req.parent_id,
        name: name.to_string(),
        icon: req.icon,
        sort_order,
        version: 1,
        revision: None,
        updated_at: now,
        deleted_at: None,
    };

    sqlx::query(
        r#"
        INSERT INTO collections (id, workspace_id, parent_id, name, icon, sort_order, version, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, 1, $7)
        "#,
    )
    .bind(collection.id)
    .bind(collection.workspace_id)
    .bind(collection.parent_id)
    .bind(&collection.name)
    .bind(&collection.icon)
    .bind(collection.sort_order)
    .bind(collection.updated_at)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "collection",
        collection.id,
        "upsert",
        serde_json::to_value(&collection).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE collections SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(collection.id)
        .execute(&mut *tx)
        .await?;
    collection.revision = Some(rev);

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(collection)))
}

async fn update_collection(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, cid)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateCollectionRequest>,
) -> ApiResult<Json<Collection>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, CollectionRow>(
        r#"
        SELECT id, workspace_id, parent_id, name, icon, sort_order, version, revision, updated_at, deleted_at
        FROM collections
        WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL
        FOR UPDATE
        "#,
    )
    .bind(cid)
    .bind(wid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Collection not found"))?;

    let mut col: Collection = row.into();
    if let Some(name) = req.name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(ApiError::bad_request("Collection name cannot be empty"));
        }
        col.name = trimmed.to_string();
    }
    if let Some(parent_id) = req.parent_id {
        if parent_id == Some(cid) {
            return Err(ApiError::bad_request("Collection cannot be its own parent"));
        }
        col.parent_id = parent_id;
    }
    if let Some(icon) = req.icon {
        col.icon = icon;
    }
    if let Some(sort_order) = req.sort_order {
        col.sort_order = sort_order;
    }
    col.version = col.version.saturating_add(1);
    col.updated_at = Utc::now();

    sqlx::query(
        r#"
        UPDATE collections
        SET parent_id = $1, name = $2, icon = $3, sort_order = $4, version = $5, updated_at = $6
        WHERE id = $7 AND workspace_id = $8
        "#,
    )
    .bind(col.parent_id)
    .bind(&col.name)
    .bind(&col.icon)
    .bind(col.sort_order)
    .bind(col.version)
    .bind(col.updated_at)
    .bind(cid)
    .bind(wid)
    .execute(&mut *tx)
    .await?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "collection",
        cid,
        "upsert",
        serde_json::to_value(&col).unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE collections SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(cid)
        .execute(&mut *tx)
        .await?;
    col.revision = Some(rev);

    tx.commit().await?;
    Ok(Json(col))
}

async fn delete_collection(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, cid)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let now = Utc::now();
    let mut tx = state.pool.begin().await?;
    let version = sqlx::query_scalar::<_, i32>(
        r#"
        UPDATE collections
        SET deleted_at = $1, updated_at = $1, version = version + 1
        WHERE id = $2 AND workspace_id = $3 AND deleted_at IS NULL
        RETURNING version
        "#,
    )
    .bind(now)
    .bind(cid)
    .bind(wid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Collection not found"))?;

    let rev = append_sync_log(
        &mut tx,
        wid,
        "collection",
        cid,
        "delete",
        serde_json::json!({ "id": cid, "deleted_at": now, "version": version }),
    )
    .await?;
    sqlx::query("UPDATE collections SET revision = $1 WHERE id = $2")
        .bind(rev)
        .bind(cid)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_item_to_collection(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, cid, item_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    let exists_col = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM collections WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL)",
    )
    .bind(cid)
    .bind(wid)
    .fetch_one(&state.pool)
    .await?;
    if !exists_col {
        return Err(ApiError::not_found("Collection not found"));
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
        INSERT INTO item_collections (item_id, collection_id, added_at)
        VALUES ($1, $2, NOW())
        ON CONFLICT (item_id, collection_id) DO NOTHING
        "#,
    )
    .bind(item_id)
    .bind(cid)
    .execute(&state.pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

async fn remove_item_from_collection(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, cid, item_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Editor).await?;

    sqlx::query(
        r#"
        DELETE FROM item_collections ic
        USING collections c
        WHERE ic.collection_id = c.id
          AND c.workspace_id = $1
          AND ic.collection_id = $2
          AND ic.item_id = $3
        "#,
    )
    .bind(wid)
    .bind(cid)
    .bind(item_id)
    .execute(&state.pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/workspaces/{wid}/collections",
            get(list_collections).post(create_collection),
        )
        .route(
            "/workspaces/{wid}/collections/{cid}",
            patch(update_collection).delete(delete_collection),
        )
        .route(
            "/workspaces/{wid}/collections/{cid}/items/{item_id}",
            post(add_item_to_collection).delete(remove_item_from_collection),
        )
}
