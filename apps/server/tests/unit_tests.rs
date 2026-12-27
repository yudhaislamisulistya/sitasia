use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use bytes::Bytes;
use chrono::{DateTime, Duration, Utc};
use sitasia_core::pdf::sha256_bytes;
use sitasia_server::auth::{hash_password, sign_jwt, verify_jwt, verify_password, TokenKind};
use sitasia_server::config::{Config, StorageBackend};
use sitasia_server::error::ApiError;
use sitasia_server::middleware::RateLimiter;
use sitasia_server::routes::attachments::{parse_byte_range, validate_attachment_upload};
use sitasia_server::storage::local_fs::LocalFsBlobStore;
use sitasia_server::storage::s3::sign_s3_headers;
use sitasia_server::storage::{validate_sha256_hex, BlobStore};
use sitasia_server::state::AnnotationEvent;
use sitasia_server::{build_router, AppState};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn local_blob_store_put_dedup_range_and_security() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = LocalFsBlobStore::new(dir.path().to_path_buf())
        .await
        .expect("init store");

    let payload = Bytes::from_static(b"0123456789abcdefSITASIA");
    let hash = sha256_bytes(&payload);

    assert!(!store.exists(&hash).await.unwrap());
    let key1 = store.put(&hash, payload.clone()).await.unwrap();
    assert!(store.exists(&hash).await.unwrap());
    assert_eq!(store.size(&hash).await.unwrap(), payload.len() as u64);

    // Second put is deduplicated and returns identical storage key.
    let key2 = store.put(&hash, payload.clone()).await.unwrap();
    assert_eq!(key1, key2);

    // Full read and byte-range read.
    assert_eq!(store.get(&hash).await.unwrap(), payload);
    let (chunk, total) = store.get_range(&hash, 10, 15).await.unwrap();
    assert_eq!(total, payload.len() as u64);
    assert_eq!(&chunk[..], b"abcdef");

    // Out-of-bounds range returns RangeNotSatisfiable.
    let oob = store.get_range(&hash, 999, 1005).await;
    assert!(matches!(oob, Err(ApiError::RangeNotSatisfiable(_))));

    // Path traversal / malformed SHA-256 rejected.
    assert!(validate_sha256_hex("../../etc/passwd").is_err());
    assert!(validate_sha256_hex("../ab/cd").is_err());
    assert!(validate_sha256_hex("a\0b").is_err());
    assert!(validate_sha256_hex(&"z".repeat(64)).is_err());
    assert!(validate_sha256_hex("deadbeef").is_err());
    assert!(store.exists("../../etc/passwd").await.is_err());

    store.delete(&hash).await.unwrap();
    assert!(!store.exists(&hash).await.unwrap());
}

#[test]
fn attachment_mime_and_magic_validation() {
    let valid_pdf = b"%PDF-1.5\n%test";
    let (mime, is_pdf) = validate_attachment_upload("paper.pdf", "application/pdf", valid_pdf).unwrap();
    assert_eq!(mime, "application/pdf");
    assert!(is_pdf);

    let (mime, is_pdf) = validate_attachment_upload("paper.bin", "application/octet-stream", valid_pdf).unwrap();
    assert_eq!(mime, "application/pdf");
    assert!(is_pdf);

    let valid_png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
    let (mime, is_pdf) = validate_attachment_upload("fig.png", "image/png", valid_png).unwrap();
    assert_eq!(mime, "image/png");
    assert!(!is_pdf);

    // Reject spoofed PDF without %PDF- magic header
    assert!(validate_attachment_upload("evil.pdf", "application/pdf", b"<html><script>alert(1)</script></html>").is_err());
    // Reject dangerous MIME types
    assert!(validate_attachment_upload("page.html", "text/html", b"<h1>hi</h1>").is_err());
    assert!(validate_attachment_upload("icon.svg", "image/svg+xml", b"<svg onload=alert(1)/>").is_err());
    assert!(validate_attachment_upload("run.js", "application/javascript", b"alert(1)").is_err());
    assert!(validate_attachment_upload("bin.exe", "application/x-msdownload", b"MZ").is_err());
    // Reject unknown octet-stream
    assert!(validate_attachment_upload("blob.dat", "application/octet-stream", b"random bytes").is_err());
    // Allow plain text notes & BibTeX
    assert!(validate_attachment_upload("refs.bib", "application/x-bibtex", b"@article{k}").is_ok());
}

