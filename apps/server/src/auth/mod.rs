use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sitasia_core::models::{User, Workspace, WorkspaceType};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::middleware::{AuthUser, ClientIp};
use crate::state::AppState;

const ACCESS_TTL_MINUTES: i64 = 15;
const REFRESH_TTL_DAYS: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenKind {
    Access,
    Refresh,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: String,
    pub email: String,
    pub kind: TokenKind,
    pub jti: String,
    pub iat: i64,
    pub exp: i64,
}

/// Hash a plaintext password using Argon2id with a CSPRNG salt.
pub fn hash_password(password: &str) -> ApiResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| ApiError::internal(format!("Failed to hash password: {e}")))
}

/// Verify a plaintext password against a stored Argon2 PHC string.
pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

fn sha256_hex(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

/// Encode a signed HS256 JWT token.
pub fn sign_jwt(
    secret: &str,
    user_id: Uuid,
    email: &str,
    kind: TokenKind,
    ttl: Duration,
) -> ApiResult<(String, DateTime<Utc>)> {
    let now = Utc::now();
    let expires_at = now + ttl;
    let claims = JwtClaims {
        sub: user_id.to_string(),
        email: email.to_string(),
        kind,
        jti: Uuid::now_v7().to_string(),
        iat: now.timestamp(),
        exp: expires_at.timestamp(),
    };
    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| ApiError::internal(format!("Failed to sign JWT: {e}")))?;
    Ok((token, expires_at))
}

/// Verify an HS256 JWT and validate its expected token kind (`Access` or `Refresh`).
pub fn verify_jwt(secret: &str, token: &str, expected_kind: TokenKind) -> ApiResult<JwtClaims> {
    let data = decode::<JwtClaims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| ApiError::unauthorized("Invalid or expired token"))?;

    if data.claims.kind != expected_kind {
        return Err(ApiError::unauthorized("Unexpected token type"));
    }

    Ok(data.claims)
}

pub struct TokenPair {
    pub access_token: String,
    pub refresh_token: String,
}

async fn issue_token_pair(state: &AppState, user_id: Uuid, email: &str) -> ApiResult<TokenPair> {
    let (access_token, _) = sign_jwt(
        &state.config.jwt_secret,
        user_id,
        email,
        TokenKind::Access,
        Duration::minutes(ACCESS_TTL_MINUTES),
    )?;
    let (refresh_token, refresh_exp) = sign_jwt(
        &state.config.jwt_secret,
        user_id,
        email,
        TokenKind::Refresh,
        Duration::days(REFRESH_TTL_DAYS),
    )?;

    let token_hash = sha256_hex(&refresh_token);
    sqlx::query(
        "INSERT INTO refresh_tokens (id, user_id, token_hash, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(token_hash)
    .bind(refresh_exp)
    .execute(&state.pool)
    .await?;

    Ok(TokenPair {
        access_token,
        refresh_token,
    })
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
        "user".to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub username: String,
    pub password: String,
    pub display_name: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AuthResponse {
    pub user: User,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<Workspace>,
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
}

async fn register(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<RegisterRequest>,
) -> ApiResult<(StatusCode, Json<AuthResponse>)> {
    state.auth_rate_limiter.check(&ip)?;

    if !state.config.allow_registration {
        return Err(ApiError::forbidden("User registration is disabled on this server"));
    }

    let email = req.email.trim().to_ascii_lowercase();
    let username = req.username.trim().to_ascii_lowercase();
    if !email.contains('@') || email.len() < 5 {
        return Err(ApiError::bad_request("A valid email address is required"));
    }
    if username.len() < 3 || !username.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return Err(ApiError::bad_request(
            "Username must be at least 3 characters (letters, numbers, '_', '-')",
        ));
    }
    if req.password.len() < 8 {
        return Err(ApiError::bad_request("Password must be at least 8 characters long"));
    }

    let display_name = req
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&username)
        .to_string();

    let password_hash = hash_password(&req.password)?;
    let now = Utc::now();
    let user_id = Uuid::now_v7();
    let ws_id = Uuid::now_v7();
    let ws_name = format!("{display_name}'s Library");
    let ws_slug = format!("{}-{}", slugify(&username), &ws_id.simple().to_string()[..8]);

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO users (id, email, username, password_hash, display_name, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $6)
        "#,
    )
    .bind(user_id)
    .bind(&email)
    .bind(&username)
    .bind(&password_hash)
    .bind(&display_name)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO workspaces (id, name, slug, type, owner_id, created_at)
        VALUES ($1, $2, $3, 'personal', $4, $5)
        "#,
    )
    .bind(ws_id)
    .bind(&ws_name)
    .bind(&ws_slug)
    .bind(user_id)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO workspace_members (workspace_id, user_id, role, joined_at)
        VALUES ($1, $2, 'owner', $3)
        "#,
    )
    .bind(ws_id)
    .bind(user_id)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let tokens = issue_token_pair(&state, user_id, &email).await?;
    let user = User {
        id: user_id,
        email,
        username,
        display_name,
        created_at: now,
        updated_at: now,
    };
    let workspace = Workspace {
        id: ws_id,
        name: ws_name,
        slug: ws_slug,
        workspace_type: WorkspaceType::Personal,
        owner_id: user_id,
        created_at: now,
    };

    Ok((
        StatusCode::CREATED,
        Json(AuthResponse {
            user,
            workspace: Some(workspace),
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            token_type: "Bearer",
        }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    #[serde(alias = "identifier", alias = "username")]
    pub email: String,
    pub password: String,
}

async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Json<AuthResponse>> {
    state.auth_rate_limiter.check(&ip)?;

    let ident = req.email.trim().to_ascii_lowercase();
    let row = sqlx::query_as::<
        _,
        (
            Uuid,
            String,
            String,
            String,
            String,
            DateTime<Utc>,
            DateTime<Utc>,
        ),
    >(
        r#"
        SELECT id, email, username, password_hash, display_name, created_at, updated_at
        FROM users
        WHERE LOWER(email) = $1 OR LOWER(username) = $1
        "#,
    )
    .bind(&ident)
    .fetch_optional(&state.pool)
    .await?;

    let Some((id, email, username, password_hash, display_name, created_at, updated_at)) = row else {
        return Err(ApiError::unauthorized("Invalid email/username or password"));
    };

    if !verify_password(&req.password, &password_hash) {
        return Err(ApiError::unauthorized("Invalid email/username or password"));
    }

    let tokens = issue_token_pair(&state, id, &email).await?;
    Ok(Json(AuthResponse {
        user: User {
            id,
            email,
            username,
            display_name,
            created_at,
            updated_at,
        },
        workspace: None,
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token,
        token_type: "Bearer",
    }))
}

#[derive(Debug, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Serialize)]
pub struct RefreshResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
}

async fn refresh(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<RefreshRequest>,
) -> ApiResult<Json<RefreshResponse>> {
    state.auth_rate_limiter.check(&ip)?;

    let claims = verify_jwt(&state.config.jwt_secret, &req.refresh_token, TokenKind::Refresh)?;
    let user_id = Uuid::parse_str(&claims.sub)
        .map_err(|_| ApiError::unauthorized("Invalid refresh token subject"))?;

    let token_hash = sha256_hex(&req.refresh_token);
    let now = Utc::now();

    let updated = sqlx::query_scalar::<_, Uuid>(
        r#"
        UPDATE refresh_tokens
        SET revoked_at = $1
        WHERE token_hash = $2
          AND user_id = $3
          AND revoked_at IS NULL
          AND expires_at > $1
        RETURNING id
        "#,
    )
    .bind(now)
    .bind(&token_hash)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?;

    if updated.is_none() {
        return Err(ApiError::unauthorized("Refresh token is revoked or expired"));
    }

    let tokens = issue_token_pair(&state, user_id, &claims.email).await?;
    Ok(Json(RefreshResponse {
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token,
        token_type: "Bearer",
    }))
}

async fn me(State(state): State<AppState>, auth: AuthUser) -> ApiResult<Json<User>> {
    let row = sqlx::query_as::<_, (Uuid, String, String, String, DateTime<Utc>, DateTime<Utc>)>(
        "SELECT id, email, username, display_name, created_at, updated_at FROM users WHERE id = $1",
    )
    .bind(auth.id)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(User {
        id: row.0,
        email: row.1,
        username: row.2,
        display_name: row.3,
        created_at: row.4,
        updated_at: row.5,
    }))
}

