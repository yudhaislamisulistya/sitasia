use std::io::SeekFrom;
use std::path::PathBuf;

use async_trait::async_trait;
use bytes::Bytes;
use tokio::fs::{self, File};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use uuid::Uuid;

use super::{blob_storage_key, validate_sha256_hex, BlobStore};
use crate::error::{ApiError, ApiResult};

/// Content-addressed local disk blob storage (`{root}/{h[0..2]}/{h[2..4]}/{h}`).
#[derive(Debug, Clone)]
pub struct LocalFsBlobStore {
    root: PathBuf,
}

impl LocalFsBlobStore {
    pub async fn new(root: PathBuf) -> ApiResult<Self> {
        fs::create_dir_all(&root)
            .await
            .map_err(|e| ApiError::internal(format!("Failed to create blob root dir: {e}")))?;
        Ok(Self { root })
    }

    fn path_for(&self, sha256: &str) -> ApiResult<(String, PathBuf)> {
        let valid = validate_sha256_hex(sha256)?;
        let key = blob_storage_key(&valid);
        let path = self.root.join(&valid[0..2]).join(&valid[2..4]).join(&valid);
        Ok((key, path))
    }
}

#[async_trait]
impl BlobStore for LocalFsBlobStore {
    async fn exists(&self, sha256: &str) -> ApiResult<bool> {
        let (_, path) = self.path_for(sha256)?;
        Ok(fs::try_exists(path).await.unwrap_or(false))
    }

    async fn put(&self, sha256: &str, data: Bytes) -> ApiResult<String> {
        let (key, path) = self.path_for(sha256)?;
        if fs::try_exists(&path).await.unwrap_or(false) {
            return Ok(key);
        }

        let parent = path
            .parent()
            .ok_or_else(|| ApiError::internal("Invalid blob storage path"))?;
        fs::create_dir_all(parent)
            .await
            .map_err(|e| ApiError::internal(format!("Failed to create blob shard dir: {e}")))?;

        let tmp_path = parent.join(format!(".tmp-{}", Uuid::now_v7()));
        let mut file = File::create(&tmp_path)
            .await
            .map_err(|e| ApiError::internal(format!("Failed to create temp blob file: {e}")))?;
        file.write_all(&data)
            .await
            .map_err(|e| ApiError::internal(format!("Failed to write blob data: {e}")))?;
        file.flush()
            .await
            .map_err(|e| ApiError::internal(format!("Failed to flush blob data: {e}")))?;
        drop(file);

        fs::rename(&tmp_path, &path).await.map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            ApiError::internal(format!("Failed to finalize blob file: {e}"))
        })?;

        Ok(key)
    }

    async fn get(&self, sha256: &str) -> ApiResult<Bytes> {
        let (_, path) = self.path_for(sha256)?;
        let data = fs::read(&path).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                ApiError::not_found("Blob not found")
            } else {
                ApiError::internal(format!("Failed to read blob: {e}"))
            }
        })?;
        Ok(Bytes::from(data))
    }

    async fn get_range(
        &self,
        sha256: &str,
        start: u64,
        end_inclusive: u64,
    ) -> ApiResult<(Bytes, u64)> {
        let (_, path) = self.path_for(sha256)?;
        let mut file = File::open(&path).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                ApiError::not_found("Blob not found")
            } else {
                ApiError::internal(format!("Failed to open blob: {e}"))
            }
        })?;

        let total = file
            .metadata()
            .await
            .map_err(|e| ApiError::internal(format!("Failed to stat blob: {e}")))?
            .len();

        if total == 0 || start >= total {
            return Err(ApiError::RangeNotSatisfiable(total));
        }

        let clamped_end = end_inclusive.min(total - 1);
        if clamped_end < start {
            return Err(ApiError::RangeNotSatisfiable(total));
        }

        let to_read = (clamped_end - start + 1) as usize;
        file.seek(SeekFrom::Start(start))
            .await
            .map_err(|e| ApiError::internal(format!("Failed to seek blob: {e}")))?;

        let mut buf = vec![0u8; to_read];
        file.read_exact(&mut buf)
            .await
            .map_err(|e| ApiError::internal(format!("Failed to read blob range: {e}")))?;

        Ok((Bytes::from(buf), total))
    }

    async fn size(&self, sha256: &str) -> ApiResult<u64> {
        let (_, path) = self.path_for(sha256)?;
        let meta = fs::metadata(&path).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                ApiError::not_found("Blob not found")
            } else {
                ApiError::internal(format!("Failed to stat blob: {e}"))
            }
        })?;
        Ok(meta.len())
    }

    async fn delete(&self, sha256: &str) -> ApiResult<()> {
        let (_, path) = self.path_for(sha256)?;
        match fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(ApiError::internal(format!("Failed to delete blob: {e}"))),
        }
    }
}
