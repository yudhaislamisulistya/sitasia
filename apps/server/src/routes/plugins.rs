use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use sitasia_core::plugins::{
    build_libreoffice_oxt_bytes, google_docs_bundle, render_word_manifest_xml,
    sanitize_plugin_origin, GoogleDocsBundle, WORD_ADDIN_CSS, WORD_ADDIN_HTML, WORD_ADDIN_ICON_128,
    WORD_ADDIN_ICON_32, WORD_ADDIN_ICON_64, WORD_ADDIN_JS, WORD_ADDIN_LOGO_SVG,
};

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct WordManifestQuery {
    pub origin: Option<String>,
}

fn is_loopback_host(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    for prefix in ["127.0.0.1", "localhost", "[::1]"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with(':') {
                return true;
            }
        }
    }
    false
}

fn resolve_request_origin(
    headers: &HeaderMap,
    trust_proxy: bool,
    origin_override: Option<&str>,
) -> ApiResult<String> {
    if let Some(raw) = origin_override.map(str::trim).filter(|s| !s.is_empty()) {
        return sanitize_plugin_origin(raw).map_err(ApiError::bad_request);
    }

    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("localhost:8080");

    let forwarded_proto = if trust_proxy {
        headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| s == "http" || s == "https")
    } else {
        None
    };

    let scheme = forwarded_proto.unwrap_or_else(|| {
        if is_loopback_host(host) {
            "http".to_string()
        } else {
            "https".to_string()
        }
    });

    sanitize_plugin_origin(&format!("{scheme}://{host}")).map_err(ApiError::bad_request)
}

fn static_asset(content_type: &'static str, body: &'static str) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        body,
    )
        .into_response()
}

async fn word_addin_redirect() -> Redirect {
    Redirect::temporary("/word-addin/index.html")
}

async fn word_addin_html() -> Response {
    static_asset("text/html; charset=utf-8", WORD_ADDIN_HTML)
}

async fn word_addin_css() -> Response {
    static_asset("text/css; charset=utf-8", WORD_ADDIN_CSS)
}

fn static_binary_asset(content_type: &'static str, body: &'static [u8]) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400")),
        ],
        body,
    )
        .into_response()
}

async fn word_addin_js() -> Response {
    static_asset("application/javascript; charset=utf-8", WORD_ADDIN_JS)
}

async fn word_addin_logo_svg() -> Response {
    static_asset("image/svg+xml; charset=utf-8", WORD_ADDIN_LOGO_SVG)
}

async fn word_addin_icon_32() -> Response {
    static_binary_asset("image/png", WORD_ADDIN_ICON_32)
}

async fn word_addin_icon_64() -> Response {
    static_binary_asset("image/png", WORD_ADDIN_ICON_64)
}

async fn word_addin_icon_128() -> Response {
    static_binary_asset("image/png", WORD_ADDIN_ICON_128)
}

async fn word_manifest_xml(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WordManifestQuery>,
) -> ApiResult<Response> {
    let origin = resolve_request_origin(
        &headers,
        state.config.trust_proxy_headers,
        q.origin.as_deref(),
    )?;
    let source_url = format!("{origin}/word-addin/index.html");
    let xml = render_word_manifest_xml(&source_url, env!("CARGO_PKG_VERSION"));
    Ok((
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/xml; charset=utf-8"),
            ),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static(r#"attachment; filename="sitasia-word-manifest.xml""#),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        xml,
    )
        .into_response())
}

async fn libreoffice_oxt() -> Response {
    let bytes = build_libreoffice_oxt_bytes();
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/vnd.openofficeorg.extension"),
            ),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static(r#"attachment; filename="sitasia-writer.oxt""#),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        bytes,
    )
        .into_response()
}

async fn google_docs_json() -> Json<GoogleDocsBundle> {
    Json(google_docs_bundle())
}

/// Public Word Add-in routes mounted at `/word-addin/...` so Office.js can frame the taskpane directly.
pub fn word_addin_router() -> Router<AppState> {
    Router::new()
        .route("/word-addin", get(word_addin_redirect))
        .route("/word-addin/", get(word_addin_redirect))
        .route("/word-addin/index.html", get(word_addin_html))
        .route("/word-addin/taskpane.css", get(word_addin_css))
        .route("/word-addin/taskpane.js", get(word_addin_js))
        .route("/word-addin/logo.svg", get(word_addin_logo_svg))
        .route("/word-addin/icon-32.png", get(word_addin_icon_32))
        .route("/word-addin/icon-64.png", get(word_addin_icon_64))
        .route("/word-addin/icon-128.png", get(word_addin_icon_128))
        .route("/word-addin/manifest.xml", get(word_manifest_xml))
}

/// Plugin download and bundle endpoints nested under `/api/v1`.
pub fn api_router() -> Router<AppState> {
    Router::new()
        .route("/plugins/word/manifest.xml", get(word_manifest_xml))
        .route("/plugins/libreoffice/sitasia-writer.oxt", get(libreoffice_oxt))
        .route("/plugins/google-docs", get(google_docs_json))
}
