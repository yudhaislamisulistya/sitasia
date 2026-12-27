use std::net::SocketAddr;

use axum::extract::{Query, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sitasia_core::citation::{CitationFormat, CitationMode};
use sitasia_core::lookup::MetadataLookupClient;
use sitasia_core::models::{
    format_pdf_filename, Author, Item, ItemDraft, ItemType, DEFAULT_PDF_FILENAME_TEMPLATE,
};
use sitasia_core::plugins::{
    build_libreoffice_oxt_bytes, google_docs_bundle, render_word_manifest_xml,
    render_word_addin_html, sanitize_plugin_origin, GoogleDocsBundle,
    DEFAULT_DESKTOP_BRIDGE_ORIGIN, WORD_ADDIN_CSS, WORD_ADDIN_ICON_128, WORD_ADDIN_ICON_32,
    WORD_ADDIN_ICON_64, WORD_ADDIN_JS, WORD_ADDIN_LOGO_SVG,
};
use tokio::net::TcpListener;
use tower_http::cors::{AllowOrigin, CorsLayer};
use uuid::Uuid;

use crate::db::{CitationClusterItemInput, DesktopDb, FormatCitationsInput, SearchParams};

pub const DEFAULT_BRIDGE_PORT: u16 = 23119;

async fn ping() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "sitasia-desktop-bridge",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

async fn default_workspace_id(db: &DesktopDb) -> Result<Uuid, (StatusCode, String)> {
    let workspaces = db
        .list_workspaces()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    workspaces
        .first()
        .map(|w| w.id)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "No local workspace".to_string()))
}

async fn list_workspaces(State(db): State<DesktopDb>) -> Result<Json<Value>, (StatusCode, String)> {
    let list = db
        .list_workspaces()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::to_value(list).unwrap_or(json!([]))))
}

#[derive(Debug, Deserialize)]
struct CollectionsQuery {
    workspace_id: Option<Uuid>,
}

async fn list_collections(
    State(db): State<DesktopDb>,
    Query(q): Query<CollectionsQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let wid = match q.workspace_id {
        Some(id) => id,
        None => default_workspace_id(&db).await?,
    };
    let list = db
        .list_collections(wid)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::to_value(list).unwrap_or(json!([]))))
}

#[derive(Debug, Deserialize)]
pub struct ConnectorSaveRequest {
    pub workspace_id: Option<Uuid>,
    pub collection_id: Option<Uuid>,
    pub item_type: Option<String>,
    pub title: String,
    pub authors: Option<Vec<Author>>,
    pub year: Option<i32>,
    pub venue: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub doi: Option<String>,
    pub isbn: Option<String>,
    pub arxiv_id: Option<String>,
    pub url: Option<String>,
    pub abstract_text: Option<String>,
    pub auto_fetch_oa_pdf: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct ConnectorSaveResponse {
    pub item: Item,
    pub deduplicated: bool,
}

async fn connector_save(
    State(db): State<DesktopDb>,
    Json(req): Json<ConnectorSaveRequest>,
) -> Result<(StatusCode, Json<ConnectorSaveResponse>), (StatusCode, String)> {
    let wid = match req.workspace_id {
        Some(id) => id,
        None => default_workspace_id(&db).await?,
    };

    if let Some(doi) = req.doi.as_deref().filter(|s| !s.trim().is_empty()) {
        if let Ok(Some(existing)) = db.find_item_by_doi(wid, doi).await {
            if let Some(cid) = req.collection_id {
                let _ = db.add_item_to_collection(wid, cid, existing.id).await;
            }
            return Ok((
                StatusCode::OK,
                Json(ConnectorSaveResponse {
                    item: existing,
                    deduplicated: true,
                }),
            ));
        }
    }

    let draft = ItemDraft {
        item_type: req
            .item_type
            .as_deref()
            .map(ItemType::from_csl_str)
            .unwrap_or(ItemType::ArticleJournal),
        title: req.title,
        authors: req.authors.unwrap_or_default(),
        year: req.year,
        venue: req.venue,
        volume: req.volume,
        issue: req.issue,
        pages: req.pages,
        doi: req.doi,
        isbn: req.isbn,
        arxiv_id: req.arxiv_id,
        url: req.url,
        abstract_text: req.abstract_text,
        ..Default::default()
    };

    let item = db
        .create_item(wid, draft)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    if let Some(cid) = req.collection_id {
        let _ = db.add_item_to_collection(wid, cid, item.id).await;
    }

    if req.auto_fetch_oa_pdf.unwrap_or(false)
        && (item.doi.as_deref().is_some_and(|s| !s.trim().is_empty())
            || item
                .arxiv_id
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()))
    {
        let bg_db = db.clone();
        let bg_item = item.clone();
        tokio::spawn(async move {
            let client = MetadataLookupClient::new();
            if let Ok(Some(cand)) = client
                .find_open_access_pdf(bg_item.doi.as_deref(), bg_item.arxiv_id.as_deref())
                .await
            {
                if let Ok(bytes) = client
                    .download_open_access_pdf(&cand, 50 * 1024 * 1024)
                    .await
                {
                    let name = format_pdf_filename(
                        DEFAULT_PDF_FILENAME_TEMPLATE,
                        &bg_item.authors,
                        bg_item.year,
                        &bg_item.title,
                        bg_item.venue.as_deref(),
                    );
                    let _ = bg_db
                        .upload_attachment(
                            wid,
                            bg_item.id,
                            name,
                            "application/pdf".to_string(),
                            bytes,
                        )
                        .await;
                }
            }
        });
    }

