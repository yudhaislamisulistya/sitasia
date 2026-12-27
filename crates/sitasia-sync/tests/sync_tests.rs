use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde_json::Value;
use sitasia_core::models::{Author, Item, ItemDraft, ItemType};
use sitasia_sync::{
    resolve_conflict, AcceptedMutation, ConflictStrategy, PullResponse, PushMutation, PushRequest,
    PushResponse, SyncConflict, SyncEngine, SyncLogEntry, SyncResult, SyncStore, SyncTransport,
};
use uuid::Uuid;

#[derive(Default)]
struct MockStoreInner {
    cursor: i64,
    outbox: Vec<PushMutation>,
    entities: HashMap<Uuid, Value>,
    accepted: Vec<AcceptedMutation>,
}

#[derive(Clone, Default)]
struct MockStore(Arc<Mutex<MockStoreInner>>);

#[async_trait]
impl SyncStore for MockStore {
    async fn get_cursor(&self, _wid: Uuid) -> SyncResult<i64> {
        Ok(self.0.lock().unwrap().cursor)
    }

    async fn set_cursor(&self, _wid: Uuid, rev: i64) -> SyncResult<()> {
        self.0.lock().unwrap().cursor = rev;
        Ok(())
    }

    async fn pending_mutations(&self, _wid: Uuid) -> SyncResult<Vec<PushMutation>> {
        Ok(self.0.lock().unwrap().outbox.clone())
    }

    async fn apply_remote_change(&self, _wid: Uuid, entry: &SyncLogEntry) -> SyncResult<()> {
        self.0
            .lock()
            .unwrap()
            .entities
            .insert(entry.entity_id, entry.payload_json.clone());
        Ok(())
    }

    async fn mark_accepted(&self, _wid: Uuid, accepted: &[AcceptedMutation]) -> SyncResult<()> {
        let mut inner = self.0.lock().unwrap();
        for acc in accepted {
            inner.outbox.retain(|m| m.entity_id != acc.entity_id);
            inner.accepted.push(acc.clone());
        }
        Ok(())
    }

    async fn apply_conflict_resolution(
        &self,
        _wid: Uuid,
        conflict: &SyncConflict,
        resolved_payload: &Value,
    ) -> SyncResult<()> {
        self.0
            .lock()
            .unwrap()
            .entities
            .insert(conflict.entity_id, resolved_payload.clone());
        Ok(())
    }
}

#[derive(Default)]
struct MockTransportInner {
    next_rev: i64,
    remote_changes: Vec<SyncLogEntry>,
    server_items: HashMap<Uuid, (i32, Value)>,
}

#[derive(Clone, Default)]
struct MockTransport(Arc<Mutex<MockTransportInner>>);

#[async_trait]
impl SyncTransport for MockTransport {
    async fn pull(&self, _wid: Uuid, since: i64, limit: usize) -> SyncResult<PullResponse> {
        let inner = self.0.lock().unwrap();
        let matching: Vec<SyncLogEntry> = inner
            .remote_changes
            .iter()
            .filter(|e| e.revision > since)
            .cloned()
            .collect();
        let has_more = matching.len() > limit;
        let changes: Vec<SyncLogEntry> = matching.into_iter().take(limit).collect();
        Ok(PullResponse {
            current_revision: inner.next_rev,
            has_more,
            changes,
        })
    }

    async fn push(&self, _wid: Uuid, request: PushRequest) -> SyncResult<PushResponse> {
        let mut inner = self.0.lock().unwrap();
        let mut accepted = Vec::new();
        let mut conflicts = Vec::new();

        for m in request.mutations {
            if let Some((ver, payload)) = inner.server_items.get(&m.entity_id) {
                if *ver != m.base_version {
                    conflicts.push(SyncConflict {
                        entity_type: m.entity_type,
                        entity_id: m.entity_id,
                        base_version: m.base_version,
                        server_version: *ver,
                        server_payload: payload.clone(),
                        reason: "Version mismatch".to_string(),
                    });
                    continue;
                }
            }
            inner.next_rev += 1;
            let next_ver = m.base_version + 1;
            let mut stored = m.payload_json.clone();
            if let Value::Object(ref mut map) = stored {
                map.insert("version".to_string(), Value::from(next_ver));
            }
            inner.server_items.insert(m.entity_id, (next_ver, stored));
            accepted.push(AcceptedMutation {
                entity_type: m.entity_type,
                entity_id: m.entity_id,
                version: next_ver,
                revision: inner.next_rev,
            });
        }

        Ok(PushResponse {
            current_revision: inner.next_rev,
            accepted,
            conflicts,
        })
    }