#[tokio::test]
async fn security_headers_and_strict_cors_defaults() {
    let dir = tempfile::tempdir().expect("tempdir");
    let blobs = Arc::new(
        LocalFsBlobStore::new(dir.path().to_path_buf())
            .await
            .unwrap(),
    );
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://sitasia:sitasia@127.0.0.1:5432/sitasia")
        .unwrap();

    // Empty cors_allowed_origins => strict same-origin (no Access-Control-Allow-Origin echoed)
    let strict_app = build_router(AppState::new(
        pool.clone(),
        blobs.clone(),
        Config {
            port: 0,
            database_url: "postgres://unused".to_string(),
            jwt_secret: "unit-test-jwt-secret-key-at-least-32-chars".to_string(),
            storage: StorageBackend::Local {
                path: dir.path().to_path_buf(),
            },
            grobid_url: None,
            allow_registration: true,
            cors_allowed_origins: vec![],
            static_dir: None,
            max_upload_bytes: 1024 * 1024,
            auth_rate_limit_per_min: 60,
            trust_proxy_headers: false,
            semantic_scholar_api_key: None,
        },
    ));

    let resp = strict_app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/health")
                .header(header::ORIGIN, "https://evil.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
        "nosniff"
    );
    assert_eq!(resp.headers().get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    assert_eq!(
        resp.headers().get(header::REFERRER_POLICY).unwrap(),
        "strict-origin-when-cross-origin"
    );
    assert!(resp
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());

    // Explicit allowlist => echoes matching origin only
    let allow_app = build_router(AppState::new(
        pool,
        blobs,
        Config {
            port: 0,
            database_url: "postgres://unused".to_string(),
            jwt_secret: "unit-test-jwt-secret-key-at-least-32-chars".to_string(),
            storage: StorageBackend::Local {
                path: dir.path().to_path_buf(),
            },
            grobid_url: None,
            allow_registration: true,
            cors_allowed_origins: vec!["https://app.sitasia.example".to_string()],
            static_dir: None,
            max_upload_bytes: 1024 * 1024,
            auth_rate_limit_per_min: 60,
            trust_proxy_headers: false,
            semantic_scholar_api_key: None,
        },
    ));

    let ok_resp = allow_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/health")
                .header(header::ORIGIN, "https://app.sitasia.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        ok_resp
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "https://app.sitasia.example"
    );

    let blocked_resp = allow_app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/health")
                .header(header::ORIGIN, "https://other.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(blocked_resp
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());
}

#[test]
fn s3_sigv4_headers_are_deterministic() {
    let now = DateTime::parse_from_rfc3339("2026-12-27T10:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let h1 = sign_s3_headers(
        "GET",
        "minio:9000",
        "/sitasia-blobs/ab/cd/test",
        "us-east-1",
        "minioadmin",
        "minioadmin",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        now,
    );
    let h2 = sign_s3_headers(
        "GET",
        "minio:9000",
        "/sitasia-blobs/ab/cd/test",
        "us-east-1",
        "minioadmin",
        "minioadmin",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        now,
    );

    let auth1 = h1.get("authorization").unwrap().to_str().unwrap();
    let auth2 = h2.get("authorization").unwrap().to_str().unwrap();
    assert_eq!(auth1, auth2);
    assert!(auth1.starts_with("AWS4-HMAC-SHA256 Credential=minioadmin/20261227/us-east-1/s3/aws4_request"));
    assert_eq!(h1.get("x-amz-date").unwrap().to_str().unwrap(), "20261227T100000Z");
}

#[test]
fn http_byte_range_parser() {
    let r1 = parse_byte_range("bytes=0-99", 500).unwrap();
    assert_eq!((r1.start, r1.end_inclusive), (0, 99));

    let r2 = parse_byte_range("bytes=100-", 500).unwrap();
    assert_eq!((r2.start, r2.end_inclusive), (100, 499));

    let r3 = parse_byte_range("bytes=-50", 500).unwrap();
    assert_eq!((r3.start, r3.end_inclusive), (450, 499));

    let r4 = parse_byte_range("bytes=400-9999", 500).unwrap();
    assert_eq!((r4.start, r4.end_inclusive), (400, 499));

    assert!(matches!(
        parse_byte_range("bytes=500-600", 500),
        Err(ApiError::RangeNotSatisfiable(500))
    ));
    assert!(matches!(
        parse_byte_range("bytes=100-50", 500),
        Err(ApiError::RangeNotSatisfiable(500))
    ));
    assert!(parse_byte_range("items=0-10", 500).is_err());
}

#[test]
fn argon2_jwt_and_rate_limiter() {
    let pw_hash = hash_password("SuperSecret123!").unwrap();
    assert!(verify_password("SuperSecret123!", &pw_hash));
    assert!(!verify_password("WrongPassword", &pw_hash));

    let secret = "test-jwt-secret-key-at-least-32-bytes";
    let uid = Uuid::now_v7();
    let (access, _) = sign_jwt(secret, uid, "a@example.com", TokenKind::Access, Duration::minutes(15)).unwrap();
    let (refresh, _) = sign_jwt(secret, uid, "a@example.com", TokenKind::Refresh, Duration::days(30)).unwrap();

    let claims = verify_jwt(secret, &access, TokenKind::Access).unwrap();
    assert_eq!(claims.sub, uid.to_string());
    assert!(verify_jwt(secret, &refresh, TokenKind::Access).is_err());
    assert!(verify_jwt("different-secret-key-at-least-32-bytes", &access, TokenKind::Access).is_err());

    let limiter = RateLimiter::new(2);
    assert!(limiter.check("127.0.0.1").is_ok());
    assert!(limiter.check("127.0.0.1").is_ok());
    assert!(matches!(
        limiter.check("127.0.0.1"),
        Err(ApiError::TooManyRequests(_))
    ));
    assert!(limiter.check("10.0.0.1").is_ok());

    // Bounded eviction check under many distinct keys
    let many_limiter = RateLimiter::new(5);
    for i in 0..4200 {
        let _ = many_limiter.check(&format!("192.0.2.{}", i % 256));
    }
    assert!(many_limiter.check("203.0.113.1").is_ok());
}

#[test]
fn annotation_event_broadcast_filters_and_serializes() {
    let (tx, mut rx) = tokio::sync::broadcast::channel::<AnnotationEvent>(8);
    let wid = Uuid::now_v7();
    let aid = Uuid::now_v7();
    let actor = Uuid::now_v7();
    let deleted = Uuid::now_v7();

    tx.send(AnnotationEvent {
        workspace_id: wid,
        attachment_id: aid,
        event_type: "deleted".to_string(),
        annotation: None,
        deleted_id: Some(deleted),
        actor_id: actor,
    })
    .expect("broadcast send");

    let ev = rx.try_recv().expect("broadcast recv");
    assert_eq!(ev.workspace_id, wid);
    assert_eq!(ev.attachment_id, aid);
    assert_eq!(ev.event_type, "deleted");
    let json = serde_json::to_value(&ev).expect("serialize event");
    assert_eq!(json["deleted_id"], serde_json::json!(deleted.to_string()));
    assert!(json.get("annotation").is_none());
}

#[tokio::test]
async fn hosted_word_addin_and_oxt_download_routes() {
    use axum::body::to_bytes;

    let dir = tempfile::tempdir().expect("tempdir");
    let blobs = Arc::new(
        LocalFsBlobStore::new(dir.path().to_path_buf())
            .await
            .unwrap(),
    );
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://sitasia:sitasia@127.0.0.1:5432/sitasia")
        .unwrap();

    let app = build_router(AppState::new(
        pool,
        blobs,
        Config {
            port: 0,
            database_url: "postgres://unused".to_string(),
            jwt_secret: "unit-test-jwt-secret-key-at-least-32-chars".to_string(),
            storage: StorageBackend::Local {
                path: dir.path().to_path_buf(),
            },
            grobid_url: None,
            allow_registration: true,
            cors_allowed_origins: vec![],
            static_dir: None,
            max_upload_bytes: 1024 * 1024,
            auth_rate_limit_per_min: 60,
            trust_proxy_headers: false,
            semantic_scholar_api_key: None,
        },
    ));

    // Word Add-in HTML allows iframe framing (no X-Frame-Options: DENY).
    let html_resp = app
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
    assert!(html_resp
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/html"));
    assert!(html_resp.headers().get(header::X_FRAME_OPTIONS).is_none());
    let html_body = to_bytes(html_resp.into_body(), 1024 * 1024).await.unwrap();
    assert!(String::from_utf8_lossy(&html_body).contains("Sitasia Cite"));

    // Dynamic manifest injects Host header origin.
    let manifest_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/word-addin/manifest.xml")
                .header(header::HOST, "sitasia.campus.edu")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(manifest_resp.status(), StatusCode::OK);
    let manifest_body = to_bytes(manifest_resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let manifest_text = String::from_utf8_lossy(&manifest_body);
    assert!(manifest_text.contains(
        r#"<SourceLocation DefaultValue="https://sitasia.campus.edu/word-addin/index.html" />"#
    ));

    // Pure-Rust LibreOffice .oxt download returns valid ZIP bytes.
    let oxt_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/plugins/libreoffice/sitasia-writer.oxt")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(oxt_resp.status(), StatusCode::OK);
    assert_eq!(
        oxt_resp.headers().get(header::X_FRAME_OPTIONS).unwrap(),
        "DENY"
    );
    let oxt_bytes = to_bytes(oxt_resp.into_body(), 5 * 1024 * 1024)
        .await
        .unwrap();
    assert!(oxt_bytes.starts_with(b"PK\x03\x04"));

    // Google Docs Apps Script JSON bundle.
    let gd_resp = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/plugins/google-docs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gd_resp.status(), StatusCode::OK);
    let gd_bytes = to_bytes(gd_resp.into_body(), 1024 * 1024).await.unwrap();
    let gd_json: serde_json::Value = serde_json::from_slice(&gd_bytes).unwrap();
    assert!(gd_json["code_gs"].as_str().unwrap().contains("onOpen"));
    assert!(gd_json["sidebar_html"]
        .as_str()
        .unwrap()
        .contains("google.script.run"));
    assert!(gd_json["appsscript_json"].as_str().unwrap().contains("V8"));
}
