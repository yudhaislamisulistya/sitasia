use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use http::{header, Method, Request, StatusCode};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream, StringFormat};
use serde_json::{json, Value};
use sitasia_core::models::{Author, ItemDraft, ItemType};
use sitasia_desktop_lib::bridge::build_bridge_router;
use sitasia_desktop_lib::db::{CreateNoteInput, DesktopDb, SearchParams};
use sitasia_desktop_lib::sync_client::{SqliteSyncStore, SyncWorker};
use sitasia_desktop_lib::watcher::{export_workspace_bibtex_to_file, import_pdf_path};
use sitasia_sync::{
    AcceptedMutation, ConflictStrategy, PullResponse, PushRequest, PushResponse, SyncConflict,
    SyncEngine, SyncLogEntry, SyncResult, SyncTransport,
};
use tower::ServiceExt;
use uuid::Uuid;

fn build_test_pdf(text: &str, title: &str) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
            Operation::new(
                "Tj",
                vec![Object::String(text.as_bytes().to_vec(), StringFormat::Literal)],
            ),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => content_id,
        "Resources" => resources_id,
    });
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => vec![page_id.into()],
        "Count" => 1,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    let info_id = doc.add_object(dictionary! {
        "Title" => Object::String(title.as_bytes().to_vec(), StringFormat::Literal),
    });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set("Info", info_id);

    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

#[derive(Default)]
struct InMemoryRemoteInner {
    rev: i64,
    log: Vec<SyncLogEntry>,
    items: HashMap<Uuid, (i32, Value)>,
}

#[derive(Clone, Default)]
struct InMemoryRemote(Arc<Mutex<InMemoryRemoteInner>>);

#[async_trait]
impl SyncTransport for InMemoryRemote {
    async fn pull(&self, _wid: Uuid, since: i64, limit: usize) -> SyncResult<PullResponse> {
        let inner = self.0.lock().unwrap();
        let changes: Vec<SyncLogEntry> = inner
            .log
            .iter()
            .filter(|e| e.revision > since)
            .take(limit)
            .cloned()
            .collect();
        Ok(PullResponse {
            current_revision: inner.rev,
            has_more: false,
            changes,
        })
    }

    async fn push(&self, _wid: Uuid, req: PushRequest) -> SyncResult<PushResponse> {
        let mut inner = self.0.lock().unwrap();
        let mut accepted = Vec::new();
        let mut conflicts = Vec::new();
        for m in req.mutations {
            if let Some((ver, payload)) = inner.items.get(&m.entity_id) {
                if *ver != m.base_version {
                    conflicts.push(SyncConflict {
                        entity_type: m.entity_type,
                        entity_id: m.entity_id,
                        base_version: m.base_version,
                        server_version: *ver,
                        server_payload: payload.clone(),
                        reason: "Version mismatch".to_string(),
                    });
                    continue;
                }
            }
            inner.rev += 1;
            let next_ver = m.base_version + 1;
            let mut val = m.payload_json.clone();
            if let Value::Object(ref mut map) = val {
                map.insert("version".to_string(), Value::from(next_ver));
            }
            inner.items.insert(m.entity_id, (next_ver, val));
            accepted.push(AcceptedMutation {
                entity_type: m.entity_type,
                entity_id: m.entity_id,
                version: next_ver,
                revision: inner.rev,
            });
        }
        Ok(PushResponse {
            current_revision: inner.rev,
            accepted,
            conflicts,
        })
    }

    async fn blob_exists(&self, _sha256: &str) -> SyncResult<bool> {
        Ok(true)
    }
}