    async fn blob_exists(&self, _sha256: &str) -> SyncResult<bool> {
        Ok(true)
    }
}

fn make_item(wid: Uuid, title: &str) -> Item {
    ItemDraft {
        item_type: ItemType::ArticleJournal,
        title: title.to_string(),
        authors: vec![Author::person("Vaswani", Some("Ashish".to_string()))],
        year: Some(2017),
        ..Default::default()
    }
    .into_item(wid, None)
}

#[test]
fn conflict_resolution_merge_and_lww() {
    let wid = Uuid::now_v7();
    let mut local = make_item(wid, "Attention Is All You Need");
    local.abstract_text = Some("Local abstract".to_string());
    local.updated_at = Utc::now();

    let mut server = local.clone();
    server.abstract_text = None;
    server.doi = Some("10.48550/arxiv.1706.03762".to_string());
    server.version = 3;
    server.updated_at = Utc::now() - Duration::minutes(5);

    let conflict = SyncConflict {
        entity_type: "item".to_string(),
        entity_id: local.id,
        base_version: 1,
        server_version: 3,
        server_payload: serde_json::to_value(&server).unwrap(),
        reason: "Version mismatch".to_string(),
    };

    let merged_val = resolve_conflict(
        ConflictStrategy::MergeFields,
        &serde_json::to_value(&local).unwrap(),
        &conflict,
    )
    .unwrap();
    let merged: Item = serde_json::from_value(merged_val).unwrap();
    assert_eq!(merged.version, 4);
    assert_eq!(merged.abstract_text.as_deref(), Some("Local abstract"));
    assert_eq!(merged.doi.as_deref(), Some("10.48550/arxiv.1706.03762"));

    let lww_val = resolve_conflict(
        ConflictStrategy::LastWriteWins,
        &serde_json::to_value(&local).unwrap(),
        &conflict,
    )
    .unwrap();
    assert_eq!(lww_val["version"], 4);
    assert_eq!(lww_val["abstract_text"], "Local abstract");
}

#[tokio::test]
async fn full_sync_engine_cycle_pulls_pushes_and_merges_conflicts() {
    let wid = Uuid::now_v7();
    let remote_only = make_item(wid, "Remote Only Paper");
    let shared_local = make_item(wid, "Shared Paper");
    let mut shared_server = shared_local.clone();
    shared_server.doi = Some("10.1038/nature14539".to_string());
    shared_server.version = 2;

    let mut local_edited = shared_local.clone();
    local_edited.abstract_text = Some("Edited offline".to_string());
    local_edited.updated_at = Utc::now();

    let store = MockStore::default();
    store.0.lock().unwrap().outbox.push(PushMutation {
        entity_type: "item".to_string(),
        entity_id: local_edited.id,
        operation: "upsert".to_string(),
        base_version: 1,
        payload_json: serde_json::to_value(&local_edited).unwrap(),
    });

    let transport = MockTransport::default();
    {
        let mut t = transport.0.lock().unwrap();
        t.next_rev = 1;
        t.remote_changes.push(SyncLogEntry {
            revision: 1,
            entity_type: "item".to_string(),
            entity_id: remote_only.id,
            operation: "upsert".to_string(),
            payload_json: serde_json::to_value(&remote_only).unwrap(),
            created_at: Utc::now(),
        });
        t.server_items.insert(
            shared_server.id,
            (2, serde_json::to_value(&shared_server).unwrap()),
        );
    }

    let engine = SyncEngine::new(store.clone(), transport.clone(), ConflictStrategy::MergeFields);
    let report = engine.sync_once(wid).await.unwrap();

    assert_eq!(report.pulled, 1);
    assert_eq!(report.conflicts_resolved, 1);
    assert_eq!(report.pushed, 1);
    assert!(report.current_revision >= 2);

    let s = store.0.lock().unwrap();
    assert!(s.entities.contains_key(&remote_only.id));
    assert!(s.outbox.is_empty());

    let t = transport.0.lock().unwrap();
    let (ver, val) = t.server_items.get(&shared_server.id).unwrap();
    assert_eq!(*ver, 3);
    assert_eq!(val["doi"], "10.1038/nature14539");
    assert_eq!(val["abstract_text"], "Edited offline");
}