    Ok((
        StatusCode::CREATED,
        Json(ConnectorSaveResponse {
            item,
            deduplicated: false,
        }),
    ))
}

#[derive(Debug, Deserialize)]
struct CiteSearchQuery {
    workspace_id: Option<Uuid>,
    collection_id: Option<Uuid>,
    q: Option<String>,
    limit: Option<i64>,
}

async fn cite_search(
    State(db): State<DesktopDb>,
    Query(q): Query<CiteSearchQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let wid = match q.workspace_id {
        Some(id) => id,
        None => default_workspace_id(&db).await?,
    };
    let res = db
        .search_items(
            wid,
            SearchParams {
                q: q.q.unwrap_or_default(),
                collection_id: q.collection_id,
                tag_id: None,
                year_from: None,
                year_to: None,
                limit: q.limit.or(Some(25)),
                offset: Some(0),
            },
        )
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::to_value(res).unwrap_or(json!({}))))
}

#[derive(Debug, Deserialize)]
struct CiteStylesQuery {
    workspace_id: Option<Uuid>,
}

async fn list_cite_styles(
    State(db): State<DesktopDb>,
    Query(q): Query<CiteStylesQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let wid = match q.workspace_id {
        Some(id) => Some(id),
        None => default_workspace_id(&db).await.ok(),
    };
    let styles = db
        .list_styles(wid)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::to_value(styles).unwrap_or(json!([]))))
}

#[derive(Debug, Deserialize)]
struct CiteFormatRequest {
    workspace_id: Option<Uuid>,
    #[serde(default)]
    item_ids: Vec<Uuid>,
    #[serde(default)]
    clusters: Option<Vec<Vec<CitationClusterItemInput>>>,
    #[serde(default)]
    locale: Option<String>,
    style: Option<String>,
    mode: Option<CitationMode>,
    format: Option<CitationFormat>,
}

async fn cite_format(
    State(db): State<DesktopDb>,
    Json(req): Json<CiteFormatRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let res = db
        .format_citations(FormatCitationsInput {
            workspace_id: req.workspace_id,
            item_ids: req.item_ids,
            clusters: req.clusters,
            locale: req.locale,
            style: req.style.unwrap_or_else(|| "apa".to_string()),
            mode: req.mode,
            format: req.format,
        })
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::to_value(res).unwrap_or(json!({}))))
}

fn is_allowed_bridge_origin(origin: &str) -> bool {
    let lower = origin.trim().to_ascii_lowercase();
    if lower.starts_with("chrome-extension://")
        || lower.starts_with("moz-extension://")
        || lower.starts_with("safari-web-extension://")
        || lower == "tauri://localhost"
        || lower == "http://tauri.localhost"
        || lower == "https://tauri.localhost"
    {
        return true;
    }

    for prefix in [
        "http://localhost",
        "http://127.0.0.1",
        "https://localhost",
        "https://127.0.0.1",
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.is_empty()
                || (rest.starts_with(':')
                    && rest[1..].bytes().all(|b| b.is_ascii_digit())
                    && rest.len() > 1)
            {
                return true;
            }
        }
    }
    false
}

