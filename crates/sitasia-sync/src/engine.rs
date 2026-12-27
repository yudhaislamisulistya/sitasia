use std::collections::HashMap;

use async_trait::async_trait;
use serde_json::Value;
use uuid::Uuid;

use crate::conflict::{resolve_conflict, ConflictStrategy};
use crate::error::SyncResult;
use crate::protocol::{
    AcceptedMutation, PushMutation, PushRequest, SyncConflict, SyncLogEntry, SyncReport,
};
use crate::transport::SyncTransport;

/// Local persistence hooks required by `SyncEngine`.
#[async_trait]
pub trait SyncStore: Send + Sync {
    async fn get_cursor(&self, workspace_id: Uuid) -> SyncResult<i64>;
    async fn set_cursor(&self, workspace_id: Uuid, revision: i64) -> SyncResult<()>;
    async fn pending_mutations(&self, workspace_id: Uuid) -> SyncResult<Vec<PushMutation>>;
    async fn apply_remote_change(
        &self,
        workspace_id: Uuid,
        entry: &SyncLogEntry,
    ) -> SyncResult<()>;
    async fn mark_accepted(
        &self,
        workspace_id: Uuid,
        accepted: &[AcceptedMutation],
    ) -> SyncResult<()>;
    async fn apply_conflict_resolution(
        &self,
        workspace_id: Uuid,
        conflict: &SyncConflict,
        resolved_payload: &Value,
    ) -> SyncResult<()>;
}

/// Coordinates paginated pull -> push -> conflict-resolution -> single rebase push.
pub struct SyncEngine<S, T> {
    store: S,
    transport: T,
    strategy: ConflictStrategy,
    page_size: usize,
}

impl<S: SyncStore, T: SyncTransport> SyncEngine<S, T> {
    pub fn new(store: S, transport: T, strategy: ConflictStrategy) -> Self {
        Self {
            store,
            transport,
            strategy,
            page_size: 500,
        }
    }

    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size.clamp(1, 1000);
        self
    }

    pub async fn sync_once(&self, workspace_id: Uuid) -> SyncResult<SyncReport> {
        let mut cursor = self.store.get_cursor(workspace_id).await?;
        let mut pulled = 0usize;

        // 1. Paginated pull of remote delta changes
        loop {
            let page = self
                .transport
                .pull(workspace_id, cursor, self.page_size)
                .await?;
            if page.changes.is_empty() {
                if page.current_revision > cursor {
                    cursor = page.current_revision;
                    self.store.set_cursor(workspace_id, cursor).await?;
                }
                break;
            }

            for entry in &page.changes {
                self.store.apply_remote_change(workspace_id, entry).await?;
                if entry.revision > cursor {
                    cursor = entry.revision;
                }
                pulled += 1;
            }
            self.store.set_cursor(workspace_id, cursor).await?;

            if !page.has_more {
                break;
            }
        }

        // 2. Push pending local mutations
        let pending = self.store.pending_mutations(workspace_id).await?;
        if pending.is_empty() {
            return Ok(SyncReport {
                pulled,
                pushed: 0,
                conflicts_resolved: 0,
                current_revision: cursor,
            });
        }

        let local_by_key: HashMap<(String, Uuid), Value> = pending
            .iter()
            .map(|m| ((m.entity_type.clone(), m.entity_id), m.payload_json.clone()))
            .collect();

        let push_resp = self
            .transport
            .push(
                workspace_id,
                PushRequest {
                    mutations: pending,
                },
            )
            .await?;

        let mut pushed = push_resp.accepted.len();
        if !push_resp.accepted.is_empty() {
            self.store
                .mark_accepted(workspace_id, &push_resp.accepted)
                .await?;
        }

        if push_resp.current_revision > cursor {
            cursor = push_resp.current_revision;
        }

        // 3. Resolve conflicts and re-push once rebased onto server_version
        let mut conflicts_resolved = 0usize;
        if !push_resp.conflicts.is_empty() {
            let mut rebased = Vec::new();
            for conflict in &push_resp.conflicts {
                let key = (conflict.entity_type.clone(), conflict.entity_id);
                let local_payload = local_by_key
                    .get(&key)
                    .unwrap_or(&conflict.server_payload);
                let resolved = resolve_conflict(self.strategy, local_payload, conflict)?;
                self.store
                    .apply_conflict_resolution(workspace_id, conflict, &resolved)
                    .await?;
                conflicts_resolved += 1;

                if self.strategy != ConflictStrategy::ServerWins {
                    rebased.push(PushMutation {
                        entity_type: conflict.entity_type.clone(),
                        entity_id: conflict.entity_id,
                        operation: "upsert".to_string(),
                        base_version: conflict.server_version,
                        payload_json: resolved,
                    });
                }
            }

            if !rebased.is_empty() {
                let retry_resp = self
                    .transport
                    .push(workspace_id, PushRequest { mutations: rebased })
                    .await?;
                if !retry_resp.accepted.is_empty() {
                    pushed += retry_resp.accepted.len();
                    self.store
                        .mark_accepted(workspace_id, &retry_resp.accepted)
                        .await?;
                }
                if retry_resp.current_revision > cursor {
                    cursor = retry_resp.current_revision;
                }
            }
        }

        self.store.set_cursor(workspace_id, cursor).await?;
        Ok(SyncReport {
            pulled,
            pushed,
            conflicts_resolved,
            current_revision: cursor,
        })
    }
}
