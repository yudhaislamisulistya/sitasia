use std::sync::Arc;

use sitasia_core::lookup::MetadataLookupClient;
use tokio::sync::Mutex;

use crate::db::DesktopDb;
use crate::sync_client::SyncWorker;
use crate::watcher::WatchFolderHandle;

/// Shared desktop runtime state managed by Tauri and passed to Local Bridge.
#[derive(Clone)]
pub struct DesktopState {
    pub db: DesktopDb,
    pub lookup: MetadataLookupClient,
    pub sync_worker: SyncWorker,
    pub watcher: Arc<Mutex<Option<WatchFolderHandle>>>,
}

impl DesktopState {
    pub fn new(db: DesktopDb) -> Self {
        let sync_worker = SyncWorker::new(db.clone());
        Self {
            db,
            lookup: MetadataLookupClient::new(),
            sync_worker,
            watcher: Arc::new(Mutex::new(None)),
        }
    }
}
