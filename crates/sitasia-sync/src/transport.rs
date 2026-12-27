use async_trait::async_trait;
use reqwest::{Client, StatusCode};
use uuid::Uuid;

use crate::error::{SyncError, SyncResult};
use crate::protocol::{PullResponse, PushRequest, PushResponse};

/// Network abstraction for pulling/pushing delta sync batches and checking blob deduplication.
#[async_trait]
pub trait SyncTransport: Send + Sync {
    async fn pull(
        &self,
        workspace_id: Uuid,
        since_revision: i64,
        limit: usize,
    ) -> SyncResult<PullResponse>;

    async fn push(&self, workspace_id: Uuid, request: PushRequest) -> SyncResult<PushResponse>;

    async fn blob_exists(&self, sha256: &str) -> SyncResult<bool>;
}

/// HTTP transport communicating with a self-hosted Sitasia Axum server (`/api/v1`).
#[derive(Debug, Clone)]
pub struct HttpSyncTransport {
    client: Client,
    server_url: String,
    bearer_token: String,
}

impl HttpSyncTransport {
    pub fn new(server_url: impl Into<String>, bearer_token: impl Into<String>) -> Self {
        let cleaned = server_url.into().trim().trim_end_matches('/').to_string();
        Self {
            client: Client::new(),
            server_url: cleaned,
            bearer_token: bearer_token.into().trim().to_string(),
        }
    }

    pub fn server_url(&self) -> &str {
        &self.server_url
    }
}

#[async_trait]
impl SyncTransport for HttpSyncTransport {
    async fn pull(
        &self,
        workspace_id: Uuid,
        since_revision: i64,
        limit: usize,
    ) -> SyncResult<PullResponse> {
        let url = format!(
            "{}/api/v1/workspaces/{}/sync/pull?since_revision={}&limit={}",
            self.server_url, workspace_id, since_revision, limit
        );
        let resp = self
            .client
            .get(url)
            .bearer_auth(&self.bearer_token)
            .send()
            .await
            .map_err(|e| SyncError::Transport(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(SyncError::Transport(format!("Pull failed ({status}): {body}")));
        }

        resp.json::<PullResponse>()
            .await
            .map_err(|e| SyncError::Transport(format!("Invalid pull response: {e}")))
    }

    async fn push(&self, workspace_id: Uuid, request: PushRequest) -> SyncResult<PushResponse> {
        let url = format!(
            "{}/api/v1/workspaces/{}/sync/push",
            self.server_url, workspace_id
        );
        let resp = self
            .client
            .post(url)
            .bearer_auth(&self.bearer_token)
            .json(&request)
            .send()
            .await
            .map_err(|e| SyncError::Transport(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(SyncError::Transport(format!("Push failed ({status}): {body}")));
        }

        resp.json::<PushResponse>()
            .await
            .map_err(|e| SyncError::Transport(format!("Invalid push response: {e}")))
    }

    async fn blob_exists(&self, sha256: &str) -> SyncResult<bool> {
        let url = format!("{}/api/v1/blobs/{}", self.server_url, sha256.trim());
        let resp = self
            .client
            .head(url)
            .bearer_auth(&self.bearer_token)
            .send()
            .await
            .map_err(|e| SyncError::Transport(e.to_string()))?;

        match resp.status() {
            StatusCode::OK => Ok(true),
            StatusCode::NOT_FOUND => Ok(false),
            status => Err(SyncError::Transport(format!(
                "Blob HEAD check failed ({status})"
            ))),
        }
    }
}
