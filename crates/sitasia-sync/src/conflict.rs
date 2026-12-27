use chrono::{DateTime, Utc};
use serde_json::Value;
use sitasia_core::dedup::merge_items;
use sitasia_core::models::Item;

use crate::error::SyncResult;
use crate::protocol::SyncConflict;

/// Resolution policy applied when a local push conflicts with a newer server version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConflictStrategy {
    /// Merge non-empty metadata fields for `item` records; fall back to LWW for other entities.
    #[default]
    MergeFields,
    /// Prefer whichever payload carries the later `updated_at` RFC3339 timestamp.
    LastWriteWins,
    /// Always keep the server's payload.
    ServerWins,
    /// Always keep the local payload rebased onto `server_version + 1`.
    LocalWins,
}

fn parse_updated_at(payload: &Value) -> Option<DateTime<Utc>> {
    payload
        .get("updated_at")
        .and_then(|v| v.as_str())
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
}

fn set_version_and_time(mut payload: Value, new_version: i32) -> Value {
    if let Value::Object(ref mut map) = payload {
        map.insert("version".to_string(), Value::from(new_version));
        map.insert(
            "updated_at".to_string(),
            Value::String(Utc::now().to_rfc3339()),
        );
    }
    payload
}

/// Resolve a `SyncConflict` into a concrete merged payload with `version = server_version + 1`.
pub fn resolve_conflict(
    strategy: ConflictStrategy,
    local_payload: &Value,
    conflict: &SyncConflict,
) -> SyncResult<Value> {
    let next_version = conflict.server_version.saturating_add(1);

    match strategy {
        ConflictStrategy::ServerWins => Ok(conflict.server_payload.clone()),
        ConflictStrategy::LocalWins => Ok(set_version_and_time(local_payload.clone(), next_version)),
        ConflictStrategy::LastWriteWins => {
            let local_ts = parse_updated_at(local_payload);
            let server_ts = parse_updated_at(&conflict.server_payload);
            let choose_local = match (local_ts, server_ts) {
                (Some(l), Some(s)) => l >= s,
                (Some(_), None) => true,
                _ => false,
            };
            if choose_local {
                Ok(set_version_and_time(local_payload.clone(), next_version))
            } else {
                Ok(conflict.server_payload.clone())
            }
        }
        ConflictStrategy::MergeFields => {
            if conflict.entity_type.eq_ignore_ascii_case("item") {
                let local_item = serde_json::from_value::<Item>(local_payload.clone()).ok();
                let server_item =
                    serde_json::from_value::<Item>(conflict.server_payload.clone()).ok();

                if let (Some(local), Some(server)) = (local_item, server_item) {
                    let (primary, secondary) = if local.updated_at >= server.updated_at {
                        (&local, &server)
                    } else {
                        (&server, &local)
                    };
                    let mut merged = merge_items(primary, secondary);
                    merged.version = next_version;
                    merged.updated_at = Utc::now();
                    merged.refresh_csl_json();
                    return Ok(serde_json::to_value(merged)?);
                }
            }
            // Fallback to LWW for non-item entities or partial payloads.
            resolve_conflict(ConflictStrategy::LastWriteWins, local_payload, conflict)
        }
    }
}
