use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

/// Unified API error returned as JSON `{ "error": { "code", "message" } }`.
#[derive(Debug)]
pub enum ApiError {
    BadRequest(String),
    Unauthorized(String),
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    PayloadTooLarge(String),
    RangeNotSatisfiable(u64),
    TooManyRequests(u64),
    Internal(String),
}

#[derive(Serialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Serialize)]
struct ErrorDetail {
    code: &'static str,
    message: String,
}

impl ApiError {
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self::BadRequest(msg.into())
    }

    pub fn unauthorized(msg: impl Into<String>) -> Self {
        Self::Unauthorized(msg.into())
    }

    pub fn forbidden(msg: impl Into<String>) -> Self {
        Self::Forbidden(msg.into())
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(msg.into())
    }

    pub fn conflict(msg: impl Into<String>) -> Self {
        Self::Conflict(msg.into())
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self::Internal(msg.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message, extra_header) = match self {
            Self::BadRequest(m) => (StatusCode::BAD_REQUEST, "bad_request", m, None),
            Self::Unauthorized(m) => (StatusCode::UNAUTHORIZED, "unauthorized", m, None),
            Self::Forbidden(m) => (StatusCode::FORBIDDEN, "forbidden", m, None),
            Self::NotFound(m) => (StatusCode::NOT_FOUND, "not_found", m, None),
            Self::Conflict(m) => (StatusCode::CONFLICT, "conflict", m, None),
            Self::PayloadTooLarge(m) => {
                (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large", m, None)
            }
            Self::RangeNotSatisfiable(total) => (
                StatusCode::RANGE_NOT_SATISFIABLE,
                "range_not_satisfiable",
                format!("Requested range exceeds resource size of {total} bytes"),
                Some((
                    header::CONTENT_RANGE,
                    format!("bytes */{total}"),
                )),
            ),
            Self::TooManyRequests(retry_after) => (
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_requests",
                "Rate limit exceeded; please retry shortly".to_string(),
                Some((header::RETRY_AFTER, retry_after.to_string())),
            ),
            Self::Internal(m) => {
                tracing::error!("internal server error: {m}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal_error",
                    "An internal server error occurred".to_string(),
                    None,
                )
            }
        };

        let mut resp = (status, Json(ErrorBody { error: ErrorDetail { code, message } })).into_response();
        if let Some((name, val)) = extra_header {
            if let Ok(hv) = HeaderValue::from_str(&val) {
                resp.headers_mut().insert(name, hv);
            }
        }
        resp
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        match err {
            sqlx::Error::RowNotFound => Self::NotFound("Resource not found".to_string()),
            sqlx::Error::Database(db_err) => match db_err.code().as_deref() {
                Some("23505") => {
                    Self::Conflict("A record with this unique value already exists".to_string())
                }
                Some("23503") => Self::BadRequest("Referenced record does not exist".to_string()),
                Some("23514") => Self::BadRequest("Value violates schema constraint".to_string()),
                _ => Self::Internal(format!("Database error: {db_err}")),
            },
            other => Self::Internal(format!("Database error: {other}")),
        }
    }
}

impl From<sitasia_core::CoreError> for ApiError {
    fn from(err: sitasia_core::CoreError) -> Self {
        match err {
            sitasia_core::CoreError::BibTeXParse(m)
            | sitasia_core::CoreError::RisParse(m)
            | sitasia_core::CoreError::CslJsonParse(m)
            | sitasia_core::CoreError::EndNoteXmlParse(m)
            | sitasia_core::CoreError::CitationStyleParse(m)
            | sitasia_core::CoreError::InvalidIdentifier(m)
            | sitasia_core::CoreError::Ai(m) => Self::BadRequest(m),
            sitasia_core::CoreError::CitationStyleNotFound(m) => Self::NotFound(m),
            sitasia_core::CoreError::Pdf(m) => Self::BadRequest(format!("Invalid PDF: {m}")),
            other => Self::Internal(other.to_string()),
        }
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
