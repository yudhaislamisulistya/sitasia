use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use sitasia_sync::{
    AcceptedMutation, ConflictStrategy, HttpSyncTransport, PushMutation, SyncConflict, SyncEngine,
    SyncError, SyncLogEntry, SyncReport, SyncResult, SyncStatus, SyncStore,
};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::db::DesktopDb;
use crate::error::DesktopResult;

/// SQLite implementation of `sitasia_sync::SyncStore`.
#[derive(Clone)]
pub struct SqliteSyncStore {
    pub db: DesktopDb,
}

#[async_trait]
impl SyncStore for SqliteSyncStore {
    async fn get_cursor(&self, workspace_id: Uuid) -> SyncResult<i64> {
        self.db
            .get_sync_cursor(workspace_id)
            .await
            .map_err(|e| SyncError::Storage(e.to_string()))
    }

    async fn set_cursor(&self, workspace_id: Uuid, revision: i64) -> SyncResult<()> {
        self.db
            .set_sync_cursor(workspace_id, revision)
            .await
            .map_err(|e| SyncError::Storage(e.to_string()))
    }

    async fn pending_mutations(&self, workspace_id: Uuid) -> SyncResult<Vec<PushMutation>> {
        self.db
            .pending_outbox(workspace_id)
            .await
            .map_err(|e| SyncError::Storage(e.to_string()))
    }

    async fn apply_remote_change(
        &self,
        workspace_id: Uuid,
        entry: &SyncLogEntry,
    ) -> SyncResult<()> {
        self.db
            .apply_remote_sync_entry(workspace_id, entry)
            .await
            .map_err(|e| SyncError::Storage(e.to_string()))
    }

    async fn mark_accepted(
        &self,
        workspace_id: Uuid,
        accepted: &[AcceptedMutation],
    ) -> SyncResult<()> {
        self.db
            .mark_sync_accepted(workspace_id, accepted)
            .await
            .map_err(|e| SyncError::Storage(e.to_string()))
    }

    async fn apply_conflict_resolution(
        &self,
        workspace_id: Uuid,
        conflict: &SyncConflict,
        resolved_payload: &Value,
    ) -> SyncResult<()> {
        self.db
            .apply_sync_conflict_resolution(workspace_id, conflict, resolved_payload)
            .await
            .map_err(|e| SyncError::Storage(e.to_string()))
    }
}

#[derive(Debug, Clone, Default)]
struct SyncConfigState {
    server_url: Option<String>,
    token: Option<String>,
    last_synced_at: Option<DateTime<Utc>>,
    last_error: Option<String>,
}

/// Background synchronization coordinator communicating with a Sitasia self-hosted server.
#[derive(Clone)]
pub struct SyncWorker {
    db: DesktopDb,
    state: Arc<Mutex<SyncConfigState>>,
}

impl SyncWorker {
    pub fn new(db: DesktopDb) -> Self {
        Self {
            db,
            state: Arc::new(Mutex::new(SyncConfigState::default())),
        }
    }

    pub async fn configure(&self, server_url: String, token: String) -> DesktopResult<()> {
        let cleaned = server_url.trim().trim_end_matches('/').to_string();
        self.db.set_setting("sync.server_url", &cleaned).await?;
        self.db.set_setting("sync.token", token.trim()).await?;
        let mut st = self.state.lock().await;
        st.server_url = Some(cleaned);
        st.token = Some(token.trim().to_string());
        st.last_error = None;
        Ok(())
    }

    pub async fn load_persisted_config(&self) {
        let url = self.db.get_setting("sync.server_url").await.ok().flatten();
        let token = self.db.get_setting("sync.token").await.ok().flatten();
        let mut st = self.state.lock().await;
        st.server_url = url.filter(|s| !s.is_empty());
        st.token = token.filter(|s| !s.is_empty());
    }

    pub async fn sync_now(&self, workspace_id: Uuid) -> DesktopResult<SyncReport> {
        let (url, token) = {
            let st = self.state.lock().await;
            (st.server_url.clone(), st.token.clone())
        };
        let (Some(url), Some(token)) = (url, token) else {
            return Err(crate::error::DesktopError::BadRequest(
                "Sync server is not configured".to_string(),
            ));
        };

        let store = SqliteSyncStore {
            db: self.db.clone(),
        };
        let transport = HttpSyncTransport::new(url, token);
        let engine = SyncEngine::new(store, transport, ConflictStrategy::MergeFields);

        match engine.sync_once(workspace_id).await {
            Ok(report) => {
                let mut st = self.state.lock().await;
                st.last_synced_at = Some(Utc::now());
                st.last_error = None;
                Ok(report)
            }
            Err(err) => {
                let mut st = self.state.lock().await;
                st.last_error = Some(err.to_string());
                Err(crate::error::DesktopError::Sync(err))
            }
        }
    }

    pub async fn status(&self, workspace_id: Uuid) -> DesktopResult<SyncStatus> {
        let st = self.state.lock().await;
        let last_revision = self.db.get_sync_cursor(workspace_id).await?;
        let pending_outbox = self.db.count_pending_outbox(workspace_id).await?;
        Ok(SyncStatus {
            configured: st.server_url.is_some() && st.token.is_some(),
            server_url: st.server_url.clone(),
            last_revision,
            pending_outbox,
            last_synced_at: st.last_synced_at,
            last_error: st.last_error.clone(),
        })
    }

    /// Spawn a gentle background sync loop running every `interval_secs`.
    /// Safe to call from Tauri's synchronous `.setup()` hook (outside a Tokio reactor).
    pub fn spawn_background_loop(&self, interval_secs: u64) {
        let worker = self.clone();
        let fut = async move {
            worker.load_persisted_config().await;
            let mut ticker =
                tokio::time::interval(std::time::Duration::from_secs(interval_secs.max(30)));
            loop {
                ticker.tick().await;
                let configured = {
                    let st = worker.state.lock().await;
                    st.server_url.is_some() && st.token.is_some()
                };
                if !configured {
                    continue;
                }
                if let Ok(workspaces) = worker.db.list_workspaces().await {
                    for ws in workspaces {
                        if let Err(err) = worker.sync_now(ws.id).await {
                            tracing::debug!("Background sync skipped/failed for {}: {err}", ws.id);
                        }
                    }
                }
            }
        };
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(fut);
        } else {
            tauri::async_runtime::spawn(fut);
        }
    }
}
