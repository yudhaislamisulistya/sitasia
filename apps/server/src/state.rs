use std::sync::Arc;

use serde::Serialize;
use sitasia_core::lookup::MetadataLookupClient;
use sitasia_core::models::Annotation;
use sqlx::PgPool;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::config::Config;
use crate::middleware::RateLimiter;
use crate::storage::BlobStore;

/// Real-time annotation event broadcast to connected PDF Reader SSE clients.
#[derive(Debug, Clone, Serialize)]
pub struct AnnotationEvent {
    pub workspace_id: Uuid,
    pub attachment_id: Uuid,
    pub event_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annotation: Option<Annotation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_id: Option<Uuid>,
    pub actor_id: Uuid,
}

/// Shared application state injected into Axum handlers and extractors.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub blobs: Arc<dyn BlobStore>,
    pub config: Arc<Config>,
    pub lookup: MetadataLookupClient,
    pub auth_rate_limiter: Arc<RateLimiter>,
    pub http_client: reqwest::Client,
    pub annotation_tx: broadcast::Sender<AnnotationEvent>,
}

impl AppState {
    pub fn new(pool: PgPool, blobs: Arc<dyn BlobStore>, config: Config) -> Self {
        let rate_limit = config.auth_rate_limit_per_min;
        let (annotation_tx, _) = broadcast::channel(256);
        Self {
            pool,
            blobs,
            config: Arc::new(config),
            lookup: MetadataLookupClient::new(),
            auth_rate_limiter: Arc::new(RateLimiter::new(rate_limit)),
            http_client: reqwest::Client::new(),
            annotation_tx,
        }
    }
}
