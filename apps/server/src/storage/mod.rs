use async_trait::async_trait;
use bytes::Bytes;

use crate::error::{ApiError, ApiResult};

pub mod local_fs;
pub mod s3;

/// Strictly validate and normalize a SHA-256 hex digest (64 ASCII hex chars).
/// Rejects path traversal attempts and malformed hashes.
pub fn validate_sha256_hex(sha256: &str) -> ApiResult<String> {
    let trimmed = sha256.trim();
    if trimmed.len() != 64 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ApiError::bad_request(
            "Invalid SHA-256 hash (expected 64 hex characters)",
        ));
    }
    Ok(trimmed.to_ascii_lowercase())
}

/// Content-addressed blob key derived from a validated SHA-256 digest.
pub fn blob_storage_key(sha256: &str) -> String {
    format!("{}/{}/{}", &sha256[0..2], &sha256[2..4], sha256)
}

/// Abstraction over content-addressed binary storage (local filesystem or S3/MinIO).
#[async_trait]
pub trait BlobStore: Send + Sync {
    async fn exists(&self, sha256: &str) -> ApiResult<bool>;
    async fn put(&self, sha256: &str, data: Bytes) -> ApiResult<String>;
    async fn get(&self, sha256: &str) -> ApiResult<Bytes>;
    /// Fetch an inclusive byte range `[start, end_inclusive]`, returning `(chunk, total_size)`.
    async fn get_range(
        &self,
        sha256: &str,
        start: u64,
        end_inclusive: u64,
    ) -> ApiResult<(Bytes, u64)>;
    async fn size(&self, sha256: &str) -> ApiResult<u64>;
    async fn delete(&self, sha256: &str) -> ApiResult<()>;
}
