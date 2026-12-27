use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sitasia_core::plugins::{
    build_libreoffice_oxt_bytes, google_docs_bundle, render_word_addin_html,
    render_word_manifest_xml, sanitize_plugin_origin, GoogleDocsBundle, WORD_ADDIN_CSS,
    WORD_ADDIN_ICON_128, WORD_ADDIN_ICON_32, WORD_ADDIN_ICON_64, WORD_ADDIN_JS,
    WORD_ADDIN_LOGO_SVG,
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
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store, no-cache, must-revalidate"),
            ),
            (header::PRAGMA, HeaderValue::from_static("no-cache")),
        ],
        body,
    )
        .into_response()
}

fn static_asset_owned(content_type: &'static str, body: String) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store, no-cache, must-revalidate"),
            ),
            (header::PRAGMA, HeaderValue::from_static("no-cache")),
        ],
        body,
    )
        .into_response()
}

async fn word_addin_redirect() -> Redirect {
    Redirect::temporary("/word-addin/index.html")
}

async fn word_addin_html() -> Response {
    static_asset_owned(
        "text/html; charset=utf-8",
        render_word_addin_html(env!("CARGO_PKG_VERSION")),
    )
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

const GITHUB_RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/yudhaislamisulistya/sitasia/releases/latest";
const GITHUB_RELEASES_LIST_URL: &str =
    "https://api.github.com/repos/yudhaislamisulistya/sitasia/releases?per_page=1";
const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/yudhaislamisulistya/sitasia/releases/download/";

#[derive(Debug, Serialize)]
struct UpdateInfoResponse {
    current_version: String,
    latest_version: String,
    update_available: bool,
    release_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    download_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    asset_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    published_at: Option<String>,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    Some((
        parts.next()?.parse::<u64>().ok()?,
        parts.next()?.parse::<u64>().ok()?,
        parts.next()?.parse::<u64>().ok()?,
    ))
}

async fn check_updates() -> ApiResult<Response> {
    let current = env!("CARGO_PKG_VERSION");
    let client = reqwest::Client::builder()
        .user_agent(format!("Sitasia-Server/{current}"))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| ApiError::internal(format!("HTTP client error: {e}")))?;

    let resp = client
        .get(GITHUB_RELEASES_LATEST_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await
        .map_err(|e| ApiError::internal(format!("Failed contacting GitHub Releases: {e}")))?;

    let root: Value = if resp.status().is_success() {
        resp.json()
            .await
            .map_err(|e| ApiError::internal(format!("Invalid GitHub release JSON: {e}")))?
    } else {
        let latest_status = resp.status();
        let fallback = client
            .get(GITHUB_RELEASES_LIST_URL)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .header(reqwest::header::CACHE_CONTROL, "no-cache")
            .send()
            .await
            .map_err(|e| {
                ApiError::internal(format!(
                    "GitHub Releases returned HTTP {latest_status} and fallback failed: {e}"
                ))
            })?;
        if !fallback.status().is_success() {
            return Err(ApiError::internal(format!(
                "GitHub Releases returned HTTP {latest_status} (fallback HTTP {})",
                fallback.status()
            )));
        }
        let arr: Vec<Value> = fallback
            .json()
            .await
            .map_err(|e| ApiError::internal(format!("Invalid GitHub releases list JSON: {e}")))?;
        arr.into_iter()
            .next()
            .ok_or_else(|| ApiError::not_found("No published GitHub releases found"))?
    };

    let tag_name = root
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::internal("GitHub release payload missing tag_name"))?;
    let latest_version = tag_name.trim_start_matches(['v', 'V']).to_string();
    let update_available = match (parse_semver(current), parse_semver(&latest_version)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    };
    let release_url = root
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or("https://github.com/yudhaislamisulistya/sitasia/releases")
        .to_string();
    let release_notes = root
        .get("body")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let chars: Vec<char> = s.chars().collect();
            if chars.len() <= 500 {
                s.to_string()
            } else {
                format!("{}…", chars[..499].iter().collect::<String>())
            }
        });
    let published_at = root
        .get("published_at")
        .and_then(Value::as_str)
        .map(str::to_string);

    let (asset_name, download_url) = root
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|assets| {
            assets.iter().find_map(|a| {
                let name = a.get("name").and_then(Value::as_str)?;
                let url = a.get("browser_download_url").and_then(Value::as_str)?;
                if url.starts_with(ALLOWED_DOWNLOAD_PREFIX)
                    && (name.ends_with(".dmg") || name.ends_with(".exe") || name.ends_with(".AppImage"))
                {
                    Some((name.to_string(), url.to_string()))
                } else {
                    None
                }
            })
        })
        .map(|(n, u)| (Some(n), Some(u)))
        .unwrap_or((None, None));

    let payload = UpdateInfoResponse {
        current_version: current.to_string(),
        latest_version,
        update_available,
        release_url,
        download_url,
        asset_name,
        release_notes,
        published_at,
    };

    Ok((
        StatusCode::OK,
        [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        Json(payload),
    )
        .into_response())
}

/// Plugin download and bundle endpoints nested under `/api/v1`.
pub fn api_router() -> Router<AppState> {
    Router::new()
        .route("/updates/check", get(check_updates))
        .route("/plugins/word/manifest.xml", get(word_manifest_xml))
        .route("/plugins/libreoffice/sitasia-writer.oxt", get(libreoffice_oxt))
        .route("/plugins/google-docs", get(google_docs_json))
}