fn static_plugin_asset(content_type: &'static str, body: &'static str) -> Response {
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

fn static_plugin_asset_owned(content_type: &'static str, body: String) -> Response {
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
    static_plugin_asset_owned(
        "text/html; charset=utf-8",
        render_word_addin_html(env!("CARGO_PKG_VERSION")),
    )
}

async fn word_addin_css() -> Response {
    static_plugin_asset("text/css; charset=utf-8", WORD_ADDIN_CSS)
}

fn static_plugin_binary_asset(content_type: &'static str, body: &'static [u8]) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=86400"),
            ),
        ],
        body,
    )
        .into_response()
}

async fn word_addin_js() -> Response {
    static_plugin_asset("application/javascript; charset=utf-8", WORD_ADDIN_JS)
}

async fn word_addin_logo_svg() -> Response {
    static_plugin_asset("image/svg+xml; charset=utf-8", WORD_ADDIN_LOGO_SVG)
}

async fn word_addin_icon_32() -> Response {
    static_plugin_binary_asset("image/png", WORD_ADDIN_ICON_32)
}

async fn word_addin_icon_64() -> Response {
    static_plugin_binary_asset("image/png", WORD_ADDIN_ICON_64)
}

async fn word_addin_icon_128() -> Response {
    static_plugin_binary_asset("image/png", WORD_ADDIN_ICON_128)
}

#[derive(Debug, Deserialize)]
struct WordManifestQuery {
    origin: Option<String>,
}

async fn word_addin_manifest(
    Query(q): Query<WordManifestQuery>,
) -> Result<Response, (StatusCode, String)> {
    let origin = match q.origin.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => sanitize_plugin_origin(raw).map_err(|e| (StatusCode::BAD_REQUEST, e))?,
        None => DEFAULT_DESKTOP_BRIDGE_ORIGIN.to_string(),
    };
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

async fn libreoffice_oxt_download() -> Response {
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

async fn google_docs_bundle_handler() -> Json<GoogleDocsBundle> {
    Json(google_docs_bundle())
}

/// Build the Axum router for the local loopback bridge (`127.0.0.1:23119`).
pub fn build_bridge_router(db: DesktopDb) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _| {
            origin
                .to_str()
                .map(is_allowed_bridge_origin)
                .unwrap_or(false)
        }))
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION, header::ACCEPT]);

    Router::new()
        .route("/ping", get(ping))
        .route("/workspaces", get(list_workspaces))
        .route("/collections", get(list_collections))
        .route("/connector/save", post(connector_save))
        .route("/cite/styles", get(list_cite_styles))
        .route("/cite/search", get(cite_search))
        .route("/cite/format", post(cite_format))
        .route("/word-addin", get(word_addin_redirect))
        .route("/word-addin/", get(word_addin_redirect))
        .route("/word-addin/index.html", get(word_addin_html))
        .route("/word-addin/taskpane.css", get(word_addin_css))
        .route("/word-addin/taskpane.js", get(word_addin_js))
        .route("/word-addin/logo.svg", get(word_addin_logo_svg))
        .route("/word-addin/icon-32.png", get(word_addin_icon_32))
        .route("/word-addin/icon-64.png", get(word_addin_icon_64))
        .route("/word-addin/icon-128.png", get(word_addin_icon_128))
        .route("/word-addin/manifest.xml", get(word_addin_manifest))
        .route("/plugins/sitasia-writer.oxt", get(libreoffice_oxt_download))
        .route("/plugins/google-docs", get(google_docs_bundle_handler))
        .layer(cors)
        .with_state(db)
}

/// Start the loopback bridge server on `127.0.0.1:{port}` in a background Tokio task.
pub async fn spawn_bridge_server(db: DesktopDb, port: u16) -> Result<(), std::io::Error> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr).await?;
    let router = build_bridge_router(db);
    tokio::spawn(async move {
        tracing::info!("Sitasia Local Bridge listening on http://{addr}");
        if let Err(err) = axum::serve(listener, router).await {
            tracing::error!("Local Bridge stopped: {err}");
        }
    });
    Ok(())
}
