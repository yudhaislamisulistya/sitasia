use std::time::Instant;

use chrono::Utc;
use http::{header, Method, Request, StatusCode};
use sitasia_desktop_lib::bridge::build_bridge_router;
use sitasia_desktop_lib::db::{DesktopDb, ListItemsParams, SearchParams};
use tower::ServiceExt;
use uuid::Uuid;

const TOTAL_ITEMS: usize = 10_000;

#[tokio::test]
async fn desktop_sqlite_fts5_10k_benchmark_and_security() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = DesktopDb::open(dir.path()).await.expect("open desktop db");
    let ws = db.list_workspaces().await.unwrap().remove(0);

    let topics = [
        "transformer",
        "diffusion",
        "reinforcement",
        "retrieval",
        "quantization",
        "robotics",
        "genomics",
        "cryptography",
        "database",
        "compiler",
    ];
    let venues = [
        "NeurIPS",
        "ICML",
        "Nature",
        "IEEE TPAMI",
        "SIGMOD",
        "ACL",
        "CVPR",
        "SOSP",
    ];

    let insert_start = Instant::now();
    let mut tx = db.pool.begin().await.unwrap();
    let now = Utc::now().to_rfc3339();
    let ws_str = ws.id.to_string();

    for i in 0..TOTAL_ITEMS {
        let topic = topics[i % topics.len()];
        let venue = venues[i % venues.len()];
        let year = 2005 + (i % 22) as i64;
        let needle = if i == 4321 || i == 8765 {
            " xylophonemolecule"
        } else {
            ""
        };
        let id = Uuid::now_v7().to_string();
        let ckey = format!("bench{year}item{i}");
        let title = format!("Scalable {topic} architecture study {i}{needle}");
        let abstract_text = format!(
            "Empirical evaluation of {topic} systems on large benchmarks with reproducible ablation study {i}."
        );
        let authors_text = format!("Researcher{} Scientist{}", i % 150, (i / 3) % 150);
        let doi = format!("10.9999/bench.{i}");

        sqlx::query(
            r#"
            INSERT INTO items (
                id, workspace_id, item_type, citation_key, title, abstract_text,
                authors_json, authors_text, year, venue, doi, csl_json, extra_json,
                is_favorite, is_read, is_trashed, version, created_at, updated_at
            ) VALUES (?1, ?2, 'article-journal', ?3, ?4, ?5, '[{"given":"Ada","family":"Lovelace"}]', ?6, ?7, ?8, ?9, '{}', '{}', 0, 0, 0, 1, ?10, ?10)
            "#,
        )
        .bind(&id)
        .bind(&ws_str)
        .bind(&ckey)
        .bind(&title)
        .bind(&abstract_text)
        .bind(&authors_text)
        .bind(year)
        .bind(venue)
        .bind(&doi)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .unwrap();

        sqlx::query(
            r#"
            INSERT INTO items_fts (
                item_id, workspace_id, title, authors_text, abstract_text,
                venue, doi, citation_key, notes_text, extracted_text
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, '', '')
            "#,
        )
        .bind(&id)
        .bind(&ws_str)
        .bind(&title)
        .bind(&authors_text)
        .bind(&abstract_text)
        .bind(venue)
        .bind(&doi)
        .bind(&ckey)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    sqlx::query("ANALYZE").execute(&db.pool).await.unwrap();
    println!(
        "[SQLite Perf] Inserted {TOTAL_ITEMS} items + FTS5 + ANALYZE in {:.1} ms",
        insert_start.elapsed().as_secs_f64() * 1000.0
    );

    // Warm up query planner
    let _ = db
        .search_items(
            ws.id,
            SearchParams {
                q: "xylophonemolecule".to_string(),
                collection_id: None,
                tag_id: None,
                year_from: None,
                year_to: None,
                limit: Some(50),
                offset: Some(0),
            },
        )
        .await
        .unwrap();

    let cases = [
        ("rare_exact", "xylophonemolecule", None, None, 2usize),
        ("multi_term", "scalable transformer", None, None, 50usize),
        ("year_filter", "diffusion", Some(2020), Some(2025), 50usize),
        ("common_term", "systems", None, None, 50usize),
        ("sql_injection", "\"; DROP TABLE items; --", None, None, 0usize),
        ("fts5_malformed", "NEAR/0 (\"unclosed*", None, None, 0usize),
    ];

    let mut latencies_ms = Vec::new();
    for (label, q, y_from, y_to, expected_min) in cases {
        let t0 = Instant::now();
        let res = db
            .search_items(
                ws.id,
                SearchParams {
                    q: q.to_string(),
                    collection_id: None,
                    tag_id: None,
                    year_from: y_from,
                    year_to: y_to,
                    limit: Some(50),
                    offset: Some(0),
                },
            )
            .await
            .expect("search should not fail");
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        if expected_min > 0 {
            assert!(
                res.hits.len() >= expected_min,
                "{label}: expected >= {expected_min} hits, got {}",
                res.hits.len()
            );
        }
        println!("[SQLite Perf] {label}: {ms:.2} ms ({} hits)", res.hits.len());
        latencies_ms.push(ms);
    }

    let t_list = Instant::now();
    let page = db
        .list_items(
            ws.id,
            ListItemsParams {
                limit: Some(200),
                offset: Some(0),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let list_ms = t_list.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(page.len(), 200);
    println!("[SQLite Perf] list_items(200): {list_ms:.2} ms");

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items WHERE workspace_id = ?1")
        .bind(&ws_str)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, TOTAL_ITEMS as i64);

    let avg_ms = latencies_ms.iter().sum::<f64>() / latencies_ms.len() as f64;
    let mut sorted = latencies_ms.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p95_ms = sorted[((sorted.len() as f64 * 0.95).ceil() as usize).saturating_sub(1)];
    println!(
        "[SQLite Perf] Summary: avg={avg_ms:.2} ms, p95={p95_ms:.2} ms, max={:.2} ms",
        sorted.last().unwrap()
    );
    assert!(avg_ms < 50.0, "SQLite FTS5 avg latency {avg_ms:.2} ms exceeded 50 ms");
    assert!(p95_ms < 50.0, "SQLite FTS5 p95 latency {p95_ms:.2} ms exceeded 50 ms");

    // ---- Desktop Security Checks ----
    let sample_id = page[0].id;
    // Reject spoofed PDF without %PDF- header
    assert!(db
        .upload_attachment(
            ws.id,
            sample_id,
            "fake.pdf".to_string(),
            "application/pdf".to_string(),
            b"<html><script>alert(1)</script></html>".to_vec(),
        )
        .await
        .is_err());
    // Reject dangerous HTML MIME type
    assert!(db
        .upload_attachment(
            ws.id,
            sample_id,
            "note.html".to_string(),
            "text/html".to_string(),
            b"<h1>xss</h1>".to_vec(),
        )
        .await
        .is_err());
    // Reject path traversal in read_blob
    assert!(db.read_blob("../../etc/passwd").await.is_err());
    assert!(db.read_blob("../00/00/deadbeef").await.is_err());

    // Local Bridge CORS allows browser extensions, blocks arbitrary web origins
    let bridge = build_bridge_router(db);
    let evil_resp = bridge
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/ping")
                .header(header::ORIGIN, "https://evil.example")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(evil_resp.status(), StatusCode::OK);
    assert!(evil_resp
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());

    let ext_resp = bridge
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/ping")
                .header(header::ORIGIN, "chrome-extension://abcdefghijklmnop")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        ext_resp
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "chrome-extension://abcdefghijklmnop"
    );
}
