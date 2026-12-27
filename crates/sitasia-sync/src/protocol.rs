use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// Entity types tracked by the delta sync protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SyncEntityType {
    Item,
    Collection,
    Tag,
    Attachment,
    Annotation,
    Note,
}

impl SyncEntityType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Collection => "collection",
            Self::Tag => "tag",
            Self::Attachment => "attachment",
            Self::Annotation => "annotation",
            Self::Note => "note",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "item" => Some(Self::Item),
            "collection" => Some(Self::Collection),
            "tag" => Some(Self::Tag),
            "attachment" => Some(Self::Attachment),
            "annotation" => Some(Self::Annotation),
            "note" => Some(Self::Note),
            _ => None,
        }
    }
}

/// Sync mutation operation matching `apps/server`'s `sync_log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SyncOperation {
    Upsert,
    Delete,
}

impl SyncOperation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Upsert => "upsert",
            Self::Delete => "delete",
        }
    }
}

/// A single change entry returned by `GET /api/v1/workspaces/{wid}/sync/pull`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncLogEntry {
    pub revision: i64,
    pub entity_type: String,
    pub entity_id: Uuid,
    pub operation: String,
    pub payload_json: Value,
    pub created_at: DateTime<Utc>,
}

/// Server response for paginated delta pull.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PullResponse {
    pub current_revision: i64,
    pub has_more: bool,
    pub changes: Vec<SyncLogEntry>,
}

/// Local mutation sent via `POST /api/v1/workspaces/{wid}/sync/push`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PushMutation {
    pub entity_type: String,
    pub entity_id: Uuid,
    pub operation: String,
    pub base_version: i32,
    pub payload_json: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PushRequest {
    pub mutations: Vec<PushMutation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcceptedMutation {
    pub entity_type: String,
    pub entity_id: Uuid,
    pub version: i32,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncConflict {
    pub entity_type: String,
    pub entity_id: Uuid,
    pub base_version: i32,
    pub server_version: i32,
    pub server_payload: Value,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PushResponse {
    pub current_revision: i64,
    pub accepted: Vec<AcceptedMutation>,
    pub conflicts: Vec<SyncConflict>,
}

/// Summary returned after one full two-way sync cycle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReport {
    pub pulled: usize,
    pub pushed: usize,
    pub conflicts_resolved: usize,
    pub current_revision: i64,
}

/// Current sync configuration/status surfaced to the desktop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncStatus {
    pub configured: bool,
    pub server_url: Option<String>,
    pub last_revision: i64,
    pub pending_outbox: i64,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
}
