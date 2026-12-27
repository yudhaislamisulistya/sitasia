use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap};
use chrono::Utc;
use sha2::{Digest, Sha256};
use sitasia_core::models::WorkspaceRole;
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::{verify_jwt, TokenKind};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// Authenticated user resolved from Bearer JWT or `sit_*` API key.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub display_name: String,
}

fn sha256_hex(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    hex::encode(hasher.finalize())
}

fn extract_token(headers: &HeaderMap) -> Option<String> {
    if let Some(auth_val) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(token) = auth_val
            .strip_prefix("Bearer ")
            .or_else(|| auth_val.strip_prefix("bearer "))
        {
            let trimmed = token.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }

    if let Some(api_key) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        let trimmed = api_key.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    None
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = extract_token(&parts.headers)
            .ok_or_else(|| ApiError::unauthorized("Missing authentication token"))?;

        if token.starts_with("sit_") {
            let key_hash = sha256_hex(&token);
            let row = sqlx::query_as::<_, (Uuid, String, String, String, Uuid)>(
                r#"
                SELECT u.id, u.email, u.username, u.display_name, k.id
                FROM api_keys k
                INNER JOIN users u ON u.id = k.user_id
                WHERE k.key_hash = $1
                  AND (k.expires_at IS NULL OR k.expires_at > $2)
                "#,
            )
            .bind(&key_hash)
            .bind(Utc::now())
            .fetch_optional(&state.pool)
            .await?;

            let Some((id, email, username, display_name, key_id)) = row else {
                return Err(ApiError::unauthorized("Invalid or expired API key"));
            };

            let _ = sqlx::query("UPDATE api_keys SET last_used_at = NOW() WHERE id = $1")
                .bind(key_id)
                .execute(&state.pool)
                .await;

            return Ok(Self {
                id,
                email,
                username,
                display_name,
            });
        }

        let claims = verify_jwt(&state.config.jwt_secret, &token, TokenKind::Access)?;
        let user_id = Uuid::parse_str(&claims.sub)
            .map_err(|_| ApiError::unauthorized("Invalid token subject"))?;

        let row = sqlx::query_as::<_, (Uuid, String, String, String)>(
            "SELECT id, email, username, display_name FROM users WHERE id = $1",
        )
        .bind(user_id)
        .fetch_optional(&state.pool)
        .await?;

        let Some((id, email, username, display_name)) = row else {
            return Err(ApiError::unauthorized("User account no longer exists"));
        };

        Ok(Self {
            id,
            email,
            username,
            display_name,
        })
    }
}

fn role_rank(role: WorkspaceRole) -> u8 {
    match role {
        WorkspaceRole::Viewer => 1,
        WorkspaceRole::Editor => 2,
        WorkspaceRole::Owner => 3,
    }
}

pub fn parse_workspace_role(raw: &str) -> ApiResult<WorkspaceRole> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "owner" => Ok(WorkspaceRole::Owner),
        "editor" => Ok(WorkspaceRole::Editor),
        "viewer" => Ok(WorkspaceRole::Viewer),
        other => Err(ApiError::bad_request(format!(
            "Invalid workspace role '{other}' (expected owner, editor, or viewer)"
        ))),
    }
}

pub fn workspace_role_str(role: WorkspaceRole) -> &'static str {
    match role {
        WorkspaceRole::Owner => "owner",
        WorkspaceRole::Editor => "editor",
        WorkspaceRole::Viewer => "viewer",
    }
}

/// Verify that `user_id` is a member of `workspace_id` with at least `min_role`.
pub async fn require_workspace_role(
    pool: &PgPool,
    workspace_id: Uuid,
    user_id: Uuid,
    min_role: WorkspaceRole,
) -> ApiResult<WorkspaceRole> {
    let row = sqlx::query_scalar::<_, String>(
        "SELECT role FROM workspace_members WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(workspace_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    let Some(raw_role) = row else {
        return Err(ApiError::forbidden("You do not have access to this workspace"));
    };
    let actual = parse_workspace_role(&raw_role)?;
    if role_rank(actual) < role_rank(min_role) {
        return Err(ApiError::forbidden(format!(
            "Insufficient permissions: requires '{}' role",
            workspace_role_str(min_role)
        )));
    }
    Ok(actual)
}

/// Thread-safe sliding 60-second window rate limiter keyed by client IP/identifier.
#[derive(Debug)]
pub struct RateLimiter {
    max_requests: usize,
    window: Duration,
    buckets: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn new(max_requests_per_min: usize) -> Self {
        Self {
            max_requests: max_requests_per_min.max(1),
            window: Duration::from_secs(60),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn check(&self, key: &str) -> ApiResult<()> {
        let now = Instant::now();
        let mut guard = self
            .buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        // Prevent unbounded memory growth under rotating IP floods.
        if guard.len() > 4096 {
            let window = self.window;
            guard.retain(|_, deque| {
                while let Some(&front) = deque.front() {
                    if now.duration_since(front) >= window {
                        deque.pop_front();
                    } else {
                        break;
                    }
                }
                !deque.is_empty()
            });
        }

        let bucket = guard.entry(key.to_string()).or_default();
        while let Some(&front) = bucket.front() {
            if now.duration_since(front) >= self.window {
                bucket.pop_front();
            } else {
                break;
            }
        }

        if bucket.len() >= self.max_requests {
            let retry_after = bucket
                .front()
                .map(|&oldest| {
                    self.window
                        .saturating_sub(now.duration_since(oldest))
                        .as_secs()
                        .max(1)
                })
                .unwrap_or(60);
            return Err(ApiError::TooManyRequests(retry_after));
        }

        bucket.push_back(now);
        Ok(())
    }
}

/// Best-effort client IP extractor for rate limiting auth routes.
/// Only trusts `X-Forwarded-For` when `TRUST_PROXY_HEADERS=true`.
#[derive(Debug, Clone)]
pub struct ClientIp(pub String);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if state.config.trust_proxy_headers {
            if let Some(forwarded) = parts
                .headers
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.split(',').next())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Ok(Self(forwarded.to_string()));
            }
        }
        if let Some(ConnectInfo(addr)) = parts.extensions.get::<ConnectInfo<SocketAddr>>() {
            return Ok(Self(addr.ip().to_string()));
        }
        Ok(Self("local".to_string()))
    }
}
