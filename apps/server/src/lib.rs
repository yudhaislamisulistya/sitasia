//! Sitasia self-hosted HTTP server library.

pub mod auth;
pub mod config;
pub mod error;
pub mod middleware;
pub mod routes;
pub mod state;
pub mod storage;

pub use config::{Config, StorageBackend};
pub use routes::build_router;
pub use state::AppState;

use sqlx::PgPool;

/// Run embedded SQLx PostgreSQL migrations.
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("./migrations").run(pool).await
}
