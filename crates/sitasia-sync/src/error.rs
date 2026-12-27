use thiserror::Error;

/// Unified error type for `sitasia-sync`.
#[derive(Debug, Error)]
pub enum SyncError {
    #[error("Sync transport error: {0}")]
    Transport(String),

    #[error("Sync storage error: {0}")]
    Storage(String),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Unresolved sync conflict: {0}")]
    Conflict(String),

    #[error("Invalid sync state: {0}")]
    InvalidState(String),
}

pub type SyncResult<T> = Result<T, SyncError>;
