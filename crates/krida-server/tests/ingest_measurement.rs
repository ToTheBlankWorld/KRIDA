//! Ignored measurement for ingestion batch round trips (§38).
//!
//! Run explicitly against the development PostgreSQL:
//! `KRIDA_TEST_DATABASE_URL=... cargo test -p krida-server --features integration --test ingest_measurement -- --ignored --nocapture`
#![cfg(feature = "integration")]
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use krida_core::rbac::Role;
use krida_server::auth::hash_password;
use krida_server::{AppState, Config, build_router, db, store};
use serde_json::{Value, json};
use tower::ServiceExt;

const PASSWORD: &str = "integration-test-password";

fn require_database() -> Option<String> {
    match std::env::var("KRIDA_TEST_DATABASE_URL") {
        Ok(url) => Some(url),
        Err(_) => {
            println!("skipped: KRIDA_TEST_DATABASE_URL is not set, nothing was verified");
            None
        }
    }
}

async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    extra: Option<(&str, &str)>,
    body: Option<Value>,
) -> (StatusCode, Value, Option<String>) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some((name, value)) = extra {
        builder = builder.header(name, value);
    }
    let request = if let Some(body) = body {
        builder.body(Body::from(body.to_string())).expect("request")
    } else {
        builder.body(Body::empty()).expect("request")
    };
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let set_cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.split(';').next().unwrap_or_default().to_owned());
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let value: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value, set_cookie)
}

async fn enrol(app: &axum::Router, cookie: &str, name: &str) -> (String, String) {
    let (status, body, _) = send(
        app,
        "POST",
        "/api/v1/enrollment-tokens",
        Some((header::COOKIE.as_str(), cookie)),
        Some(json!({ "label": name, "hours": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "token: {body}");
    let token = body["token"].as_str().expect("token").to_owned();
    let (status, body, _) = send(
        app,
        "POST",
        "/api/v1/agent/register",
        None,
        Some(json!({
            "enrollment_token": token,
            "machine_name": name,
            "os_version": "Windows 11 Pro",
            "agent_version": "0.1.0",
            "protocol_version": 1
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "enrolment: {body}");
    (
        body["pc_id"].as_str().expect("pc id").to_owned(),
        body["credential"].as_str().expect("credential").to_owned(),
    )
}

fn event(id: u128, pc_id: &str, kind: &str, category: &str) -> Value {
    json!({
        "event_id": format!("01920000-0000-7000-8000-{id:012}"),
        "pc_id": pc_id,
        "occurred_at": "2026-01-01T00:00:00Z",
        "kind": kind,
        "device": {
            "key": format!("serial:MEASURE-{category}"),
            "tier": "serial",
            "category": category,
            "name": "Measurement Device",
            "vendor_id": 1133,
            "product_id": 50076,
            "port": "USB 1"
        }
    })
}

async fn measure_scenario(base: &str, label: &str, category: &str, toggle: bool) {
    let schema = format!("ingest_measure_{}", uuid::Uuid::now_v7().simple());
    let admin = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(base)
        .await
        .expect("admin");
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&admin)
        .await
        .expect("schema");
    let url = format!("{base}?options=-c%20search_path%3D{schema}");
    let pool = db::connect(&url).await.expect("migrate");

    let config = Config {
        database_url: url,
        bind_addr: "127.0.0.1:0".parse().expect("addr"),
        session_ttl: Duration::from_secs(3600),
        heartbeat_interval_secs: 15,
        offline_after: Duration::from_secs(45),
        credential_max_age: Duration::from_secs(24 * 60 * 3600),
        cookie_secure: false,
        tls: None,
        web_dir: std::path::PathBuf::from("web/dist"),
        health_retention_days: 90,
        event_retention_days: 365,
        log_dir: None,
    };
    let state = AppState::new(pool.clone(), config);
    let router = build_router(state);
    let hash = hash_password(PASSWORD).expect("hash");
    store::create_user(&pool, "owner@test.local", "Owner", &hash, Role::Owner)
        .await
        .expect("owner");
    let (_, _, cookie) = send(
        &router,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "owner@test.local", "password": PASSWORD })),
    )
    .await;
    let cookie = cookie.expect("cookie");
    let (pc_id, credential) = enrol(&router, &cookie, "PC-MEASURE").await;

    let mut timings = Vec::new();
    for batch_index in 0u128..5 {
        let events: Vec<Value> = (0..200u128)
            .map(|n| {
                let id = batch_index * 200 + n + 1;
                let kind = if (toggle && n % 2 == 1) || category == "storage" {
                    "device_connected"
                } else {
                    "device_disconnected"
                };
                event(id, &pc_id, kind, category)
            })
            .collect();
        let body = json!({ "protocol_version": 1, "events": events });
        let authorization = format!("Bearer {credential}");
        let started = Instant::now();
        let (status, response, _) = send(
            &router,
            "POST",
            "/api/v1/agent/events",
            Some((header::AUTHORIZATION.as_str(), authorization.as_str())),
            Some(body),
        )
        .await;
        let elapsed = started.elapsed();
        assert_eq!(status, StatusCode::OK, "{response}");
        assert_eq!(response["accepted"], 200, "{response}");
        timings.push(elapsed);
    }
    timings.sort();
    let median = timings[timings.len() / 2];
    let max = timings[timings.len() - 1];
    println!(
        "{label}: 5x200-event HTTP batches, median {} ms, max {} ms, median {:.2} ms/event",
        median.as_millis(),
        max.as_millis(),
        median.as_secs_f64() * 1000.0 / 200.0,
    );
    assert!(
        max < Duration::from_secs(30),
        "{label} took {max:?}; ingestion is not completing in a usable time"
    );

    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&admin)
        .await
        .expect("drop schema");
    admin.close().await;
}

#[tokio::test]
#[ignore = "measurement, run explicitly with --ignored --nocapture"]
async fn ingest_batch_measurement() {
    let Some(base) = require_database() else {
        return;
    };
    measure_scenario(&base, "disconnect-burst", "keyboard", false).await;
    measure_scenario(&base, "toggle-burst", "keyboard", true).await;
    measure_scenario(&base, "storage-connect-burst", "storage", false).await;
}
