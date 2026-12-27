use thiserror::Error;

/// Unified error type for `sitasia-desktop`.
#[derive(Debug, Error)]
pub enum DesktopError {
    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Bad request: {0}")]
    BadRequest(String),

    #[error("Database error: {0}")]
    Db(#[from] sqlx::Error),

    #[error("Migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),

    #[error("Core error: {0}")]
    Core(#[from] sitasia_core::CoreError),

    #[error("Sync error: {0}")]
    Sync(#[from] sitasia_sync::SyncError),

    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Internal error: {0}")]
    Internal(String),
}

pub type DesktopResult<T> = Result<T, DesktopError>;

impl From<DesktopError> for String {
    fn from(err: DesktopError) -> Self {
        err.to_string()
    }
}