#[derive(Debug, Deserialize)]
pub struct CreateApiKeyRequest {
    pub name: String,
    pub expires_in_days: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct ApiKeyInfo {
    pub id: Uuid,
    pub name: String,
    pub key_prefix: String,
    pub last_used_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct CreateApiKeyResponse {
    pub api_key: String,
    pub key: ApiKeyInfo,
}

async fn list_api_keys(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<ApiKeyInfo>>> {
    let rows = sqlx::query_as::<
        _,
        (
            Uuid,
            String,
            String,
            Option<DateTime<Utc>>,
            Option<DateTime<Utc>>,
            DateTime<Utc>,
        ),
    >(
        r#"
        SELECT id, name, key_prefix, last_used_at, expires_at, created_at
        FROM api_keys
        WHERE user_id = $1
        ORDER BY created_at DESC
        "#,
    )
    .bind(auth.id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| ApiKeyInfo {
                id: r.0,
                name: r.1,
                key_prefix: r.2,
                last_used_at: r.3,
                expires_at: r.4,
                created_at: r.5,
            })
            .collect(),
    ))
}

async fn create_api_key(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    auth: AuthUser,
    Json(req): Json<CreateApiKeyRequest>,
) -> ApiResult<(StatusCode, Json<CreateApiKeyResponse>)> {
    state.auth_rate_limiter.check(&ip)?;
    let name = req.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("API key name cannot be empty"));
    }

    let raw_secret = format!(
        "sit_{}{}",
        Uuid::now_v7().simple(),
        Uuid::now_v7().simple()
    );
    let key_prefix = raw_secret[..12].to_string();
    let key_hash = sha256_hex(&raw_secret);
    let id = Uuid::now_v7();
    let now = Utc::now();
    let expires_at = req
        .expires_in_days
        .filter(|&d| d > 0)
        .map(|d| now + Duration::days(d));

    sqlx::query(
        r#"
        INSERT INTO api_keys (id, user_id, name, key_prefix, key_hash, expires_at, created_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(id)
    .bind(auth.id)
    .bind(name)
    .bind(&key_prefix)
    .bind(&key_hash)
    .bind(expires_at)
    .bind(now)
    .execute(&state.pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(CreateApiKeyResponse {
            api_key: raw_secret,
            key: ApiKeyInfo {
                id,
                name: name.to_string(),
                key_prefix,
                last_used_at: None,
                expires_at,
                created_at: now,
            },
        }),
    ))
}

async fn delete_api_key(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let res = sqlx::query("DELETE FROM api_keys WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.id)
        .execute(&state.pool)
        .await?;

    if res.rows_affected() == 0 {
        return Err(ApiError::not_found("API key not found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh))
        .route("/auth/me", get(me))
        .route("/auth/api-keys", get(list_api_keys).post(create_api_key))
        .route("/auth/api-keys/{id}", delete(delete_api_key))
}
