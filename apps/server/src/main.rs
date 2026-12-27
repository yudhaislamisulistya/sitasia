use std::net::SocketAddr;
use std::sync::Arc;

use sitasia_server::config::{Config, StorageBackend};
use sitasia_server::storage::local_fs::LocalFsBlobStore;
use sitasia_server::storage::s3::S3BlobStore;
use sitasia_server::storage::BlobStore;
use sitasia_server::{build_router, run_migrations, AppState};
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,sitasia_server=debug,tower_http=info")),
        )
        .init();

    let config = match Config::from_env() {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::error!("Configuration error: {err}");
            std::process::exit(1);
        }
    };

    tracing::info!("Connecting to PostgreSQL...");
    let pool = match PgPoolOptions::new()
        .max_connections(16)
        .connect(&config.database_url)
        .await
    {
        Ok(pool) => pool,
        Err(err) => {
            tracing::error!("Failed to connect to PostgreSQL: {err}");
            std::process::exit(1);
        }
    };

    tracing::info!("Running database migrations...");
    if let Err(err) = run_migrations(&pool).await {
        tracing::error!("Database migration failed: {err}");
        std::process::exit(1);
    }

    let blobs: Arc<dyn BlobStore> = match &config.storage {
        StorageBackend::Local { path } => match LocalFsBlobStore::new(path.clone()).await {
            Ok(store) => {
                tracing::info!("Using local filesystem blob store at {}", path.display());
                Arc::new(store)
            }
            Err(err) => {
                tracing::error!("Failed to initialize local blob store: {err:?}");
                std::process::exit(1);
            }
        },
        StorageBackend::S3 {
            endpoint,
            region,
            bucket,
            access_key,
            secret_key,
        } => match S3BlobStore::new(
            endpoint.clone(),
            region.clone(),
            bucket.clone(),
            access_key.clone(),
            secret_key.clone(),
        ) {
            Ok(store) => {
                tracing::info!("Using S3 blob store at {endpoint}/{bucket}");
                Arc::new(store)
            }
            Err(err) => {
                tracing::error!("Failed to initialize S3 blob store: {err:?}");
                std::process::exit(1);
            }
        },
    };

    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    let state = AppState::new(pool, blobs, config);
    let app = build_router(state).into_make_service_with_connect_info::<SocketAddr>();

    let listener = match TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(err) => {
            tracing::error!("Failed to bind {addr}: {err}");
            std::process::exit(1);
        }
    };

    tracing::info!("Sitasia server listening on http://{addr}");
    if let Err(err) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        tracing::error!("Server error: {err}");
        std::process::exit(1);
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Shutdown signal received, draining connections...");
}
