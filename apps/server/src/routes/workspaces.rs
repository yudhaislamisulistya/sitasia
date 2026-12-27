use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sitasia_core::models::{WorkspaceRole, WorkspaceType};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{
    parse_workspace_role, require_workspace_role, workspace_role_str, AuthUser,
};
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct WorkspaceResponse {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    #[serde(rename = "type")]
    pub workspace_type: WorkspaceType,
    pub owner_id: Uuid,
    pub role: WorkspaceRole,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateWorkspaceRequest {
    pub name: String,
    pub slug: Option<String>,
    #[serde(rename = "type")]
    pub workspace_type: Option<WorkspaceType>,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceMemberResponse {
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub email: String,
    pub username: String,
    pub display_name: String,
    pub role: WorkspaceRole,
    pub joined_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct AddMemberRequest {
    pub email: String,
    pub role: WorkspaceRole,
}

fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "workspace".to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_ws_type(raw: &str) -> WorkspaceType {
    if raw.eq_ignore_ascii_case("group") {
        WorkspaceType::Group
    } else {
        WorkspaceType::Personal
    }
}

async fn list_workspaces(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<WorkspaceResponse>>> {
    let rows = sqlx::query_as::<
        _,
        (Uuid, String, String, String, Uuid, String, DateTime<Utc>),
    >(
        r#"
        SELECT w.id, w.name, w.slug, w.type, w.owner_id, m.role, w.created_at
        FROM workspaces w
        INNER JOIN workspace_members m ON m.workspace_id = w.id
        WHERE m.user_id = $1
        ORDER BY w.created_at ASC
        "#,
    )
    .bind(auth.id)
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(WorkspaceResponse {
            id: r.0,
            name: r.1,
            slug: r.2,
            workspace_type: parse_ws_type(&r.3),
            owner_id: r.4,
            role: parse_workspace_role(&r.5)?,
            created_at: r.6,
        });
    }
    Ok(Json(out))
}

async fn create_workspace(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateWorkspaceRequest>,
) -> ApiResult<(StatusCode, Json<WorkspaceResponse>)> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("Workspace name cannot be empty"));
    }

    let id = Uuid::now_v7();
    let ws_type = req.workspace_type.unwrap_or(WorkspaceType::Group);
    let ws_type_str = match ws_type {
        WorkspaceType::Personal => "personal",
        WorkspaceType::Group => "group",
    };
    let slug = req
        .slug
        .as_deref()
        .map(slugify)
        .unwrap_or_else(|| format!("{}-{}", slugify(name), &id.simple().to_string()[..8]));
    let now = Utc::now();

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "INSERT INTO workspaces (id, name, slug, type, owner_id, created_at) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(name)
    .bind(&slug)
    .bind(ws_type_str)
    .bind(auth.id)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO workspace_members (workspace_id, user_id, role, joined_at) VALUES ($1, $2, 'owner', $3)",
    )
    .bind(id)
    .bind(auth.id)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(WorkspaceResponse {
            id,
            name: name.to_string(),
            slug,
            workspace_type: ws_type,
            owner_id: auth.id,
            role: WorkspaceRole::Owner,
            created_at: now,
        }),
    ))
}

async fn list_members(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
) -> ApiResult<Json<Vec<WorkspaceMemberResponse>>> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Viewer).await?;

    let rows = sqlx::query_as::<
        _,
        (Uuid, Uuid, String, String, String, String, DateTime<Utc>),
    >(
        r#"
        SELECT m.workspace_id, u.id, u.email, u.username, u.display_name, m.role, m.joined_at
        FROM workspace_members m
        INNER JOIN users u ON u.id = m.user_id
        WHERE m.workspace_id = $1
        ORDER BY m.joined_at ASC
        "#,
    )
    .bind(wid)
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(WorkspaceMemberResponse {
            workspace_id: r.0,
            user_id: r.1,
            email: r.2,
            username: r.3,
            display_name: r.4,
            role: parse_workspace_role(&r.5)?,
            joined_at: r.6,
        });
    }
    Ok(Json(out))
}

async fn add_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
    Json(req): Json<AddMemberRequest>,
) -> ApiResult<(StatusCode, Json<WorkspaceMemberResponse>)> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Owner).await?;

    let email = req.email.trim().to_ascii_lowercase();
    let user = sqlx::query_as::<_, (Uuid, String, String, String)>(
        "SELECT id, email, username, display_name FROM users WHERE LOWER(email) = $1",
    )
    .bind(&email)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found(format!("User with email '{email}' not found")))?;

    let now = Utc::now();
    sqlx::query(
        r#"
        INSERT INTO workspace_members (workspace_id, user_id, role, joined_at)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (workspace_id, user_id)
        DO UPDATE SET role = EXCLUDED.role
        "#,
    )
    .bind(wid)
    .bind(user.0)
    .bind(workspace_role_str(req.role))
    .bind(now)
    .execute(&state.pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(WorkspaceMemberResponse {
            workspace_id: wid,
            user_id: user.0,
            email: user.1,
            username: user.2,
            display_name: user.3,
            role: req.role,
            joined_at: now,
        }),
    ))
}

async fn remove_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((wid, uid)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Owner).await?;

    let owner_id = sqlx::query_scalar::<_, Uuid>("SELECT owner_id FROM workspaces WHERE id = $1")
        .bind(wid)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Workspace not found"))?;

    if owner_id == uid {
        return Err(ApiError::bad_request("Cannot remove the workspace owner"));
    }

    let res = sqlx::query("DELETE FROM workspace_members WHERE workspace_id = $1 AND user_id = $2")
        .bind(wid)
        .bind(uid)
        .execute(&state.pool)
        .await?;

    if res.rows_affected() == 0 {
        return Err(ApiError::not_found("Workspace member not found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_workspace(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wid): Path<Uuid>,
) -> ApiResult<StatusCode> {
    require_workspace_role(&state.pool, wid, auth.id, WorkspaceRole::Owner).await?;

    let ws_type = sqlx::query_scalar::<_, String>("SELECT type FROM workspaces WHERE id = $1")
        .bind(wid)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Workspace not found"))?;

    if !ws_type.eq_ignore_ascii_case("group") {
        return Err(ApiError::bad_request("Personal workspace cannot be deleted"));
    }

    sqlx::query("DELETE FROM workspaces WHERE id = $1")
        .bind(wid)
        .execute(&state.pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/workspaces", get(list_workspaces).post(create_workspace))
        .route("/workspaces/{wid}", delete(delete_workspace))
        .route("/workspaces/{wid}/members", get(list_members).post(add_member))
        .route(
            "/workspaces/{wid}/members/{uid}",
            delete(remove_member),
        )
}
