use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{header, HeaderName, HeaderValue, Method};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use tower::ServiceBuilder;
use tower_http::cors::{Any, CorsLayer};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::auth;
use crate::state::AppState;

pub mod ai;
pub mod annotations;
pub mod attachments;
pub mod citations;
pub mod collections;
pub mod items;
pub mod lookup;
pub mod notes;
pub mod plugins;
pub mod search;
pub mod sync;
pub mod tags;
pub mod workspaces;

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "sitasia-server",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn security_headers(req: Request, next: Next) -> Response {
    let allow_framing = req.uri().path().starts_with("/word-addin");
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if !allow_framing {
        headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    }
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    resp
}

fn build_cors(allowed_origins: &[String]) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::PUT,
            Method::DELETE,
            Method::HEAD,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::RANGE,
            header::HeaderName::from_static("x-api-key"),
        ])
        .expose_headers([
            header::CONTENT_RANGE,
            header::ACCEPT_RANGES,
            header::ETAG,
            header::CONTENT_LENGTH,
            header::HeaderName::from_static("x-request-id"),
        ]);

    if allowed_origins.is_empty() {
        // Strict same-origin default when CORS_ALLOWED_ORIGINS is not configured.
        base
    } else if allowed_origins.iter().any(|o| o.trim() == "*") {
        base.allow_origin(Any)
    } else {
        let origins: Vec<HeaderValue> = allowed_origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        base.allow_origin(origins)
    }
}

/// Assemble the full Axum router with `/api/v1/...` endpoints, middleware, and
/// optional static SPA hosting.
pub fn build_router(state: AppState) -> Router {
    let api_v1 = Router::new()
        .route("/health", get(health))
        .merge(auth::router())
        .merge(workspaces::router())
        .merge(items::router())
        .merge(lookup::router())
        .merge(collections::router())
        .merge(tags::router())
        .merge(attachments::router())
        .merge(annotations::router())
        .merge(notes::router())
        .merge(citations::router())
        .merge(search::router())
        .merge(sync::router())
        .merge(ai::router())
        .merge(plugins::api_router());

    let body_limit = state.config.max_upload_bytes.saturating_add(1024 * 1024);
    let cors = build_cors(&state.config.cors_allowed_origins);
    let static_dir = state.config.static_dir.clone();

    let mut router = Router::new()
        .merge(plugins::word_addin_router())
        .nest("/api/v1", api_v1)
        .layer(DefaultBodyLimit::max(body_limit))
        .layer(
            ServiceBuilder::new()
                .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
                .layer(PropagateRequestIdLayer::x_request_id())
                .layer(TraceLayer::new_for_http())
                .layer(cors),
        )
        .layer(middleware::from_fn(security_headers))
        .with_state(state);

    if let Some(dir) = static_dir {
        let index = dir.join("index.html");
        if dir.exists() && index.exists() {
            let serve = ServeDir::new(dir).fallback(ServeFile::new(index));
            router = router.fallback_service(serve);
        }
    }

    router
}