#[tokio::test]
async fn sqlite_fts5_watcher_auto_bib_bridge_and_two_way_sync() {
    let dir = tempfile::tempdir().unwrap();
    let db = DesktopDb::open(dir.path()).await.unwrap();
    let workspaces = db.list_workspaces().await.unwrap();
    assert_eq!(workspaces.len(), 1);
    let wid = workspaces[0].id;

    // 1. Create item + note + PDF attachment and verify FTS5 matches all three
    let item = db
        .create_item(
            wid,
            ItemDraft {
                item_type: ItemType::ArticleJournal,
                title: "Deep Learning Foundations".to_string(),
                authors: vec![Author::person("LeCun", Some("Yann".to_string()))],
                year: Some(2015),
                venue: Some("Nature".to_string()),
                doi: Some("10.1038/nature14539".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

    db.create_note(
        wid,
        CreateNoteInput {
            item_id: Some(item.id),
            title: "Architecture note".to_string(),
            content_md: "UniqueDesktopNoteToken backprop notes".to_string(),
        },
    )
    .await
    .unwrap();

    let before_pdf = db
        .list_items(wid, Default::default())
        .await
        .unwrap();
    assert_eq!(before_pdf.len(), 1);
    assert_eq!(before_pdf[0].has_pdf, Some(false));

    let pdf_bytes = build_test_pdf(
        "UniqueDesktopPdfToken DOI: 10.1038/nature14539",
        "Deep Learning Foundations",
    );
    let upload = db
        .upload_attachment(
            wid,
            item.id,
            "lecun2015.pdf".to_string(),
            "application/pdf".to_string(),
            pdf_bytes,
        )
        .await
        .unwrap();
    assert!(!upload.deduplicated);
    assert_eq!(upload.detected_doi.as_deref(), Some("10.1038/nature14539"));

    let after_pdf = db
        .list_items(wid, Default::default())
        .await
        .unwrap();
    assert_eq!(after_pdf.len(), 1);
    assert_eq!(after_pdf[0].has_pdf, Some(true));

    let search_title = db
        .search_items(
            wid,
            SearchParams {
                q: "Foundations".to_string(),
                collection_id: None,
                tag_id: None,
                year_from: None,
                year_to: None,
                limit: Some(10),
                offset: Some(0),
            },
        )
        .await
        .unwrap();
    assert_eq!(search_title.hits.len(), 1);
    assert!(search_title.hits[0].matched_sources.contains(&"item".to_string()));

    let search_note = db
        .search_items(
            wid,
            SearchParams {
                q: "UniqueDesktopNoteToken".to_string(),
                collection_id: None,
                tag_id: None,
                year_from: None,
                year_to: None,
                limit: Some(10),
                offset: Some(0),
            },
        )
        .await
        .unwrap();
    assert_eq!(search_note.hits.len(), 1);
    assert!(search_note.hits[0].matched_sources.contains(&"note".to_string()));

    let search_pdf = db
        .search_items(
            wid,
            SearchParams {
                q: "UniqueDesktopPdfToken".to_string(),
                collection_id: None,
                tag_id: None,
                year_from: None,
                year_to: None,
                limit: Some(10),
                offset: Some(0),
            },
        )
        .await
        .unwrap();
    assert_eq!(search_pdf.hits.len(), 1);
    assert!(search_pdf.hits[0].matched_sources.contains(&"attachment".to_string()));

    // 2. Watch folder PDF import (with SHA-256 skip on duplicate) & Auto-Export .bib
    let watched_pdf_path = dir.path().join("dropped.pdf");
    let new_pdf = build_test_pdf("Quantum transformer paper DOI: 10.1145/1234567.8901234", "Quantum Transformers");
    std::fs::write(&watched_pdf_path, &new_pdf).unwrap();

    let imported = import_pdf_path(&db, wid, &watched_pdf_path).await.unwrap();
    assert!(imported.is_some());
    assert_eq!(imported.as_ref().unwrap().title, "Quantum Transformers");
    // Re-importing identical file is skipped via SHA-256 check
    assert!(import_pdf_path(&db, wid, &watched_pdf_path).await.unwrap().is_none());

    let bib_path = dir.path().join("references.bib");
    let exported_count = export_workspace_bibtex_to_file(&db, wid, &bib_path).await.unwrap();
    assert!(exported_count >= 2);
    let bib_content = std::fs::read_to_string(&bib_path).unwrap();
    assert!(bib_content.contains("Deep Learning Foundations"));
    assert!(bib_content.contains("Quantum Transformers"));

    // 3. Local Bridge endpoints (127.0.0.1:23119 router)
    let bridge = build_bridge_router(db.clone());
    let ping_resp = bridge
        .clone()
        .oneshot(Request::builder().uri("/ping").body(axum::body::Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(ping_resp.status(), StatusCode::OK);

    let save_req = Request::builder()
        .method(Method::POST)
        .uri("/connector/save")
        .header(header::CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(
            json!({
                "title": "Attention Is All You Need",
                "authors": [{"given": "Ashish", "family": "Vaswani"}],
                "year": 2017,
                "venue": "NeurIPS",
                "doi": "10.48550/arxiv.1706.03762"
            })
            .to_string(),
        ))
        .unwrap();
    let save_resp = bridge.clone().oneshot(save_req).await.unwrap();
    assert_eq!(save_resp.status(), StatusCode::CREATED);

    let cite_req = Request::builder()
        .method(Method::POST)
        .uri("/cite/format")
        .header(header::CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(
            json!({ "item_ids": [item.id], "style": "ieee" }).to_string(),
        ))
        .unwrap();
    let cite_resp = bridge.clone().oneshot(cite_req).await.unwrap();
    assert_eq!(cite_resp.status(), StatusCode::OK);
    let cite_bytes = axum::body::to_bytes(cite_resp.into_body(), 1024 * 1024).await.unwrap();
    let cite_json: Value = serde_json::from_slice(&cite_bytes).unwrap();
    assert_eq!(cite_json["in_text"][0], "[1]");

    // 4. Full two-way delta sync cycle via SqliteSyncStore + SyncEngine
    let remote = InMemoryRemote::default();
    let remote_item = ItemDraft {
        item_type: ItemType::Book,
        title: "Remote Synced Handbook".to_string(),
        authors: vec![Author::person("Knuth", Some("Donald".to_string()))],
        year: Some(1997),
        ..Default::default()
    }
    .into_item(wid, None);

    {
        let mut r = remote.0.lock().unwrap();
        r.rev = 1;
        r.log.push(SyncLogEntry {
            revision: 1,
            entity_type: "item".to_string(),
            entity_id: remote_item.id,
            operation: "upsert".to_string(),
            payload_json: serde_json::to_value(&remote_item).unwrap(),
            created_at: Utc::now(),
        });
    }

    let engine = SyncEngine::new(
        SqliteSyncStore { db: db.clone() },
        remote.clone(),
        ConflictStrategy::MergeFields,
    );
    let report = engine.sync_once(wid).await.unwrap();
    assert_eq!(report.pulled, 1);
    assert!(report.pushed >= 3);
    assert_eq!(db.count_pending_outbox(wid).await.unwrap(), 0);
    assert_eq!(
        db.get_item(wid, remote_item.id).await.unwrap().title,
        "Remote Synced Handbook"
    );
}

#[test]
fn sync_background_loop_safe_outside_tokio_runtime() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = tauri::async_runtime::block_on(DesktopDb::open(dir.path())).expect("open db");
    let worker = SyncWorker::new(db);

    // Mirror Tauri's synchronous `.setup()` closure running on a non-Tokio thread.
    std::thread::spawn(move || {
        worker.spawn_background_loop(300);
    })
    .join()
    .expect("spawn_background_loop must not panic outside a Tokio runtime");
}

#[test]
fn updater_semver_and_platform_asset_matching() {
    use sitasia_desktop_lib::updater::{
        is_newer_version, parse_github_release_json, parse_semver, select_platform_asset,
    };

    assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
    assert_eq!(parse_semver("1.4.3-beta.1"), Some((1, 4, 3)));
    assert!(is_newer_version("0.1.1", "0.2.0"));
    assert!(!is_newer_version("0.2.0", "0.1.9"));
    assert!(!is_newer_version("0.1.1", "0.1.1"));

    let release_json = r#"{
        "tag_name": "v0.2.0",
        "html_url": "https://github.com/yudhaislamisulistya/sitasia/releases/tag/v0.2.0",
        "published_at": "2026-12-27T10:00:00Z",
        "body": "Sitasia v0.2.0 release notes",
        "assets": [
            {
                "name": "Sitasia_0.2.0_aarch64.dmg",
                "browser_download_url": "https://github.com/yudhaislamisulistya/sitasia/releases/download/v0.2.0/Sitasia_0.2.0_aarch64.dmg"
            },
            {
                "name": "Sitasia_0.2.0_x64-setup.exe",
                "browser_download_url": "https://github.com/yudhaislamisulistya/sitasia/releases/download/v0.2.0/Sitasia_0.2.0_x64-setup.exe"
            },
            {
                "name": "Sitasia_0.2.0_amd64.AppImage",
                "browser_download_url": "https://github.com/yudhaislamisulistya/sitasia/releases/download/v0.2.0/Sitasia_0.2.0_amd64.AppImage"
            },
            {
                "name": "evil.dmg",
                "browser_download_url": "https://evil.example.com/evil.dmg"
            }
        ]
    }"#;

    let mac = parse_github_release_json(release_json, "0.1.1", "macos", "aarch64").unwrap();
    assert!(mac.update_available);
    assert_eq!(mac.latest_version, "0.2.0");
    assert_eq!(mac.asset_name.as_deref(), Some("Sitasia_0.2.0_aarch64.dmg"));

    let win = parse_github_release_json(release_json, "0.1.1", "windows", "x86_64").unwrap();
    assert_eq!(win.asset_name.as_deref(), Some("Sitasia_0.2.0_x64-setup.exe"));

    let linux = parse_github_release_json(release_json, "0.1.1", "linux", "x86_64").unwrap();
    assert_eq!(linux.asset_name.as_deref(), Some("Sitasia_0.2.0_amd64.AppImage"));

    // Untrusted download origin is rejected
    let evil = vec![serde_json::json!({
        "name": "Sitasia_9.9.9_aarch64.dmg",
        "browser_download_url": "https://evil.example.com/Sitasia_9.9.9_aarch64.dmg"
    })];
    assert!(select_platform_asset(&evil, "macos", "aarch64").is_none());
}

#[tokio::test]
async fn bridge_hosts_word_addin_and_plugin_downloads() {
    use axum::body::{to_bytes, Body};

    let dir = tempfile::tempdir().expect("tempdir");
    let db = DesktopDb::open(dir.path()).await.expect("open db");
    let router = build_bridge_router(db);

    let html_resp = router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/word-addin/index.html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(html_resp.status(), StatusCode::OK);
    let cache_ctrl = html_resp
        .headers()
        .get(axum::http::header::CACHE_CONTROL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(cache_ctrl.contains("no-store"));
    let html = to_bytes(html_resp.into_body(), 1024 * 1024).await.unwrap();
    let html_str = String::from_utf8_lossy(&html);
    assert!(html_str.contains("Sitasia Cite"));
    assert!(html_str.contains("sitasia-version"));
    assert!(html_str.contains("./taskpane.js?v="));
    assert!(html_str.contains("./taskpane.css?v="));

    let manifest_resp = router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/word-addin/manifest.xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(manifest_resp.status(), StatusCode::OK);
    let manifest = to_bytes(manifest_resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&manifest)
        .contains("http://127.0.0.1:23119/word-addin/index.html"));

    let oxt_resp = router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/plugins/sitasia-writer.oxt")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(oxt_resp.status(), StatusCode::OK);
    let oxt = to_bytes(oxt_resp.into_body(), 5 * 1024 * 1024).await.unwrap();
    assert!(oxt.starts_with(b"PK\x03\x04"));
}

#[test]
fn plugin_installer_word_and_oxt_files() {
    use sitasia_desktop_lib::plugin_installer::{
        get_plugin_install_status_with, install_libreoffice_plugin_with, install_word_plugin_with,
        resolve_word_manifest_path, uninstall_word_plugin_with,
    };

    let home = tempfile::tempdir().expect("home tempdir");
    let data = tempfile::tempdir().expect("data tempdir");

    // macOS sideload path uses Microsoft Word container wef directory.
    let mac_path = resolve_word_manifest_path("macos", Some(home.path()), data.path());
    assert!(mac_path
        .to_string_lossy()
        .ends_with("Library/Containers/com.microsoft.Word/Data/Documents/wef/sitasia-word-manifest.xml"));

    // Install with default Desktop Bridge origin.
    let installed = install_word_plugin_with("macos", Some(home.path()), data.path(), None)
        .expect("install word plugin");
    assert!(installed.ok && installed.installed);
    assert_eq!(
        installed.source_url.as_deref(),
        Some("http://127.0.0.1:23119/word-addin/index.html")
    );

    let status = get_plugin_install_status_with("macos", Some(home.path()), data.path(), None);
    assert!(status.word_installed);
    assert!(status.word_auto_sideload_supported);
    assert_eq!(
        status.word_source_url.as_deref(),
        Some("http://127.0.0.1:23119/word-addin/index.html")
    );

    // Re-install with custom HTTPS self-hosted server origin.
    let custom = install_word_plugin_with(
        "macos",
        Some(home.path()),
        data.path(),
        Some("https://sitasia.campus.edu/"),
    )
    .expect("install word plugin with server origin");
    assert_eq!(
        custom.source_url.as_deref(),
        Some("https://sitasia.campus.edu/word-addin/index.html")
    );
    assert!(install_word_plugin_with(
        "macos",
        Some(home.path()),
        data.path(),
        Some("javascript:alert(1)"),
    )
    .is_err());

    // Uninstall removes manifest cleanly.
    let removed = uninstall_word_plugin_with("macos", Some(home.path()), data.path())
        .expect("uninstall word plugin");
    assert!(removed.ok && !removed.installed);
    assert!(!mac_path.exists());

    // LibreOffice .oxt saved cleanly even when unopkg is absent.
    let lo_res = install_libreoffice_plugin_with(data.path(), None).expect("save oxt");
    assert!(lo_res.ok && !lo_res.installed);
    let oxt_bytes = std::fs::read(&lo_res.path).expect("read saved oxt");
    assert!(oxt_bytes.starts_with(b"PK\x03\x04"));
}

#[test]
fn auto_refresh_word_manifest_upgrades_version_and_preserves_origin() {
    use sitasia_desktop_lib::plugin_installer::{
        auto_refresh_installed_word_manifest_with, install_word_plugin_with,
        resolve_word_manifest_path,
    };

    let home = tempfile::tempdir().expect("home tempdir");
    let data = tempfile::tempdir().expect("data tempdir");

    // Not installed -> returns Ok(false).
    assert!(!auto_refresh_installed_word_manifest_with("macos", Some(home.path()), data.path(), "0.4.0").unwrap());

    // Install with custom HTTPS origin and simulate an older manifest version.
    install_word_plugin_with(
        "macos",
        Some(home.path()),
        data.path(),
        Some("https://sitasia.campus.edu"),
    )
    .unwrap();
    let path = resolve_word_manifest_path("macos", Some(home.path()), data.path());
    let old_xml = std::fs::read_to_string(&path)
        .unwrap()
        .replace(&format!("<Version>{}.0</Version>", env!("CARGO_PKG_VERSION")), "<Version>0.1.0.0</Version>");
    std::fs::write(&path, old_xml).unwrap();

    // Auto-refresh upgrades version to 0.4.0.0 and preserves custom origin.
    let refreshed = auto_refresh_installed_word_manifest_with(
        "macos",
        Some(home.path()),
        data.path(),
        "0.4.0",
    )
    .unwrap();
    assert!(refreshed);
    let updated = std::fs::read_to_string(&path).unwrap();
    assert!(updated.contains("<Version>0.4.0.0</Version>"));
    assert!(updated.contains("https://sitasia.campus.edu/word-addin/index.html"));
    assert!(updated.contains("<IconUrl "));

    // Calling again at same version is a no-op.
    assert!(!auto_refresh_installed_word_manifest_with(
        "macos",
        Some(home.path()),
        data.path(),
        "0.4.0",
    )
    .unwrap());
}

#[test]
fn validate_external_url_allows_http_https_mailto_and_blocks_dangerous_schemes() {
    use sitasia_desktop_lib::commands::validate_external_url;

    assert_eq!(
        validate_external_url("https://github.com/yudhaislamisulistya/sitasia/releases/tag/v0.5.0")
            .unwrap(),
        "https://github.com/yudhaislamisulistya/sitasia/releases/tag/v0.5.0"
    );
    assert_eq!(
        validate_external_url("http://doi.org/10.1038/nature14539").unwrap(),
        "http://doi.org/10.1038/nature14539"
    );
    assert_eq!(
        validate_external_url("mailto:support@sitasia.app").unwrap(),
        "mailto:support@sitasia.app"
    );

    for bad in [
        "",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "cmd://calc",
        "https://example.com/\ninjected",
        "not a url",
    ] {
        assert!(
            validate_external_url(bad).is_err(),
            "expected invalid URL to be rejected: {bad:?}"
        );
    }
}

#[tokio::test]
async fn bulk_import_200_bibtex_items_runs_in_single_transaction_and_indexes_fts5() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = DesktopDb::open(dir.path()).await.expect("open db");
    let wid = db.list_workspaces().await.expect("workspaces")[0].id;
    let col = db
        .create_collection(
            wid,
            sitasia_desktop_lib::db::CreateCollectionInput {
                name: "Bulk Imported".to_string(),
                parent_id: None,
                icon: None,
            },
        )
        .await
        .expect("create collection");

    let mut bib = String::new();
    for i in 0..200 {
        bib.push_str(&format!(
            "@article{{bulk{i},\n  title = {{Fast Rust Import Token{i} Study}},\n  author = {{Smith, Alice and Jones, Bob}},\n  journal = {{Journal of Speed}},\n  year = {{{}}}\n}}\n",
            2010 + (i % 15)
        ));
    }

    let res = db
        .import_items(
            wid,
            sitasia_core::parsers::ReferenceFormat::BibTeX,
            &bib,
            Some(col.id),
        )
        .await
        .expect("bulk import");
    assert_eq!(res.imported, 200);

    let scoped = db
        .list_items(
            wid,
            sitasia_desktop_lib::db::ListItemsParams {
                collection_id: Some(col.id),
                limit: Some(500),
                ..Default::default()
            },
        )
        .await
        .expect("list collection items");
    assert_eq!(scoped.len(), 200);

    let hits = db
        .search_items(
            wid,
            SearchParams {
                q: "Token199".to_string(),
                collection_id: None,
                tag_id: None,
                year_from: None,
                year_to: None,
                limit: Some(10),
                offset: Some(0),
            },
        )
        .await
        .expect("search fts5");
    assert_eq!(hits.hits.len(), 1);
}

#[tokio::test]
async fn merge_all_duplicates_collapses_clusters_preserving_collections_and_notes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = DesktopDb::open(dir.path()).await.expect("open db");
    let wid = db.list_workspaces().await.expect("workspaces")[0].id;
    let col = db
        .create_collection(
            wid,
            sitasia_desktop_lib::db::CreateCollectionInput {
                name: "Kept Collection".to_string(),
                parent_id: None,
                icon: None,
            },
        )
        .await
        .expect("col");

    let a = db
        .create_item(
            wid,
            ItemDraft {
                item_type: ItemType::ArticleJournal,
                title: "Duplicate Cluster Paper".to_string(),
                authors: vec![Author::person("Doe", Some("Jane".to_string()))],
                year: Some(2024),
                doi: Some("10.5555/dup-cluster".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("item a");
    let b = db
        .create_item(
            wid,
            ItemDraft {
                item_type: ItemType::ArticleJournal,
                title: "Duplicate Cluster Paper".to_string(),
                authors: vec![Author::person("Doe", Some("Jane".to_string()))],
                year: Some(2024),
                doi: Some("10.5555/dup-cluster".to_string()),
                abstract_text: Some("Complete abstract preserved on merge.".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("item b");

    db.add_item_to_collection(wid, col.id, a.id).await.expect("tag col");
    db.create_note(
        wid,
        CreateNoteInput {
            item_id: Some(a.id),
            title: "Kept Note".to_string(),
            content_md: "Must survive batch merge".to_string(),
        },
    )
    .await
    .expect("note");

    let res = db.merge_all_duplicates(wid, 0.88).await.expect("merge all");
    assert_eq!(res.merged_groups, 1);
    assert_eq!(res.removed_count, 1);
    assert_eq!(res.remaining_duplicates, 0);

    let remaining = db.list_items(wid, Default::default()).await.expect("list");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, b.id);
    assert_eq!(
        remaining[0].abstract_text.as_deref(),
        Some("Complete abstract preserved on merge.")
    );
    let notes = db.list_notes(wid, Some(b.id)).await.expect("notes");
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].title, "Kept Note");
    let in_col = db
        .list_items(
            wid,
            sitasia_desktop_lib::db::ListItemsParams {
                collection_id: Some(col.id),
                ..Default::default()
            },
        )
        .await
        .expect("in col");
    assert_eq!(in_col.len(), 1);
}

#[tokio::test]
async fn desktop_workspaces_serialize_type_for_personal_and_group_switchers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = DesktopDb::open(dir.path()).await.expect("open db");
    let created = db
        .create_workspace("NLP Lab", sitasia_core::models::WorkspaceType::Group)
        .await
        .expect("create group workspace");
    let created_json = serde_json::to_value(&created).expect("serialize group");
    assert_eq!(created_json["type"], "group");

    let list = db.list_workspaces().await.expect("list workspaces");
    let list_json = serde_json::to_value(&list).expect("serialize list");
    let arr = list_json.as_array().expect("array");
    assert_eq!(arr.len(), 2);
    assert!(arr.iter().any(|w| w["type"] == "personal"));
    assert!(arr.iter().any(|w| w["type"] == "group" && w["name"] == "NLP Lab"));
}

#[tokio::test]
async fn delete_group_workspace_cascades_and_protects_personal() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = DesktopDb::open(dir.path()).await.expect("open db");
    let initial = db.list_workspaces().await.expect("list initial");
    let personal = initial
        .iter()
        .find(|w| w.workspace_type == sitasia_core::models::WorkspaceType::Personal)
        .expect("personal workspace");

    let err = db
        .delete_workspace(personal.id)
        .await
        .expect_err("personal workspace must not be deletable");
    assert!(err.to_string().to_lowercase().contains("personal"));

    let group = db
        .create_workspace("Temp Lab", sitasia_core::models::WorkspaceType::Group)
        .await
        .expect("create group");
    let col = db
        .create_collection(
            group.id,
            sitasia_desktop_lib::db::CreateCollectionInput {
                name: "Readings".to_string(),
                parent_id: None,
                icon: None,
            },
        )
        .await
        .expect("create collection");
    let tag = db
        .create_tag(
            group.id,
            sitasia_desktop_lib::db::CreateTagInput {
                name: "Draft".to_string(),
                color_hex: "#0e5a5f".to_string(),
            },
        )
        .await
        .expect("create tag");
    let item = db
        .create_item(
            group.id,
            ItemDraft {
                title: "Ephemeral Group Paper".to_string(),
                item_type: ItemType::ArticleJournal,
                year: Some(2026),
                ..Default::default()
            },
        )
        .await
        .expect("create item");
    db.add_item_to_collection(group.id, col.id, item.id)
        .await
        .expect("assign col");
    db.add_tag_to_item(group.id, tag.id, item.id)
        .await
        .expect("assign tag");

    db.delete_workspace(group.id)
        .await
        .expect("delete group workspace");

    let after = db.list_workspaces().await.expect("list after");
    assert!(!after.iter().any(|w| w.id == group.id));
    let group_items = db
        .list_items(group.id, Default::default())
        .await
        .expect("items empty");
    assert!(group_items.is_empty());
    let hits = db
        .search_items(
            group.id,
            SearchParams {
                q: "Ephemeral".to_string(),
                collection_id: None,
                tag_id: None,
                year_from: None,
                year_to: None,
                limit: Some(10),
                offset: Some(0),
            },
        )
        .await
        .expect("search empty");
    assert!(hits.hits.is_empty());
}
