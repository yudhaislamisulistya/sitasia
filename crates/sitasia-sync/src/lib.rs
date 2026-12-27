//! Delta sync protocol, conflict resolution, and transport abstractions for Sitasia.

pub mod conflict;
pub mod engine;
pub mod error;
pub mod protocol;
pub mod transport;

pub use conflict::{resolve_conflict, ConflictStrategy};
pub use engine::{SyncEngine, SyncStore};
pub use error::{SyncError, SyncResult};
pub use protocol::{
    AcceptedMutation, PullResponse, PushMutation, PushRequest, PushResponse, SyncConflict,
    SyncEntityType, SyncLogEntry, SyncOperation, SyncReport, SyncStatus,
};
pub use transport::{HttpSyncTransport, SyncTransport};
