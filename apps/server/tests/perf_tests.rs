use std::sync::Arc;
use std::time::Instant;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use serde_json::{json, Value};
use sitasia_server::config::{Config, StorageBackend};
use sitasia_server::storage::local_fs::LocalFsBlobStore;
use sitasia_server::{build_router, run_migrations, AppState};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

const TOTAL_ITEMS: usize = 10_000;
const BATCH_SIZE: usize = 500;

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
    let parsed = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, parsed)
}

#[tokio::test]
async fn postgres_gin_search_10k_items_under_50ms() {
    let Ok(db_url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("Skipping PostgreSQL 10k perf test (TEST_DATABASE_URL not set)");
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
        jwt_secret: "perf-test-jwt-secret-key-at-least-32-chars!!".to_string(),
        storage: StorageBackend::Local {
            path: blob_dir.path().to_path_buf(),
        },
        grobid_url: None,
        allow_registration: true,
        cors_allowed_origins: vec![],
        static_dir: None,
        max_upload_bytes: 10 * 1024 * 1024,
        auth_rate_limit_per_min: 1000,
        trust_proxy_headers: false,
        semantic_scholar_api_key: None,
    };
    let state = AppState::new(pool.clone(), blobs, config);
    let app = build_router(state);

    let suffix = &Uuid::now_v7().simple().to_string()[..8];
    let (status, reg) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("perf-{suffix}@example.com"),
            "username": format!("perf_{suffix}"),
            "password": "Password123!",
            "display_name": "Perf Bench"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register failed: {reg}");
    let token = reg["access_token"].as_str().unwrap().to_string();
    let wid_str = reg["workspace"]["id"].as_str().unwrap().to_string();
    let wid = Uuid::parse_str(&wid_str).unwrap();
    let uid = Uuid::parse_str(reg["user"]["id"].as_str().unwrap()).unwrap();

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
    for batch_start in (0..TOTAL_ITEMS).step_by(BATCH_SIZE) {
        let end = (batch_start + BATCH_SIZE).min(TOTAL_ITEMS);
        let len = end - batch_start;
        let mut ids = Vec::with_capacity(len);
        let mut keys = Vec::with_capacity(len);
        let mut titles = Vec::with_capacity(len);
        let mut abstracts = Vec::with_capacity(len);
        let mut authors_text = Vec::with_capacity(len);
        let mut years = Vec::with_capacity(len);
        let mut venue_list = Vec::with_capacity(len);
        let mut dois = Vec::with_capacity(len);

        for i in batch_start..end {
            let topic = topics[i % topics.len()];
            let venue = venues[i % venues.len()];
            let year = 2005 + (i % 22) as i32;
            let needle = if i == 4321 || i == 8765 {
                " xylophonemolecule"
            } else {
                ""
            };
            ids.push(Uuid::now_v7());
            keys.push(format!("bench{year}item{i}"));
            titles.push(format!("Scalable {topic} architecture study {i}{needle}"));
            abstracts.push(format!(
                "Empirical evaluation of {topic} systems on large benchmarks with reproducible ablation study {i}."
            ));
            authors_text.push(format!("Researcher{} Scientist{}", i % 150, (i / 3) % 150));
            years.push(year);
            venue_list.push(venue.to_string());
            dois.push(format!("10.9999/bench.{i}"));
        }

        sqlx::query(
            r#"
            INSERT INTO items (
                id, workspace_id, item_type, citation_key, title, abstract_text,
                authors_json, authors_text, year, venue, doi, created_by
            )
            SELECT
                id, $1, 'article-journal', ckey, title, abs,
                '[{"given":"Ada","family":"Lovelace"}]'::jsonb, atext, yr, ven, doi, $2
            FROM UNNEST(
                $3::uuid[], $4::text[], $5::text[], $6::text[],
                $7::text[], $8::int[], $9::text[], $10::text[]
            ) AS t(id, ckey, title, abs, atext, yr, ven, doi)
            "#,
        )
        .bind(wid)
        .bind(uid)
        .bind(&ids)
        .bind(&keys)
        .bind(&titles)
        .bind(&abstracts)
        .bind(&authors_text)
        .bind(&years)
        .bind(&venue_list)
        .bind(&dois)
        .execute(&pool)
        .await
        .expect("bulk insert items");
    }
    sqlx::query("ANALYZE items").execute(&pool).await.unwrap();
    println!(
        "[PG Perf] Inserted {TOTAL_ITEMS} items + ANALYZE in {:.1} ms",
        insert_start.elapsed().as_secs_f64() * 1000.0
    );

    // Warm up query plan cache once
    let _ = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/workspaces/{wid}/search?q=xylophonemolecule"),
        Some(&token),
        None,
    )
    .await;

    let cases = [
        ("rare_exact", "xylophonemolecule", "", 2usize),
        ("multi_term", "scalable%20transformer", "", 50usize),
        ("year_filter", "diffusion", "&year_from=2020&year_to=2025", 50usize),
        ("common_term", "systems", "", 50usize),
        ("rare_plus_year", "xylophonemolecule", "&year_from=2005&year_to=2026", 2usize),
        ("sql_injection", "%27%3B%20DROP%20TABLE%20items%3B%20--", "", 0usize),
    ];

    let mut latencies_ms = Vec::new();
    for (label, q, extra, expected_min) in cases {
        let uri = format!("/api/v1/workspaces/{wid}/search?q={q}&limit=50{extra}");
        let t0 = Instant::now();
        let (st, resp) = send_json(&app, Method::GET, &uri, Some(&token), None).await;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(st, StatusCode::OK, "{label} failed: {resp}");
        let hits = resp["hits"].as_array().unwrap().len();
        if expected_min > 0 {
            assert!(hits >= expected_min, "{label}: expected >= {expected_min} hits, got {hits}");
        }
        println!("[PG Perf] {label}: {ms:.2} ms ({hits} hits)");
        latencies_ms.push(ms);
    }

    // Confirm items table intact after SQL injection probe
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items WHERE workspace_id = $1")
        .bind(wid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, TOTAL_ITEMS as i64);

    let avg_ms = latencies_ms.iter().sum::<f64>() / latencies_ms.len() as f64;
    let mut sorted = latencies_ms.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p95_ms = sorted[((sorted.len() as f64 * 0.95).ceil() as usize).saturating_sub(1)];
    println!("[PG Perf] Summary: avg={avg_ms:.2} ms, p95={p95_ms:.2} ms, max={:.2} ms", sorted.last().unwrap());

    assert!(avg_ms < 50.0, "PostgreSQL avg search latency {avg_ms:.2} ms exceeded 50 ms target");
    assert!(p95_ms < 50.0, "PostgreSQL p95 search latency {p95_ms:.2} ms exceeded 50 ms target");
}
