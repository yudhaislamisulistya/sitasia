use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream, StringFormat};
use serde_json::{json, Value};
use sitasia_core::pdf::sha256_bytes;
use sitasia_server::config::{Config, StorageBackend};
use sitasia_server::storage::local_fs::LocalFsBlobStore;
use sitasia_server::{build_router, run_migrations, AppState};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

fn build_test_pdf(text: &str) -> Vec<u8> {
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
    doc.trailer.set("Root", catalog_id);

    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("save pdf");
    bytes
}

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    let req = if let Some(b) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), 10 * 1024 * 1024).await.unwrap();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, json)
}

fn multipart_pdf_body(boundary: &str, filename: &str, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/pdf\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[tokio::test]
async fn end_to_end_server_workflow() {
    let Ok(db_url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("Skipping PostgreSQL integration test (TEST_DATABASE_URL not set)");
        return;
    };

    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&db_url)
        .await
        .expect("connect test postgres");
    run_migrations(&pool).await.expect("run migrations");

    let blob_dir = tempfile::tempdir().expect("temp blob dir");
    let blobs = Arc::new(
        LocalFsBlobStore::new(blob_dir.path().to_path_buf())
            .await
            .unwrap(),
    );
    let config = Config {
        port: 0,
        database_url: db_url,
        jwt_secret: "integration-test-jwt-secret-key-32-chars!!".to_string(),
        storage: StorageBackend::Local {
            path: blob_dir.path().to_path_buf(),
        },
        grobid_url: None,
        allow_registration: true,
        cors_allowed_origins: vec![],
        static_dir: None,
        max_upload_bytes: 20 * 1024 * 1024,
        auth_rate_limit_per_min: 1000,
        trust_proxy_headers: false,
        semantic_scholar_api_key: None,
    };
    let state = AppState::new(pool, blobs, config);
    let app = build_router(state);

    // 1. Health check
    let (status, health) = send_json(&app, Method::GET, "/api/v1/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    // 2. Auth: register owner & viewer, login, /me, refresh rotation, API key
    let suffix = &Uuid::now_v7().simple().to_string()[..8];
    let owner_email = format!("owner-{suffix}@example.com");
    let viewer_email = format!("viewer-{suffix}@example.com");

    let (status, reg_owner) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": owner_email,
            "username": format!("owner_{suffix}"),
            "password": "Password123!",
            "display_name": "Alice Owner"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register owner: {reg_owner}");
    let owner_token = reg_owner["access_token"].as_str().unwrap().to_string();
    let owner_refresh = reg_owner["refresh_token"].as_str().unwrap().to_string();
    let personal_wid = reg_owner["workspace"]["id"].as_str().unwrap().to_string();

    // Wrong password -> 401
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": owner_email, "password": "wrong" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // /me
    let (status, me) = send_json(&app, Method::GET, "/api/v1/auth/me", Some(&owner_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["email"], owner_email);

    // Refresh token rotation (old token fails after use)
    let (status, rotated) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/refresh",
        None,
        Some(json!({ "refresh_token": owner_refresh })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let owner_token = rotated["access_token"].as_str().unwrap().to_string();
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/refresh",
        None,
        Some(json!({ "refresh_token": owner_refresh })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // API key create & authenticate
    let (status, key_resp) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/api-keys",
        Some(&owner_token),
        Some(json!({ "name": "browser-connector" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let raw_api_key = key_resp["api_key"].as_str().unwrap();
    let (status, me_via_key) = send_json(&app, Method::GET, "/api/v1/auth/me", Some(raw_api_key), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me_via_key["email"], owner_email);

    // Register viewer
    let (status, reg_viewer) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": viewer_email,
            "username": format!("viewer_{suffix}"),
            "password": "Password123!"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let viewer_token = reg_viewer["access_token"].as_str().unwrap().to_string();

    // 3. Group workspace & RBAC
    let (status, group_ws) = send_json(
        &app,
        Method::POST,
        "/api/v1/workspaces",
        Some(&owner_token),
        Some(json!({ "name": "NLP Lab", "type": "group" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let wid = group_ws["id"].as_str().unwrap().to_string();

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/members"),
        Some(&owner_token),
        Some(json!({ "email": viewer_email, "role": "viewer" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Viewer cannot create items (403)
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/items"),
        Some(&viewer_token),
        Some(json!({ "item_type": "article-journal", "title": "Forbidden Paper" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Promote viewer to editor -> allowed
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/members"),
        Some(&owner_token),
        Some(json!({ "email": viewer_email, "role": "editor" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // 4. Items CRUD + BibTeX import/export + dedup & merge
    let (status, created_item) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/items"),
        Some(&viewer_token),
        Some(json!({
            "item_type": "article-journal",
            "title": "Deep learning",
            "authors": [{"given": "Yann", "family": "LeCun"}, {"given": "Yoshua", "family": "Bengio"}],
            "year": 2015,
            "venue": "Nature",
            "volume": "521",
            "issue": "7553",
            "pages": "436-444",
            "doi": "10.1038/NATURE14539"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create item: {created_item}");
    let item_id = created_item["id"].as_str().unwrap().to_string();
    assert_eq!(created_item["doi"], "10.1038/nature14539");

    // Create a duplicate via BibTeX import
    let bib = r#"
@article{lecun2015dup,
  title = {Deep learning},
  author = {LeCun, Yann},
  journal = {Nature},
  year = {2015},
  doi = {10.1038/nature14539},
  abstract = {Neural network breakthrough summary.}
}
@inproceedings{vaswani2017attention,
  title = {Attention is All You Need},
  author = {Vaswani, Ashish and Shazeer, Noam},
  booktitle = {NeurIPS},
  year = {2017}
}
"#;
    let (status, imported) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/items/import"),
        Some(&owner_token),
        Some(json!({ "format": "bibtex", "content": bib })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(imported["imported"], 2);
    let dup_id = imported["items"][0]["id"].as_str().unwrap().to_string();
    let vaswani_id = imported["items"][1]["id"].as_str().unwrap().to_string();

    // Detect duplicates & merge
    let (status, dups) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/workspaces/{wid}/items/duplicates"),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(dups.as_array().unwrap().len(), 1);

    let (status, merged) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/items/merge"),
        Some(&owner_token),
        Some(json!({ "primary_id": item_id, "duplicate_id": dup_id })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(merged["abstract_text"], "Neural network breakthrough summary.");

    // Export BibTeX
    let req = Request::builder()
        .method(Method::GET)
        .uri(format!("/api/v1/workspaces/{wid}/items/export?format=bibtex"))
        .header(header::AUTHORIZATION, format!("Bearer {owner_token}"))
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bib_bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let bib_out = String::from_utf8(bib_bytes.to_vec()).unwrap();
    assert!(bib_out.contains("Attention is All You Need"));

    // 5. Collections & Tags
    let (status, col) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/collections"),
        Some(&owner_token),
        Some(json!({ "name": "Transformers" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let cid = col["id"].as_str().unwrap();

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/collections/{cid}/items/{item_id}"),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, tag) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/tags"),
        Some(&owner_token),
        Some(json!({ "name": "deep-learning", "color_hex": "#10b981" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let tid = tag["id"].as_str().unwrap();

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/tags/{tid}/items/{item_id}"),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // 6. Attachments & SHA-256 deduplication + Range request
    let pdf_bytes = build_test_pdf("UniquePDFTermQuantum DOI: 10.1145/3292500.3330701");
    let pdf_hash = sha256_bytes(&pdf_bytes);
    let boundary = "sitasia-boundary-123";
    let body1 = multipart_pdf_body(boundary, "paper.pdf", &pdf_bytes);

    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/v1/workspaces/{wid}/items/{item_id}/attachments"))
        .header(header::AUTHORIZATION, format!("Bearer {owner_token}"))
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body1))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let upload1: Value = serde_json::from_slice(&to_bytes(resp.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(upload1["deduplicated"], false);
    assert_eq!(upload1["detected_doi"], "10.1145/3292500.3330701");
    let aid = upload1["attachment"]["id"].as_str().unwrap().to_string();

    // HEAD /api/v1/blobs/{sha256} -> 200
    let (status, _) = send_json(
        &app,
        Method::HEAD,
        &format!("/api/v1/blobs/{pdf_hash}"),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Second upload of identical PDF -> deduplicated: true
    let body2 = multipart_pdf_body(boundary, "paper-copy.pdf", &pdf_bytes);
    let req2 = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/v1/workspaces/{wid}/items/{vaswani_id}/attachments"))
        .header(header::AUTHORIZATION, format!("Bearer {owner_token}"))
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body2))
        .unwrap();
    let resp2 = app.clone().oneshot(req2).await.unwrap();
    assert_eq!(resp2.status(), StatusCode::CREATED);
    let upload2: Value = serde_json::from_slice(&to_bytes(resp2.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(upload2["deduplicated"], true);

    // Range download -> 206 Partial Content
    let range_req = Request::builder()
        .method(Method::GET)
        .uri(format!("/api/v1/workspaces/{wid}/attachments/{aid}/file"))
        .header(header::AUTHORIZATION, format!("Bearer {owner_token}"))
        .header(header::RANGE, "bytes=0-15")
        .body(Body::empty())
        .unwrap();
    let range_resp = app.clone().oneshot(range_req).await.unwrap();
    assert_eq!(range_resp.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        range_resp.headers().get(header::CONTENT_RANGE).unwrap().to_str().unwrap(),
        format!("bytes 0-15/{}", pdf_bytes.len())
    );
    let chunk = to_bytes(range_resp.into_body(), 1024).await.unwrap();
    assert_eq!(&chunk[..], &pdf_bytes[..16]);

    // 7. Annotations + Markdown export + Notes
    let (status, ann) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/attachments/{aid}/annotations"),
        Some(&owner_token),
        Some(json!({
            "annotation_type": "highlight",
            "page_number": 1,
            "color_hex": "#facc15",
            "selected_text": "Key finding on layer depth",
            "comment": "Verify benchmark table"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "annotation: {ann}");

    let md_req = Request::builder()
        .method(Method::GET)
        .uri(format!("/api/v1/workspaces/{wid}/attachments/{aid}/annotations/markdown"))
        .header(header::AUTHORIZATION, format!("Bearer {owner_token}"))
        .body(Body::empty())
        .unwrap();
    let md_resp = app.clone().oneshot(md_req).await.unwrap();
    assert_eq!(md_resp.status(), StatusCode::OK);
    let md_text = String::from_utf8(to_bytes(md_resp.into_body(), 1024 * 1024).await.unwrap().to_vec()).unwrap();
    assert!(md_text.contains("Key finding on layer depth"));
    assert!(md_text.contains("Verify benchmark table"));

    let (status, note) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/notes"),
        Some(&owner_token),
        Some(json!({
            "item_id": item_id,
            "title": "Reading Note",
            "content_md": "UniqueNoteTokenAlpha gradient vanishing notes"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "note: {note}");

    // 8. Citations (APA, IEEE, custom CSL XML)
    let (status, apa) = send_json(
        &app,
        Method::POST,
        "/api/v1/citations/format",
        Some(&owner_token),
        Some(json!({
            "item_ids": [item_id, vaswani_id],
            "style": "apa",
            "mode": "bibliography"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(apa["bibliography"].as_array().unwrap().len(), 2);

    let (status, ieee) = send_json(
        &app,
        Method::POST,
        "/api/v1/citations/format",
        Some(&owner_token),
        Some(json!({
            "item_ids": [item_id],
            "style": "ieee"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ieee["in_text"][0], "[1]");

    let custom_csl = r#"<?xml version="1.0" encoding="utf-8"?>
<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0">
  <info>
    <title>Lab Minimal</title>
    <id>http://example.org/styles/lab-minimal</id>
    <updated>2026-01-01T00:00:00+00:00</updated>
  </info>
  <citation><layout prefix="{" suffix="}"><text variable="title"/></layout></citation>
  <bibliography><layout><text variable="title"/></layout></bibliography>
</style>"#;
    let (status, custom_style) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{wid}/citations/styles"),
        Some(&owner_token),
        Some(json!({ "name": "Lab Minimal", "csl_xml": custom_csl })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let custom_id = custom_style["id"].as_str().unwrap();

    let (status, custom_cite) = send_json(
        &app,
        Method::POST,
        "/api/v1/citations/format",
        Some(&owner_token),
        Some(json!({ "workspace_id": wid, "item_ids": [item_id], "style": custom_id })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(custom_cite["in_text"][0], "{Deep learning}");

    // 9. Full-Text Search across item title, note content, and extracted PDF text
    let (status, s_item) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/workspaces/{wid}/search?q=Attention"),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(s_item["hits"].as_array().unwrap().iter().any(|h| h["item"]["id"] == vaswani_id));

    let (status, s_note) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/workspaces/{wid}/search?q=UniqueNoteTokenAlpha"),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(s_note["hits"].as_array().unwrap().len(), 1);
    assert!(s_note["hits"][0]["matched_sources"].as_array().unwrap().contains(&json!("note")));

    let (status, s_pdf) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/workspaces/{wid}/search?q=UniquePDFTermQuantum"),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Both item_id and vaswani_id received the deduplicated PDF containing UniquePDFTermQuantum.
    let pdf_hits = s_pdf["hits"].as_array().unwrap();
    assert_eq!(pdf_hits.len(), 2);
    assert!(pdf_hits
        .iter()
        .all(|h| h["matched_sources"].as_array().unwrap().contains(&json!("attachment"))));
    assert!(pdf_hits.iter().any(|h| h["item"]["id"] == item_id));
    assert!(pdf_hits.iter().any(|h| h["item"]["id"] == vaswani_id));

    // 10. Delta Sync pull + push + conflict detection
    let (status, pull1) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/workspaces/{wid}/sync/pull?since_revision=0&limit=500"),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let rev_before = pull1["current_revision"].as_i64().unwrap();
    assert!(rev_before > 0);
    assert!(!pull1["changes"].as_array().unwrap().is_empty());

    // Push a brand-new item into personal workspace
    let sync_item_id = Uuid::now_v7();
    let (status, push_new) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{personal_wid}/sync/push"),
        Some(&owner_token),
        Some(json!({
            "mutations": [{
                "entity_type": "item",
                "entity_id": sync_item_id,
                "operation": "upsert",
                "base_version": 0,
                "payload_json": {
                    "id": sync_item_id,
                    "workspace_id": personal_wid,
                    "item_type": "book",
                    "citation_key": "",
                    "title": "Offline Sync Book",
                    "authors": [{"given": "Ada", "family": "Lovelace"}],
                    "year": 2026,
                    "csl_json": {},
                    "extra_json": {},
                    "is_favorite": false,
                    "is_read": false,
                    "is_trashed": false,
                    "version": 1,
                    "created_at": "2026-12-27T10:00:00Z",
                    "updated_at": "2026-12-27T10:00:00Z"
                }
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "push_new: {push_new}");
    assert_eq!(push_new["accepted"].as_array().unwrap().len(), 1);
    assert_eq!(push_new["conflicts"].as_array().unwrap().len(), 0);

    // Update with valid base_version=1 -> accepted (version 2)
    let (status, push_upd) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{personal_wid}/sync/push"),
        Some(&owner_token),
        Some(json!({
            "mutations": [{
                "entity_type": "item",
                "entity_id": sync_item_id,
                "operation": "upsert",
                "base_version": 1,
                "payload_json": {
                    "id": sync_item_id,
                    "workspace_id": personal_wid,
                    "item_type": "book",
                    "citation_key": "lovelace2026offline",
                    "title": "Offline Sync Book (2nd Ed.)",
                    "authors": [{"given": "Ada", "family": "Lovelace"}],
                    "year": 2026,
                    "csl_json": {},
                    "extra_json": {},
                    "is_favorite": true,
                    "is_read": false,
                    "is_trashed": false,
                    "version": 2,
                    "created_at": "2026-12-27T10:00:00Z",
                    "updated_at": "2026-12-27T10:05:00Z"
                }
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "push_upd: {push_upd}");
    assert_eq!(push_upd["accepted"][0]["version"], 2);

    // Push stale base_version=1 -> conflict returned without overwriting
    let (status, push_conflict) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/workspaces/{personal_wid}/sync/push"),
        Some(&owner_token),
        Some(json!({
            "mutations": [{
                "entity_type": "item",
                "entity_id": sync_item_id,
                "operation": "upsert",
                "base_version": 1,
                "payload_json": {
                    "id": sync_item_id,
                    "workspace_id": personal_wid,
                    "item_type": "book",
                    "citation_key": "stale",
                    "title": "Should Not Overwrite",
                    "authors": [],
                    "csl_json": {},
                    "extra_json": {},
                    "is_favorite": false,
                    "is_read": false,
                    "is_trashed": false,
                    "version": 2,
                    "created_at": "2026-12-27T10:00:00Z",
                    "updated_at": "2026-12-27T10:06:00Z"
                }
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(push_conflict["accepted"].as_array().unwrap().len(), 0);
    assert_eq!(push_conflict["conflicts"].as_array().unwrap().len(), 1);
    assert_eq!(push_conflict["conflicts"][0]["server_version"], 2);
    assert_eq!(
        push_conflict["conflicts"][0]["server_payload"]["title"],
        "Offline Sync Book (2nd Ed.)"
    );
}
