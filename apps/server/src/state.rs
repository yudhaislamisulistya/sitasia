use std::sync::Arc;

use sitasia_core::lookup::MetadataLookupClient;
use sqlx::PgPool;

use crate::config::Config;
use crate::middleware::RateLimiter;
use crate::storage::BlobStore;

/// Shared application state injected into Axum handlers and extractors.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub blobs: Arc<dyn BlobStore>,
    pub config: Arc<Config>,
    pub lookup: MetadataLookupClient,
    pub auth_rate_limiter: Arc<RateLimiter>,
    pub http_client: reqwest::Client,
}

impl AppState {
    pub fn new(pool: PgPool, blobs: Arc<dyn BlobStore>, config: Config) -> Self {
        let rate_limit = config.auth_rate_limit_per_min;
        Self {
            pool,
            blobs,
            config: Arc::new(config),
            lookup: MetadataLookupClient::new(),
            auth_rate_limiter: Arc::new(RateLimiter::new(rate_limit)),
            http_client: reqwest::Client::new(),
        }
    }
}
