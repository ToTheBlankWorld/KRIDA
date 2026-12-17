//! End-to-end tests against a real PostgreSQL database.
//!
//! These are gated behind the `integration` feature because they need a live
//! server database. They exercise the HTTP surface exactly as a client would,
//! which is the only way to catch wiring mistakes such as a route that exists
//! but is missing from the permission table.
#![cfg(feature = "integration")]
// A skipped test must say so; suppressing output is what makes a silent skip
// possible in the first place.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use krida_core::rbac::Role;
use krida_core::timestamp;
use krida_server::auth::hash_password;
use krida_server::ratelimit::{Limits, RequestLimiter};
use krida_server::routes::catalogue::{Access, ROUTES};
use krida_server::{AppState, Config, build_router, db, engine, store};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

/// Owner password used by the tests. Never a real credential.
const PASSWORD: &str = "integration-test-password";

struct Harness {
    state: AppState,
    pool: PgPool,
    schema: String,
}

impl Harness {
    async fn new(base_url: &str) -> Self {
        Self::with_web_dir(base_url, std::path::PathBuf::from("/nonexistent/web-dist")).await
    }

    async fn with_web_dir(base_url: &str, web_dir: std::path::PathBuf) -> Self {
        let schema = format!("it_{}", uuid::Uuid::now_v7().simple());
        let admin = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(std::time::Duration::from_secs(5))
            .connect(base_url)
            .await
            .unwrap_or_else(|error| {
                panic!("cannot reach KRIDA_TEST_DATABASE_URL ({error}); is PostgreSQL running?")
            });
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
            .execute(&admin)
            .await
            .expect("create schema");

        // The pool must see only its own schema, so search_path is set on every
        // connection at open time rather than once per session.
        let url = format!("{base_url}?options=-c%20search_path%3D{schema}");
        let pool = db::connect(&url).await.expect("connect with migrations");

        let config = Config {
            database_url: url,
            bind_addr: "127.0.0.1:0".parse().expect("addr"),
            session_ttl: std::time::Duration::from_secs(3600),
            heartbeat_interval_secs: 15,
            offline_after: std::time::Duration::from_secs(45),
            credential_max_age: std::time::Duration::from_secs(24 * 60 * 3600),
            cookie_secure: false,
            tls: None,
            web_dir,
            health_retention_days: 90,
            event_retention_days: 365,
            log_dir: None,
        };

        let state = AppState::new(pool.clone(), config);
        admin.close().await;

        let hash = hash_password(PASSWORD).expect("hash");
        store::create_user(&pool, "owner@test.local", "Owner", &hash, Role::Owner)
            .await
            .expect("owner");

        Self {
            state,
            pool,
            schema,
        }
    }

    fn router(&self) -> axum::Router {
        build_router(self.state.clone())
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let schema = self.schema.clone();
        let url = self.state.config.database_url.clone();
        // Dropping the schema keeps repeated runs from accumulating state. The
        // runtime is created here because Drop cannot await.
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                if let Ok(pool) = sqlx::postgres::PgPoolOptions::new()
                    .max_connections(1)
                    .connect(&url)
                    .await
                {
                    let _ =
                        sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
                            .execute(&pool)
                            .await;
                    pool.close().await;
                }
            });
        }
    }
}

async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value, Option<String>) {
    send_with(
        app,
        method,
        uri,
        cookie.map(|c| (header::COOKIE.as_str(), c)),
        body,
    )
    .await
}

/// Sends a request carrying an agent bearer credential.
async fn send_agent(
    app: &axum::Router,
    credential: &str,
    body: Option<Value>,
) -> (StatusCode, Value, Option<String>) {
    let value = format!("Bearer {credential}");
    send_with(
        app,
        "POST",
        "/api/v1/agent/events",
        Some((header::AUTHORIZATION.as_str(), value.as_str())),
        body,
    )
    .await
}

async fn send_with(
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

/// Sends a raw body with a chosen content type, returning the status and any
/// JSON error or result body.
async fn send_raw_body(
    app: &axum::Router,
    method: &str,
    uri: &str,
    cookie: Option<&str>,
    content_type: Option<&str>,
    body: &[u8],
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    let request = builder.body(Body::from(body.to_vec())).expect("request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let value: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

async fn send_csv(
    app: &axum::Router,
    uri: &str,
    cookie: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    send_raw_body(
        app,
        "POST",
        uri,
        cookie,
        Some("text/csv; charset=utf-8"),
        body.as_bytes(),
    )
    .await
}

async fn owner_cookie(app: &axum::Router) -> String {
    let (status, _, cookie) = send(
        app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "owner@test.local", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "owner login must succeed");
    cookie.expect("session cookie")
}

async fn enrol(app: &axum::Router, cookie: &str, name: &str) -> (String, String, String) {
    let (status, body, _) = send(
        app,
        "POST",
        "/api/v1/enrollment-tokens",
        Some(cookie),
        Some(json!({ "label": name, "hours": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "token creation failed: {body}");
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
    assert_eq!(status, StatusCode::OK, "enrolment failed: {body}");
    (
        body["pc_id"].as_str().expect("pc id").to_owned(),
        body["credential"].as_str().expect("credential").to_owned(),
        token,
    )
}

fn device_event(event_id: &str, pc_id: &str, kind: &str) -> Value {
    json!({
        "event_id": event_id,
        "pc_id": pc_id,
        "occurred_at": "2026-01-01T00:00:00Z",
        "kind": kind,
        "device": {
            "key": "serial:KB-001",
            "tier": "serial",
            "category": "keyboard",
            "name": "Test Keyboard",
            "vendor_id": 1133,
            "product_id": 50076,
            "port": "USB 1"
        }
    })
}

fn event_id(n: u128) -> String {
    format!("01920000-0000-7000-8000-{n:012}")
}

/// Builds a device event with a current occurrence time and explicit device fields.
fn batch_event(
    id: &str,
    pc_id: &str,
    kind: &str,
    key: &str,
    category: &str,
    name: &str,
    port: Option<&str>,
) -> Value {
    json!({
        "event_id": id,
        "pc_id": pc_id,
        "occurred_at": timestamp::format(timestamp::now()),
        "kind": kind,
        "device": {
            "key": key,
            "tier": "serial",
            "category": category,
            "name": name,
            "vendor_id": 1133,
            "product_id": 50076,
            "port": port
        }
    })
}

/// Builds an agent lifecycle event, which carries no device.
fn agent_event(id: &str, pc_id: &str, kind: &str) -> Value {
    json!({
        "event_id": id,
        "pc_id": pc_id,
        "occurred_at": timestamp::format(timestamp::now()),
        "kind": kind,
        "device": null
    })
}

/// Reads the test database URL, or skips the test while saying so.
///
/// A test that returns early without a word is indistinguishable from a test
/// that passed. The message costs one line of output and prevents a green run
/// that proved nothing.
fn require_database() -> Option<String> {
    match std::env::var("KRIDA_TEST_DATABASE_URL") {
        Ok(url) => Some(url),
        Err(_) => {
            println!("skipped: KRIDA_TEST_DATABASE_URL is not set, nothing was verified");
            None
        }
    }
}

/// Waits until at least `expected` requests are blocked on PostgreSQL behind the
/// caller's lock. The caller holds a lock that makes the requests queue, so this
/// turns "start two requests at the same time" into a deterministic overlap:
/// return only once both sessions are visibly waiting with the given statement.
///
/// The observation uses its own connection from the pool rather than the
/// blocking transaction, so it sees the connections the requests opened.
async fn wait_for_blocked_requests(pool: &PgPool, statement: &str, expected: i64) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let blocked: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND pid <> pg_backend_pid() \
               AND wait_event_type = 'Lock' AND query LIKE '%' || $1 || '%'",
        )
        .bind(statement)
        .fetch_one(pool)
        .await
        .expect("read pg_stat_activity");
        if blocked >= expected {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "expected {expected} requests blocked on {statement}, saw {blocked}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn unauthenticated_requests_are_refused() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();

    for path in [
        "/api/v1/pcs",
        "/api/v1/alerts",
        "/api/v1/alert-rules",
        "/api/v1/events",
        "/api/v1/overview",
        "/api/v1/audit",
        "/api/v1/users",
        "/api/v1/auth/me",
    ] {
        let (status, _, _) = send(&app, "GET", path, None, None).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "{path} must require a session"
        );
    }
}

#[tokio::test]
async fn forged_session_cookie_is_rejected() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();

    let forged = format!("krida_session={}", "0".repeat(64));
    let (status, _, _) = send(&app, "GET", "/api/v1/pcs", Some(&forged), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn enrolment_tokens_are_single_use() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (_, _, token) = enrol(&app, &cookie, "PC-1").await;

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/agent/register",
        None,
        Some(json!({
            "enrollment_token": token,
            "machine_name": "PC-2",
            "os_version": "Windows 11 Pro",
            "agent_version": "0.1.0",
            "protocol_version": 1
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "invalid_enrollment_token");
}

#[tokio::test]
async fn an_agent_cannot_post_events_for_another_pc() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (_, credential, _) = enrol(&app, &cookie, "PC-1").await;
    let (other, _, _) = enrol(&app, &cookie, "PC-2").await;

    let (status, _, _) = send_agent(
        &app,
        &credential,
        Some(json!({
            "protocol_version": 1,
            "events": [device_event(&event_id(1), &other, "device_connected")]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn ingestion_is_idempotent() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-1").await;

    let batch = json!({
        "protocol_version": 1,
        "events": [device_event(&event_id(2), &pc_id, "device_connected")]
    });

    let (status, body, _) = send_agent(&app, &credential, Some(batch.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["accepted"], 1);

    let (status, body, _) = send_agent(&app, &credential, Some(batch)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["accepted"], 0);
    assert_eq!(body["duplicates"], 1);

    let events = store::recent_events(&harness.pool, pc_id.parse().expect("pc id"), 50)
        .await
        .expect("events");
    assert_eq!(
        events.len(),
        1,
        "the replay must not have stored a second row"
    );
}

#[tokio::test]
async fn ingested_batches_apply_device_state_like_sequential_events() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-BATCH-STATE").await;
    let pc_uuid: uuid::Uuid = pc_id.parse().expect("pc id");

    let key = "serial:BATCH-ST-1";
    let first_batch = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(100), &pc_id, "device_connected", key, "storage", "Storage A", Some("USB 1")),
            batch_event(&event_id(101), &pc_id, "device_disconnected", key, "storage", "Storage A renamed", Some("USB 2")),
            agent_event(&event_id(102), &pc_id, "agent_started"),
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(first_batch.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], 3, "{body}");
    assert_eq!(body["duplicates"], 0, "{body}");
    assert_eq!(body["rejected"], 0, "{body}");

    let row: (
        uuid::Uuid,
        String,
        Option<String>,
        bool,
        Option<time::OffsetDateTime>,
        time::OffsetDateTime,
        time::OffsetDateTime,
    ) = sqlx::query_as(
        "SELECT id, name, port, present, absent_since, first_seen, last_seen \
         FROM devices WHERE pc_id = $1 AND stable_key = $2",
    )
    .bind(pc_uuid)
    .bind(key)
    .fetch_one(&harness.pool)
    .await
    .expect("device row");
    assert_eq!(row.1, "Storage A renamed", "last snapshot wins");
    assert_eq!(row.2.as_deref(), Some("USB 2"));
    assert!(!row.3, "the final event disconnected the device");
    assert!(
        row.4.is_some(),
        "a newly absent device records when it left"
    );
    let device_id = row.0;
    let first_seen = row.5;
    let first_last_seen = row.6;
    assert!(first_last_seen >= first_seen);

    // Stored payloads and device links match the original report.
    let stored_events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM device_events WHERE pc_id = $1")
            .bind(pc_uuid)
            .fetch_one(&harness.pool)
            .await
            .expect("event count");
    assert_eq!(stored_events, 3);
    let (payload, linked_device): (Value, Option<uuid::Uuid>) =
        sqlx::query_as("SELECT payload, device_id FROM device_events WHERE id = $1")
            .bind(event_id(100).parse::<uuid::Uuid>().expect("event id"))
            .fetch_one(&harness.pool)
            .await
            .expect("event row");
    assert_eq!(payload, first_batch["events"][0]);
    assert_eq!(linked_device, Some(device_id));
    let system_link: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT device_id FROM device_events WHERE id = $1")
            .bind(event_id(102).parse::<uuid::Uuid>().expect("event id"))
            .fetch_one(&harness.pool)
            .await
            .expect("system event");
    assert!(system_link.is_none());

    // A later disconnect keeps the original absence timestamp and first_seen.
    let absent_before = row.4.expect("absent since");
    let second_batch = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(103), &pc_id, "device_disconnected", key, "storage", "Storage B", Some("USB 3")),
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(second_batch)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], 1, "{body}");
    let after_repeat: (
        String,
        Option<String>,
        bool,
        Option<time::OffsetDateTime>,
        time::OffsetDateTime,
        time::OffsetDateTime,
    ) = sqlx::query_as(
        "SELECT name, port, present, absent_since, first_seen, last_seen \
         FROM devices WHERE id = $1",
    )
    .bind(device_id)
    .fetch_one(&harness.pool)
    .await
    .expect("device after repeat");
    assert_eq!(after_repeat.0, "Storage B");
    assert_eq!(after_repeat.1.as_deref(), Some("USB 3"));
    assert!(!after_repeat.2);
    assert_eq!(after_repeat.3, Some(absent_before));
    assert_eq!(after_repeat.4, first_seen);
    assert!(after_repeat.5 >= first_last_seen);

    // An arrival clears absence; first_seen is still preserved.
    let third_batch = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(104), &pc_id, "device_connected", key, "storage", "Storage C", None),
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(third_batch)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let after_connect: (
        String,
        Option<String>,
        bool,
        Option<time::OffsetDateTime>,
        time::OffsetDateTime,
    ) = sqlx::query_as(
        "SELECT name, port, present, absent_since, first_seen FROM devices WHERE id = $1",
    )
    .bind(device_id)
    .fetch_one(&harness.pool)
    .await
    .expect("device after connect");
    assert_eq!(after_connect.0, "Storage C");
    assert_eq!(after_connect.1, None);
    assert!(after_connect.2);
    assert_eq!(after_connect.3, None, "presence clears absence");
    assert_eq!(after_connect.4, first_seen);

    // A connect followed by a disconnect in the same batch starts a fresh
    // absence window instead of reusing the old timestamp.
    sqlx::query("UPDATE devices SET absent_since = '2020-01-01T00:00:00Z' WHERE id = $1")
        .bind(device_id)
        .execute(&harness.pool)
        .await
        .expect("seed old absence");
    let fourth_batch = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(105), &pc_id, "device_connected", key, "storage", "Storage D", Some("USB 4")),
            batch_event(&event_id(106), &pc_id, "device_disconnected", key, "storage", "Storage E", None),
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(fourth_batch)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let reset: (String, bool, Option<time::OffsetDateTime>) =
        sqlx::query_as("SELECT name, present, absent_since FROM devices WHERE id = $1")
            .bind(device_id)
            .fetch_one(&harness.pool)
            .await
            .expect("device after reset");
    assert_eq!(reset.0, "Storage E");
    assert!(!reset.1);
    let reset_at = reset.2.expect("new absence timestamp");
    assert!(
        reset_at > timestamp::parse("2021-01-01T00:00:00Z").expect("cutoff"),
        "a connect then disconnect in one batch must reset absent_since, got {reset_at}"
    );

    // A brand-new device that arrives and leaves within one batch ends absent.
    let fifth_batch = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(107), &pc_id, "device_connected", "serial:BATCH-ST-2", "storage", "New X", Some("USB 5")),
            batch_event(&event_id(108), &pc_id, "device_disconnected", "serial:BATCH-ST-2", "storage", "New Y", None),
            batch_event(&event_id(109), &pc_id, "device_disconnected", "serial:BATCH-ST-2", "storage", "New Z", None),
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(fifth_batch)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let new_device: (String, bool, Option<time::OffsetDateTime>, i64) = sqlx::query_as(
        "SELECT name, present, absent_since, \
             (SELECT count(*) FROM devices WHERE pc_id = $1 AND stable_key = 'serial:BATCH-ST-2') \
         FROM devices WHERE pc_id = $1 AND stable_key = 'serial:BATCH-ST-2'",
    )
    .bind(pc_uuid)
    .fetch_one(&harness.pool)
    .await
    .expect("new device");
    assert_eq!(new_device.0, "New Z");
    assert!(!new_device.1);
    assert!(new_device.2.is_some());
    assert_eq!(new_device.3, 1, "one row per stable key");
}

#[tokio::test]
async fn duplicate_identifiers_in_one_batch_store_once_and_count_as_duplicates() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-BATCH-DUP").await;
    let pc_uuid: uuid::Uuid = pc_id.parse().expect("pc id");

    let duplicate = event_id(200);
    let first_batch = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&duplicate, &pc_id, "device_connected", "serial:DUP-1", "storage", "First Name", Some("USB 1")),
            batch_event(&duplicate, &pc_id, "device_disconnected", "serial:DUP-1", "storage", "Second Name", Some("USB 2")),
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(first_batch.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], 1, "{body}");
    assert_eq!(body["duplicates"], 1, "{body}");

    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM device_events WHERE pc_id = $1")
        .bind(pc_uuid)
        .fetch_one(&harness.pool)
        .await
        .expect("stored count");
    assert_eq!(stored, 1, "the repeated identifier must be stored once");
    let payload: Value = sqlx::query_scalar("SELECT payload FROM device_events WHERE id = $1")
        .bind(duplicate.parse::<uuid::Uuid>().expect("duplicate id"))
        .fetch_one(&harness.pool)
        .await
        .expect("payload");
    assert_eq!(
        payload["device"]["name"], "First Name",
        "the first occurrence is the stored evidence"
    );
    let device: (String, bool, Option<time::OffsetDateTime>) = sqlx::query_as(
        "SELECT name, present, absent_since FROM devices WHERE pc_id = $1 AND stable_key = 'serial:DUP-1'",
    )
    .bind(pc_uuid)
    .fetch_one(&harness.pool)
    .await
    .expect("device");
    assert_eq!(device.0, "Second Name");
    assert!(!device.1);
    assert!(device.2.is_some());

    // Replaying the whole batch writes neither events nor a second device row.
    let (status, body, _) = send_agent(&app, &credential, Some(first_batch)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], 0, "{body}");
    assert_eq!(body["duplicates"], 2, "{body}");
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM device_events WHERE pc_id = $1), \
                (SELECT count(*) FROM devices WHERE pc_id = $1)",
    )
    .bind(pc_uuid)
    .fetch_one(&harness.pool)
    .await
    .expect("counts");
    assert_eq!(counts, (1, 1));
}

#[tokio::test]
async fn concurrent_batches_for_one_pc_store_each_event_once() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-BATCH-CONC").await;
    let pc_uuid: uuid::Uuid = pc_id.parse().expect("pc id");

    // Two overlapping deliveries for the same PC (for example a retry racing the
    // original request) carry the same events in opposite order. The liveness
    // update locks the PC row first, serialising the two transactions, and the
    // primary-key conflict keeps the overlap from storing any event twice.
    let first = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(700), &pc_id, "device_connected", "serial:CONC-1", "storage", "Conc A", Some("USB 1")),
            batch_event(&event_id(701), &pc_id, "device_disconnected", "serial:CONC-1", "storage", "Conc B", Some("USB 1")),
            batch_event(&event_id(702), &pc_id, "device_connected", "serial:CONC-2", "storage", "Conc C", Some("USB 2")),
        ]
    });
    let second = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(702), &pc_id, "device_connected", "serial:CONC-2", "storage", "Conc C", Some("USB 2")),
            batch_event(&event_id(701), &pc_id, "device_disconnected", "serial:CONC-1", "storage", "Conc B", Some("USB 1")),
            batch_event(&event_id(700), &pc_id, "device_connected", "serial:CONC-1", "storage", "Conc A", Some("USB 1")),
        ]
    });
    let submit = |body: Value| {
        let app = app.clone();
        let credential = credential.clone();
        tokio::spawn(async move { send_agent(&app, &credential, Some(body)).await })
    };
    let timeout = std::time::Duration::from_secs(10);
    let (left, right) = tokio::join!(
        tokio::time::timeout(timeout, submit(first)),
        tokio::time::timeout(timeout, submit(second)),
    );
    let (left_status, left_body, _) = left.expect("first batch timed out").expect("first task");
    let (right_status, right_body, _) =
        right.expect("second batch timed out").expect("second task");
    assert_eq!(left_status, StatusCode::OK, "{left_body}");
    assert_eq!(right_status, StatusCode::OK, "{right_body}");
    let accepted = left_body["accepted"].as_u64().expect("left accepted")
        + right_body["accepted"].as_u64().expect("right accepted");
    let duplicates = left_body["duplicates"].as_u64().expect("left duplicates")
        + right_body["duplicates"].as_u64().expect("right duplicates");
    assert_eq!(accepted, 3, "each unique event is stored by one request");
    assert_eq!(duplicates, 3, "the overlap is acknowledged as duplicates");

    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM device_events WHERE pc_id = $1), \
                (SELECT count(*) FROM devices WHERE pc_id = $1)",
    )
    .bind(pc_uuid)
    .fetch_one(&harness.pool)
    .await
    .expect("counts");
    assert_eq!(counts, (3, 2));
}

#[tokio::test]
async fn invalid_foreign_protocol_and_oversized_batches_write_nothing() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-BATCH-GUARD").await;
    let (other, _, _) = enrol(&app, &cookie, "PC-BATCH-OTHER").await;
    let pc_uuid: uuid::Uuid = pc_id.parse().expect("pc id");

    let liveness = || async {
        let last_seen: Option<time::OffsetDateTime> =
            sqlx::query_scalar("SELECT last_seen_at FROM pcs WHERE id = $1")
                .bind(pc_uuid)
                .fetch_one(&harness.pool)
                .await
                .expect("liveness");
        last_seen
    };
    let counts = || async {
        let counts: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM device_events WHERE pc_id = $1), \
                    (SELECT count(*) FROM devices WHERE pc_id = $1)",
        )
        .bind(pc_uuid)
        .fetch_one(&harness.pool)
        .await
        .expect("counts");
        counts
    };

    // Put liveness at a recognisable stale value; rejected batches must not
    // touch it, while a valid batch must.
    let stale = timestamp::parse("2020-01-01T00:00:00Z").expect("timestamp");
    sqlx::query("UPDATE pcs SET last_seen_at = $2 WHERE id = $1")
        .bind(pc_uuid)
        .bind(stale)
        .execute(&harness.pool)
        .await
        .expect("seed liveness");

    // One malformed event rejects the whole batch before liveness is written.
    let invalid = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(300), &pc_id, "device_connected", "serial:G-1", "storage", "Good", Some("USB 1")),
            {
                "event_id": event_id(301),
                "pc_id": pc_id,
                "occurred_at": timestamp::format(timestamp::now()),
                "kind": "device_connected",
                "device": null
            }
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(invalid)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "malformed_payload", "{body}");
    assert_eq!(counts().await, (0, 0));
    assert_eq!(liveness().await, Some(stale));

    // A foreign pc_id rejects the batch before any row or liveness write.
    let foreign = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(302), &pc_id, "device_connected", "serial:G-2", "storage", "Own", Some("USB 2")),
            batch_event(&event_id(303), &other, "device_connected", "serial:G-3", "storage", "Foreign", Some("USB 3"))
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(foreign)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "permission_denied", "{body}");
    assert_eq!(counts().await, (0, 0));
    assert_eq!(liveness().await, Some(stale));

    // Wrong protocol version is refused before validation or writes.
    let wrong_protocol = json!({
        "protocol_version": 2,
        "events": [
            batch_event(&event_id(304), &pc_id, "device_connected", "serial:G-4", "storage", "Future", Some("USB 4"))
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(wrong_protocol)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "unsupported_protocol", "{body}");
    assert_eq!(counts().await, (0, 0));
    assert_eq!(liveness().await, Some(stale));

    // More than 200 events is refused before writes.
    let oversized_events: Vec<Value> = (0..=krida_core::event::MAX_BATCH_EVENTS)
        .map(|n| agent_event(&event_id(400 + n as u128), &pc_id, "agent_started"))
        .collect();
    let oversized = json!({ "protocol_version": 1, "events": oversized_events });
    let (status, body, _) = send_agent(&app, &credential, Some(oversized)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "batch_too_large", "{body}");
    assert_eq!(counts().await, (0, 0));
    assert_eq!(liveness().await, Some(stale));

    // A valid empty batch is accepted and proves liveness once.
    let (status, body, _) = send_agent(
        &app,
        &credential,
        Some(json!({ "protocol_version": 1, "events": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], 0, "{body}");
    assert_eq!(body["duplicates"], 0, "{body}");
    assert_eq!(body["rejected"], 0, "{body}");
    assert!(
        liveness().await.expect("liveness") > stale,
        "a valid batch refreshes liveness"
    );
}

#[tokio::test]
async fn a_database_failure_rolls_back_the_whole_batch_and_retry_succeeds() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-BATCH-ATOMIC").await;
    let pc_uuid: uuid::Uuid = pc_id.parse().expect("pc id");

    let failing_id = event_id(502);
    sqlx::query(
        "CREATE FUNCTION fail_batch_event() RETURNS trigger AS $$ \
         BEGIN \
             IF NEW.id = '01920000-0000-7000-8000-000000000502'::uuid THEN \
                 RAISE EXCEPTION 'injected batch failure'; \
             END IF; \
             RETURN NEW; \
         END; \
         $$ LANGUAGE plpgsql",
    )
    .execute(&harness.pool)
    .await
    .expect("fail function");
    sqlx::query(
        "CREATE TRIGGER fail_batch_event_trigger BEFORE INSERT ON device_events \
         FOR EACH ROW EXECUTE FUNCTION fail_batch_event()",
    )
    .execute(&harness.pool)
    .await
    .expect("fail trigger");

    let stale = timestamp::parse("2020-01-01T00:00:00Z").expect("timestamp");
    sqlx::query("UPDATE pcs SET last_seen_at = $2 WHERE id = $1")
        .bind(pc_uuid)
        .bind(stale)
        .execute(&harness.pool)
        .await
        .expect("seed liveness");

    let batch = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(501), &pc_id, "device_connected", "serial:TXN-1", "storage", "First", Some("USB 1")),
            batch_event(&failing_id, &pc_id, "device_disconnected", "serial:TXN-1", "storage", "Second", Some("USB 2"))
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(batch.clone())).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(body["code"], "internal_error", "{body}");

    let counts: (i64, i64, Option<time::OffsetDateTime>) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM device_events WHERE pc_id = $1), \
                (SELECT count(*) FROM devices WHERE pc_id = $1), \
                (SELECT last_seen_at FROM pcs WHERE id = $1)",
    )
    .bind(pc_uuid)
    .fetch_one(&harness.pool)
    .await
    .expect("post-failure state");
    assert_eq!(counts.0, 0, "no event from the failed batch survives");
    assert_eq!(counts.1, 0, "no device from the failed batch survives");
    assert_eq!(counts.2, Some(stale), "liveness rolled back with the batch");

    // Remove the injected fault and replay the same batch: the agent's retry
    // stores both events exactly once.
    sqlx::query("DROP TRIGGER fail_batch_event_trigger ON device_events")
        .execute(&harness.pool)
        .await
        .expect("drop trigger");
    sqlx::query("DROP FUNCTION fail_batch_event()")
        .execute(&harness.pool)
        .await
        .expect("drop function");
    let (status, body, _) = send_agent(&app, &credential, Some(batch)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], 2, "{body}");
    assert_eq!(body["duplicates"], 0, "{body}");
    let retried: (i64, i64, Option<time::OffsetDateTime>) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM device_events WHERE pc_id = $1), \
                (SELECT count(*) FROM devices WHERE pc_id = $1), \
                (SELECT last_seen_at FROM pcs WHERE id = $1)",
    )
    .bind(pc_uuid)
    .fetch_one(&harness.pool)
    .await
    .expect("post-retry state");
    assert_eq!(retried.0, 2);
    assert_eq!(retried.1, 1);
    assert!(
        retried.2.expect("retry liveness") > stale,
        "the retry committed liveness alongside the rows"
    );
}

#[tokio::test]
async fn batch_alerts_cover_only_stored_events_and_do_not_repeat_on_replay() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-BATCH-ALERT").await;
    let pc_uuid: uuid::Uuid = pc_id.parse().expect("pc id");

    let duplicate = event_id(600);
    let strangers = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&duplicate, &pc_id, "unknown_device", "serial:UNK-1", "other", "Stranger 1", Some("USB 1")),
            batch_event(&duplicate, &pc_id, "unknown_device", "serial:UNK-1", "other", "Stranger 1", Some("USB 1")),
            batch_event(&event_id(601), &pc_id, "unknown_device", "serial:UNK-2", "other", "Stranger 2", Some("USB 2"))
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(strangers.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], 2, "{body}");
    assert_eq!(body["duplicates"], 1, "{body}");
    let alerts: Vec<(String, Option<uuid::Uuid>, Option<uuid::Uuid>)> = sqlx::query_as(
        "SELECT kind, device_id, event_id FROM alerts WHERE kind = 'unknown_device' ORDER BY created_at",
    )
    .fetch_all(&harness.pool)
    .await
    .expect("unknown alerts");
    assert_eq!(alerts.len(), 2, "one alert per stored unknown device");
    for (_, _, event) in &alerts {
        assert!(event.is_some(), "an alert must point at a stored event");
    }
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM device_events WHERE pc_id = $1 AND kind = 'unknown_device'",
    )
    .bind(pc_uuid)
    .fetch_one(&harness.pool)
    .await
    .expect("stored");
    assert_eq!(stored, 2);

    let (status, body, _) = send_agent(&app, &credential, Some(strangers)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], 0, "{body}");
    assert_eq!(body["duplicates"], 3, "{body}");
    let alerts_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM alerts WHERE kind = 'unknown_device'")
            .fetch_one(&harness.pool)
            .await
            .expect("alert count");
    assert_eq!(alerts_after, 2, "a replay must not raise alerts again");

    // Three disconnects of one protected keyboard in one batch cross the
    // repeated-removals threshold once and point at a stored batch event.
    let removals = json!({
        "protocol_version": 1,
        "events": [
            batch_event(&event_id(610), &pc_id, "device_disconnected", "serial:BATCH-KB", "keyboard", "Keyboard", Some("USB 3")),
            batch_event(&event_id(611), &pc_id, "device_disconnected", "serial:BATCH-KB", "keyboard", "Keyboard", Some("USB 3")),
            batch_event(&event_id(612), &pc_id, "device_disconnected", "serial:BATCH-KB", "keyboard", "Keyboard", Some("USB 3"))
        ]
    });
    let (status, body, _) = send_agent(&app, &credential, Some(removals.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let repeated: Vec<(Option<uuid::Uuid>, String)> = sqlx::query_as(
        "SELECT event_id, detail FROM alerts WHERE kind = 'repeated_removals' AND pc_id = $1",
    )
    .bind(pc_uuid)
    .fetch_all(&harness.pool)
    .await
    .expect("repeated alert");
    assert_eq!(repeated.len(), 1, "one alert per incident");
    let evidence = repeated[0].0.expect("evidence event");
    // All events in the batch are committed before alert rules run, so the first
    // disconnect in request order already counts the whole batch. The evidence
    // is therefore the first event, not the third as in the old per-event loop.
    assert_eq!(evidence, event_id(610).parse::<uuid::Uuid>().expect("uuid"));
    assert!(
        repeated[0].1.contains("disconnected 3 times"),
        "the count covers the whole committed batch: {}",
        repeated[0].1
    );
    let evidence_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM device_events WHERE id = $1 AND kind = 'device_disconnected'",
    )
    .bind(evidence)
    .fetch_one(&harness.pool)
    .await
    .expect("evidence row");
    assert_eq!(evidence_rows, 1);

    let (status, body, _) = send_agent(&app, &credential, Some(removals)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], 0, "{body}");
    assert_eq!(body["duplicates"], 3, "{body}");
    let repeated_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM alerts WHERE kind = 'repeated_removals'")
            .fetch_one(&harness.pool)
            .await
            .expect("repeated count");
    assert_eq!(repeated_after, 1, "cooldown and replay keep one alert");
}

#[tokio::test]
async fn removing_a_protected_peripheral_raises_an_alert() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-1").await;

    let connected = json!({
        "protocol_version": 1,
        "events": [device_event(&event_id(3), &pc_id, "device_connected")]
    });
    send_agent(&app, &credential, Some(connected)).await;

    let removed = json!({
        "protocol_version": 1,
        "events": [device_event(&event_id(4), &pc_id, "device_disconnected")]
    });
    send_agent(&app, &credential, Some(removed)).await;

    // Ingestion marks the device absent; the sweep is what turns that into an
    // alert once the rule's verification window has passed. The test compresses
    // the window instead of sleeping, and drives the same code the timer does.
    store::update_alert_rule(
        &harness.pool,
        "peripheral_removed",
        store::AlertRuleUpdate {
            verification_secs: Some(0),
            ..Default::default()
        },
    )
    .await
    .expect("rule");
    engine::sweep(&harness.state).await.expect("sweep");

    let (status, body, _) = send(&app, "GET", "/api/v1/alerts", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK);
    let alerts = body["alerts"].as_array().expect("alerts");
    assert!(
        alerts
            .iter()
            .any(|alert| alert["kind"] == "peripheral_removed"),
        "expected a peripheral_removed alert, got {body}"
    );
    assert!(
        alerts.iter().all(|alert| alert["event_id"].is_string()),
        "an engine alert must point at the event that justified it"
    );
}

#[tokio::test]
async fn the_audit_log_cannot_be_edited() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let _cookie = owner_cookie(&app).await;

    let update = sqlx::query("UPDATE audit_log SET action = 'tampered'")
        .execute(&harness.pool)
        .await;
    assert!(update.is_err(), "audit_log must reject updates");

    let delete = sqlx::query("DELETE FROM audit_log")
        .execute(&harness.pool)
        .await;
    assert!(delete.is_err(), "audit_log must reject deletes");
}

#[tokio::test]
async fn roles_cannot_reach_beyond_their_permissions() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();

    let hash = hash_password(PASSWORD).expect("hash");
    for (email, role) in [
        ("viewer@test.local", Role::Viewer),
        ("technician@test.local", Role::Technician),
        ("manager@test.local", Role::Manager),
    ] {
        store::create_user(&harness.pool, email, "Person", &hash, role)
            .await
            .expect("user");
    }

    for email in [
        "viewer@test.local",
        "technician@test.local",
        "manager@test.local",
    ] {
        let (status, _, cookie) = send(
            &app,
            "POST",
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": email, "password": PASSWORD })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let cookie = cookie.expect("cookie");

        let (status, _, _) = send(
            &app,
            "POST",
            "/api/v1/users",
            Some(&cookie),
            Some(json!({
                "email": "x@test.local",
                "display_name": "X",
                "password": "another-test-password",
                "role": "owner"
            })),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "{email} must not create users"
        );
    }
}

#[tokio::test]
async fn a_deactivated_operator_loses_access_immediately() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;

    let hash = hash_password(PASSWORD).expect("hash");
    let manager = store::create_user(
        &harness.pool,
        "manager@test.local",
        "Manager",
        &hash,
        Role::Manager,
    )
    .await
    .expect("manager");
    let (_, _, manager_cookie) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "manager@test.local", "password": PASSWORD })),
    )
    .await;
    let manager_cookie = manager_cookie.expect("cookie");

    let (status, _, _) = send(&app, "GET", "/api/v1/overview", Some(&manager_cookie), None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = send(
        &app,
        "POST",
        &format!("/api/v1/users/{}/deactivate", manager.as_uuid()),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = send(&app, "GET", "/api/v1/overview", Some(&manager_cookie), None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "revoked sessions must stop working"
    );
}

#[tokio::test]
async fn password_change_requires_the_current_password_and_revokes_other_sessions() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();

    // Two live sessions for the same operator: the one that changes the
    // password must survive, the other must be revoked in the same transaction.
    let current = owner_cookie(&app).await;
    let (status, _, second) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "owner@test.local", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let other_session = second.expect("second session cookie");

    let new_password = "replacement-integration-password";

    // Bounds are checked before the current password so a weak choice never
    // reveals whether the supplied current password was correct.
    for weak in ["too-short", &"x".repeat(257)] {
        let (status, body, _) = send(
            &app,
            "POST",
            "/api/v1/auth/password",
            Some(&current),
            Some(json!({ "current_password": PASSWORD, "new_password": weak })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "weak_password", "{body}");
    }

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/auth/password",
        Some(&current),
        Some(json!({ "current_password": "wrong-current-password", "new_password": new_password })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_current_password", "{body}");

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/auth/password",
        Some(&current),
        Some(json!({ "current_password": PASSWORD, "new_password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "password_unchanged", "{body}");

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/auth/password",
        Some(&current),
        Some(json!({ "current_password": PASSWORD, "new_password": new_password })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "ok");

    let (status, body, _) = send(&app, "GET", "/api/v1/auth/me", Some(&current), None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the session that changed the password must stay usable: {body}"
    );
    let (status, _, _) = send(&app, "GET", "/api/v1/auth/me", Some(&other_session), None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "every other session must be revoked"
    );

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "owner@test.local", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let (status, body, cookie) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "owner@test.local", "password": new_password })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(cookie.is_some());

    let audited: String = sqlx::query_scalar(
        "SELECT metadata->>'revoked_sessions' FROM audit_log \
         WHERE action = 'user.password_change' AND actor_kind = 'user'",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("password change audit row");
    assert_eq!(audited, "1");
}

#[tokio::test]
async fn password_change_is_throttled_like_login() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;

    // Five wrong current passwords spend the per-email failure budget. The
    // sixth request is refused even when it carries the right password.
    for attempt in 1..=5 {
        let (status, body, _) = send(
            &app,
            "POST",
            "/api/v1/auth/password",
            Some(&cookie),
            Some(json!({
                "current_password": format!("wrong-current-password-{attempt}"),
                "new_password": "replacement-integration-password",
            })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/auth/password",
        Some(&cookie),
        Some(json!({
            "current_password": PASSWORD,
            "new_password": "replacement-integration-password",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["code"], "too_many_attempts", "{body}");
}

#[tokio::test]
async fn unknown_users_and_wrong_passwords_are_indistinguishable() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();

    let (known, body_known, _) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "owner@test.local", "password": "definitely-wrong" })),
    )
    .await;
    let (unknown, body_unknown, _) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "nobody@test.local", "password": "definitely-wrong" })),
    )
    .await;

    assert_eq!(known, StatusCode::UNAUTHORIZED);
    assert_eq!(known, unknown);
    assert_eq!(body_known, body_unknown);
}

/// Posts a heartbeat with an agent credential.
async fn heartbeat(app: &axum::Router, credential: &str) -> StatusCode {
    let value = format!("Bearer {credential}");
    let (status, _, _) = send_with(
        app,
        "POST",
        "/api/v1/agent/heartbeat",
        Some((header::AUTHORIZATION.as_str(), value.as_str())),
        Some(json!({
            "protocol_version": 1,
            "agent_version": "0.1.0",
            "uptime_secs": 1,
            "device_count": 0,
            "outbox_depth": 0
        })),
    )
    .await;
    status
}

/// Rotates the agent credential and returns the new secret.
async fn rotate(app: &axum::Router, credential: &str) -> (StatusCode, String) {
    let value = format!("Bearer {credential}");
    let (status, body, _) = send_with(
        app,
        "POST",
        "/api/v1/agent/credential/rotate",
        Some((header::AUTHORIZATION.as_str(), value.as_str())),
        Some(json!({})),
    )
    .await;
    (
        status,
        body["credential"].as_str().unwrap_or_default().to_owned(),
    )
}

#[tokio::test]
async fn an_agent_can_rotate_its_credential_and_the_old_one_stops_working() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;

    let (_pc_id, credential, _token) = enrol(&app, &cookie, "Rotation PC").await;
    assert_eq!(heartbeat(&app, &credential).await, StatusCode::OK);

    let (status, rotated) = rotate(&app, &credential).await;
    assert_eq!(status, StatusCode::OK, "rotation must succeed");
    assert_ne!(rotated, credential, "the replacement must be a new secret");

    assert_eq!(
        heartbeat(&app, &credential).await,
        StatusCode::UNAUTHORIZED,
        "the replaced credential must stop working immediately"
    );
    assert_eq!(heartbeat(&app, &rotated).await, StatusCode::OK);

    // Rotation is authenticated with the credential it replaces, so a
    // credential that is already dead cannot mint a live one.
    let (status, _) = rotate(&app, &credential).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // The event is in the audit trail, attributed to the PC rather than to a
    // system action, so the record distinguishes who did what.
    let (status, body, _) = send(&app, "GET", "/api/v1/audit?limit=200", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK);
    let entries = body["entries"].as_array().expect("entries");
    let rotation = entries
        .iter()
        .find(|entry| entry["action"] == "agent.credential.rotate")
        .expect("the rotation must be audited");
    assert_eq!(rotation["actor_kind"], "agent");
}

#[tokio::test]
async fn an_expired_agent_credential_is_refused_except_for_rotation() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;

    let (pc_id, credential, _token) = enrol(&app, &cookie, "Expiring PC").await;
    assert_eq!(heartbeat(&app, &credential).await, StatusCode::OK);
    let seen_before: time::OffsetDateTime =
        sqlx::query_scalar("SELECT last_seen_at FROM pcs WHERE id = $1")
            .bind(uuid::Uuid::parse_str(&pc_id).expect("pc id"))
            .fetch_one(&harness.pool)
            .await
            .expect("last seen");

    // Move the credential's issue time past the harness ceiling (60 days).
    // enrolled_at is the issue time of a credential that has never rotated.
    sqlx::query("UPDATE pcs SET enrolled_at = now() - interval '61 days' WHERE id = $1")
        .bind(uuid::Uuid::parse_str(&pc_id).expect("pc id"))
        .execute(&harness.pool)
        .await
        .expect("backdate credential");

    let value = format!("Bearer {credential}");
    let (status, body, _) = send_with(
        &app,
        "POST",
        "/api/v1/agent/heartbeat",
        Some((header::AUTHORIZATION.as_str(), value.as_str())),
        Some(json!({
            "protocol_version": 1,
            "agent_version": "0.1.0",
            "uptime_secs": 1,
            "device_count": 0,
            "outbox_depth": 0
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        body["code"], "credential_expired",
        "the agent needs a distinct code to know it should rotate: {body}"
    );

    // Events are refused by the same expiry check, not accepted first.
    let (status, body, _) = send_agent(
        &app,
        &credential,
        Some(json!({ "protocol_version": 1, "events": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "credential_expired");

    // A rejected expired request must not count as liveness.
    let seen_after: time::OffsetDateTime =
        sqlx::query_scalar("SELECT last_seen_at FROM pcs WHERE id = $1")
            .bind(uuid::Uuid::parse_str(&pc_id).expect("pc id"))
            .fetch_one(&harness.pool)
            .await
            .expect("last seen");
    assert_eq!(
        seen_after, seen_before,
        "refused requests must not refresh last_seen_at"
    );

    // Rotation must accept the expired credential: that is the only way back.
    let (status, rotated) = rotate(&app, &credential).await;
    assert_eq!(status, StatusCode::OK, "rotation of an expired credential");
    assert_ne!(rotated, credential);

    // The replaced credential is now simply unauthorised, not "expired".
    let stale = format!("Bearer {credential}");
    let (status, body, _) = send_with(
        &app,
        "POST",
        "/api/v1/agent/heartbeat",
        Some((header::AUTHORIZATION.as_str(), stale.as_str())),
        Some(json!({
            "protocol_version": 1,
            "agent_version": "0.1.0",
            "uptime_secs": 1,
            "device_count": 0,
            "outbox_depth": 0
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "unauthorized");

    // The fresh credential works even though enrolled_at is still 61 days old:
    // after a rotation the issue time is credential_rotated_at.
    assert_eq!(heartbeat(&app, &rotated).await, StatusCode::OK);
}

#[tokio::test]
async fn a_revoked_pc_cannot_authenticate_and_the_revocation_is_audited() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;

    let (pc_id, credential, _token) = enrol(&app, &cookie, "Revoked PC").await;
    assert_eq!(heartbeat(&app, &credential).await, StatusCode::OK);

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/pcs/{pc_id}/revoke"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "revocation failed: {body}");
    assert_eq!(body["revoked"], true);

    assert_eq!(
        heartbeat(&app, &credential).await,
        StatusCode::UNAUTHORIZED,
        "a revoked credential must not authenticate"
    );
    let (status, _) = rotate(&app, &credential).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a revoked PC must not be able to rotate a dead credential into a live one"
    );

    // Events are refused for the same reason: the credential no longer names a
    // PC, so the request never reaches the handler.
    let (status, _, _) = send_agent(
        &app,
        &credential,
        Some(json!({ "protocol_version": 1, "events": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // The fleet view says so, rather than showing a PC that silently stopped
    // reporting.
    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{pc_id}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !body["pc"]["revoked_at"].is_null(),
        "the PC must record when it was revoked: {body}"
    );

    // Revoking twice is a conflict rather than a silent success, so an operator
    // retrying a failed request cannot mistake it for a second revocation.
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/pcs/{pc_id}/revoke"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a second revocation must be refused: {body}"
    );
    assert_eq!(
        body["code"], "already_revoked",
        "the conflict must name its cause: {body}"
    );

    let (status, body, _) = send(&app, "GET", "/api/v1/audit?limit=200", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK);
    let entries = body["entries"].as_array().expect("entries");
    let revocation = entries
        .iter()
        .find(|entry| entry["action"] == "pc.revoke")
        .expect("the revocation must be audited");
    assert_eq!(revocation["actor_kind"], "user");
    assert_eq!(revocation["target_id"], pc_id);
}

#[tokio::test]
async fn a_viewer_cannot_revoke_a_pc() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;

    let (pc_id, _credential, _token) = enrol(&app, &cookie, "Viewer Target").await;

    let hash = hash_password(PASSWORD).expect("hash");
    store::create_user(
        &harness.pool,
        "viewer-revoke@test.local",
        "Viewer",
        &hash,
        Role::Viewer,
    )
    .await
    .expect("viewer");

    let (status, _, viewer_cookie) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "viewer-revoke@test.local", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let viewer_cookie = viewer_cookie.expect("cookie");

    let (status, _, _) = send(
        &app,
        "POST",
        &format!("/api/v1/pcs/{pc_id}/revoke"),
        Some(&viewer_cookie),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a viewer must not revoke a PC's credential"
    );
}

/// Creates one alert for the lifecycle tests, without needing a device event.
async fn seed_alert(harness: &Harness, pc_id: &str, key: &str) -> String {
    store::create_alert_with_evidence(
        &harness.pool,
        pc_id.parse().expect("pc id"),
        None,
        None,
        "peripheral_removed",
        "critical",
        "Test Keyboard was disconnected and has not returned",
        Some(key),
        None,
    )
    .await
    .expect("alert")
    .expect("created")
    .to_string()
}

#[tokio::test]
async fn alert_lifecycle_requires_a_reason_and_records_the_actor() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &cookie, "PC-1").await;
    let alert_id = seed_alert(&harness, &pc_id, "test:lifecycle").await;

    // A reason is required, and a two-character one is not a reason.
    for body in [json!({ "reason": "" }), json!({ "reason": "ab" })] {
        let (status, body, _) = send(
            &app,
            "POST",
            &format!("/api/v1/alerts/{alert_id}/acknowledge"),
            Some(&cookie),
            Some(body),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/alerts/{alert_id}/acknowledge"),
        Some(&cookie),
        Some(json!({ "reason": "  reviewing the camera footage  " })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["state"], "acknowledged");
    assert_eq!(body["from"], "open");

    // The same move twice is a conflict, not a second success.
    let (status, _, _) = send(
        &app,
        "POST",
        &format!("/api/v1/alerts/{alert_id}/acknowledge"),
        Some(&cookie),
        Some(json!({ "reason": "again" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // The detail carries the chain: the alert, its history, and (here absent)
    // the evidence event.
    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/alerts/{alert_id}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let transitions = body["transitions"].as_array().expect("transitions");
    assert_eq!(transitions.len(), 1);
    assert_eq!(transitions[0]["actor_kind"], "user");
    assert_eq!(transitions[0]["actor_name"], "Owner");
    assert_eq!(transitions[0]["reason"], "reviewing the camera footage");

    // A viewer sees the queue but cannot move an alert.
    let hash = hash_password(PASSWORD).expect("hash");
    store::create_user(
        &harness.pool,
        "viewer-alerts@test.local",
        "Viewer",
        &hash,
        Role::Viewer,
    )
    .await
    .expect("viewer");
    let (status, _, viewer_cookie) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "viewer-alerts@test.local", "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let viewer_cookie = viewer_cookie.expect("cookie");
    let (status, _, _) = send(
        &app,
        "POST",
        &format!("/api/v1/alerts/{alert_id}/resolve"),
        Some(&viewer_cookie),
        Some(json!({ "reason": "viewer cannot do this" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/alerts/{alert_id}/resolve"),
        Some(&cookie),
        Some(json!({ "reason": "peripheral is back on the desk" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["from"], "acknowledged");

    // Both operator actions are audited with their reason, which is the only
    // record of why a critical alert was closed.
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log \
         WHERE action IN ('alert.acknowledged', 'alert.resolved') \
           AND actor_kind = 'user' AND metadata->>'reason' IS NOT NULL",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("audit");
    assert_eq!(audited, 2);

    let missing = krida_core::ids::AlertId::new();
    let (status, _, _) = send(
        &app,
        "POST",
        &format!("/api/v1/alerts/{missing}/resolve"),
        Some(&cookie),
        Some(json!({ "reason": "does not exist" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn alert_rules_are_data_and_changing_one_needs_settings_permission() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;

    let (status, body, _) = send(&app, "GET", "/api/v1/alert-rules", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rules = body["rules"].as_array().expect("rules");
    // Both directions, against the kind list rather than a literal count: a new
    // kind without a rule would be silently unconfigurable, and a rule for a
    // kind that no longer exists would never fire.
    let kinds: Vec<&str> = rules
        .iter()
        .map(|rule| rule["kind"].as_str().expect("kind"))
        .collect();
    for kind in krida_core::alert::AlertKind::ALL {
        assert!(
            kinds.contains(&kind.code()),
            "every alert kind has a rule: {} is missing from {body}",
            kind.code()
        );
    }
    assert_eq!(
        kinds.len(),
        krida_core::alert::AlertKind::ALL.len(),
        "no rule exists for an unknown kind: {body}"
    );
    let removal = rules
        .iter()
        .find(|rule| rule["kind"] == "peripheral_removed")
        .expect("removal rule");
    assert_eq!(removal["severity"], "warning");
    assert_eq!(removal["session_severity"], "critical");
    assert_eq!(removal["default_severity"], "warning");
    assert_eq!(removal["default_session_severity"], "critical");

    // A technician may acknowledge alerts but not change venue policy.
    let hash = hash_password(PASSWORD).expect("hash");
    store::create_user(
        &harness.pool,
        "technician-rules@test.local",
        "Technician",
        &hash,
        Role::Technician,
    )
    .await
    .expect("technician");
    let (_, _, tech_cookie) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "technician-rules@test.local", "password": PASSWORD })),
    )
    .await;
    let tech_cookie = tech_cookie.expect("cookie");
    let (status, _, _) = send(
        &app,
        "PATCH",
        "/api/v1/alert-rules/peripheral_removed",
        Some(&tech_cookie),
        Some(json!({ "severity": "info" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, body, _) = send(
        &app,
        "PATCH",
        "/api/v1/alert-rules/peripheral_removed",
        Some(&cookie),
        Some(json!({
            "severity": "info",
            "session_severity": "warning",
            "verification_secs": 5,
            "cooldown_secs": 60
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["severity"], "info");
    assert_eq!(body["session_severity"], "warning");
    assert_eq!(body["verification_secs"], 5);

    // Invalid values are refused with a message, not a constraint violation.
    for (body, code) in [
        (json!({ "severity": "urgent" }), "invalid_severity"),
        (json!({ "session_severity": "urgent" }), "invalid_severity"),
        (json!({ "verification_secs": 7200 }), "invalid_verification"),
        (json!({ "cooldown_secs": -1 }), "invalid_cooldown"),
        (json!({}), "nothing_to_change"),
    ] {
        let (status, response, _) = send(
            &app,
            "PATCH",
            "/api/v1/alert-rules/peripheral_removed",
            Some(&cookie),
            Some(body),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{response}");
        assert_eq!(response["code"], code);
    }

    let (status, body, _) = send(&app, "GET", "/api/v1/alert-rules", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let saved = body["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .find(|rule| rule["kind"] == "peripheral_removed")
        .expect("saved rule");
    assert_eq!(saved["severity"], "info");
    assert_eq!(saved["session_severity"], "warning");
    assert_eq!(saved["verification_secs"], 5);

    let (status, _, _) = send(
        &app,
        "PATCH",
        "/api/v1/alert-rules/not_a_kind",
        Some(&cookie),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let audited: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'alert_rule.updated'")
            .fetch_one(&harness.pool)
            .await
            .expect("audit");
    assert_eq!(audited, 1);
    let metadata: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_log WHERE action = 'alert_rule.updated' LIMIT 1",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("audit metadata");
    assert_eq!(metadata["severity"], "info");
    assert_eq!(metadata["session_severity"], "warning");
}

#[tokio::test]
async fn event_history_filters_pages_and_rejects_bad_input() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-1").await;

    let batch = json!({
        "protocol_version": 1,
        "events": [
            device_event(&event_id(10), &pc_id, "device_connected"),
            device_event(&event_id(11), &pc_id, "device_disconnected")
        ]
    });
    let (status, _, _) = send_agent(&app, &credential, Some(batch)).await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(&app, "GET", "/api/v1/events?limit=1", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["events"].as_array().expect("events").len(), 1);
    let cursor = body["next_cursor"]
        .as_str()
        .expect("a full page reports a cursor");

    // The cursor is opaque; it is encoded the way a client would send it.
    let encoded = cursor.replace('+', "%2B").replace('|', "%7C");
    let (status, second, _) = send(
        &app,
        "GET",
        &format!("/api/v1/events?limit=1&cursor={encoded}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{second}");
    let second = second["events"].as_array().expect("events");
    assert_eq!(second.len(), 1);
    assert_ne!(
        body["events"][0]["id"], second[0]["id"],
        "the second page must not repeat the first"
    );

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/events?kind=device_disconnected",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let events = body["events"].as_array().expect("events");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["kind"], "device_disconnected");
    assert!(
        events[0]["payload"]["device"]["key"].is_string(),
        "the agent's original report is the evidence"
    );

    for (query, code) in [
        ("kind=device_stolen", "invalid_kind"),
        ("limit=0", "invalid_limit"),
        ("since=yesterday", "invalid_since"),
        (
            "since=2026-01-02T00:00:00Z&until=2026-01-01T00:00:00Z",
            "invalid_range",
        ),
        ("cursor=nonsense", "invalid_cursor"),
    ] {
        let (status, body, _) = send(
            &app,
            "GET",
            &format!("/api/v1/events?{query}"),
            Some(&cookie),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}: {body}");
        assert_eq!(body["code"], code, "{query}");
    }
}

// --- Dashboard delivery (Stage 07) ----------------------------------------

type LiveSocket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Starts the router on an ephemeral loopback port, for protocols that need a
/// real connection rather than an in-process oneshot request.
async fn serve(app: axum::Router) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test listener");
    let addr = listener.local_addr().expect("listener address");
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            eprintln!("test server stopped: {error}");
        }
    });
    addr
}

async fn connect_live(
    addr: std::net::SocketAddr,
    ticket: &str,
) -> Result<LiveSocket, tokio_tungstenite::tungstenite::Error> {
    tokio_tungstenite::connect_async(format!("ws://{addr}/api/v1/ws?ticket={ticket}"))
        .await
        .map(|(socket, _)| socket)
}

async fn next_message(socket: &mut LiveSocket) -> Value {
    use futures_util::StreamExt as _;
    let frame = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
        .await
        .expect("a live message within five seconds")
        .expect("socket still open")
        .expect("readable frame");
    match frame {
        tokio_tungstenite::tungstenite::Message::Text(text) => {
            serde_json::from_str(&text).expect("live message is JSON")
        }
        other => panic!("expected text, got {other:?}"),
    }
}

async fn ticket(app: &axum::Router, cookie: &str) -> String {
    let (status, body, _) = send(app, "POST", "/api/v1/auth/ws-ticket", Some(cookie), None).await;
    assert_eq!(status, StatusCode::OK, "ticket issue failed: {body}");
    body["ticket"].as_str().expect("ticket").to_owned()
}

async fn wait_for_connections(hub: &krida_server::live::LiveHub, expected: usize) {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while hub.connection_count() != expected {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "expected {expected} live connections, saw {}",
            hub.connection_count()
        )
    });
}

fn assert_capacity_refusal(error: tokio_tungstenite::tungstenite::Error) {
    match error {
        tokio_tungstenite::tungstenite::Error::Http(response) => {
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
            let body = response
                .body()
                .as_deref()
                .expect("a capacity refusal carries a JSON body");
            let value: Value = serde_json::from_slice(body).expect("refusal is JSON");
            assert_eq!(value["code"], "live_at_capacity", "{value}");
        }
        other => panic!("expected an HTTP 503 refusal, got {other:?}"),
    }
}

fn unknown_event(id: &str, pc_id: &str, key: &str) -> Value {
    json!({
        "event_id": id,
        "pc_id": pc_id,
        "occurred_at": "2026-01-01T00:00:00Z",
        "kind": "unknown_device",
        "device": {
            "key": key,
            "tier": "serial",
            "category": "keyboard",
            "name": "Unrecognised Keyboard",
            "vendor_id": 1133,
            "product_id": 50076,
            "port": "USB 2"
        }
    })
}

#[tokio::test]
async fn a_live_ticket_is_required_and_single_use() {
    use futures_util::SinkExt as _;

    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();

    let (status, _, _) = send(&app, "POST", "/api/v1/auth/ws-ticket", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let cookie = owner_cookie(&app).await;
    let ticket = ticket(&app, &cookie).await;
    assert!(ticket.len() >= 64, "a ticket is a 256-bit secret");

    let addr = serve(app.clone()).await;
    let mut socket = connect_live(addr, &ticket).await.expect("first use");
    let hello = next_message(&mut socket).await;
    assert_eq!(hello["type"], "hello");

    assert!(
        connect_live(addr, &ticket).await.is_err(),
        "a redeemed ticket must not open a second socket"
    );
    assert!(
        connect_live(addr, "not-a-ticket").await.is_err(),
        "an invented ticket must not open a socket"
    );

    let _ = socket
        .send(tokio_tungstenite::tungstenite::Message::Close(None))
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_redemptions_of_one_live_ticket_admit_exactly_one_socket() {
    use futures_util::SinkExt as _;

    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let presented = ticket(&app, &cookie).await;
    let addr = serve(app.clone()).await;

    // Four clients present the same ticket at once, as a reconnect racing a
    // page that has not finished tearing its old handshake down would.
    let attempts =
        futures_util::future::join_all((0..4).map(|_| connect_live(addr, &presented))).await;
    let mut connected = Vec::new();
    let mut refused = 0usize;
    for attempt in attempts {
        match attempt {
            Ok(socket) => connected.push(socket),
            Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
                assert_eq!(
                    response.status(),
                    StatusCode::UNAUTHORIZED,
                    "the losing redemptions must be refused as unauthorized"
                );
                refused += 1;
            }
            Err(other) => panic!("expected an upgrade or a 401 refusal, got {other:?}"),
        }
    }
    assert_eq!(
        connected.len(),
        1,
        "a single-use ticket may admit exactly one socket"
    );
    assert_eq!(refused, 3);

    let mut winner = connected.pop().expect("winning socket");
    assert_eq!(next_message(&mut winner).await["type"], "hello");
    assert_eq!(harness.state.live.connection_count(), 1);

    // The ticket stays dead after the winning redemption.
    match connect_live(addr, &presented).await {
        Ok(_) => panic!("a redeemed ticket must not open a second socket"),
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
        Err(other) => panic!("expected an HTTP 401 replay refusal, got {other:?}"),
    }

    let _ = winner
        .send(tokio_tungstenite::tungstenite::Message::Close(None))
        .await;
    wait_for_connections(&harness.state.live, 0).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dropped_live_tcp_connection_frees_its_permit_and_a_fresh_ticket_reconnects() {
    use futures_util::SinkExt as _;

    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let addr = serve(app.clone()).await;

    let first_ticket = ticket(&app, &cookie).await;
    let mut first = connect_live(addr, &first_ticket)
        .await
        .expect("first live socket");
    assert_eq!(next_message(&mut first).await["type"], "hello");
    assert_eq!(harness.state.live.connection_count(), 1);

    // Drop the TCP connection without a WebSocket close frame. The server is
    // still healthy; only the client's link disappeared.
    drop(first);
    wait_for_connections(&harness.state.live, 0).await;

    // The ticket used by the dropped connection is dead; a reconnect must ask
    // for a fresh one, exactly as the dashboard client does.
    match connect_live(addr, &first_ticket).await {
        Ok(_) => panic!("a used ticket must not reconnect after a TCP drop"),
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
        Err(other) => panic!("expected an HTTP 401 replay refusal, got {other:?}"),
    }

    let (status, body, _) = send(&app, "GET", "/healthz", None, None).await;
    assert_eq!(status, StatusCode::OK, "server health after drop: {body}");

    let second_ticket = ticket(&app, &cookie).await;
    let mut second = connect_live(addr, &second_ticket)
        .await
        .expect("reconnect with a fresh ticket");
    assert_eq!(next_message(&mut second).await["type"], "hello");
    assert_eq!(harness.state.live.connection_count(), 1);

    // The replacement socket is subscribed, not merely accepted.
    let (status, body, _) = send(
        &app,
        "PATCH",
        "/api/v1/settings/policy",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "warning_after_secs": 90,
            "grace_secs": 180
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "policy update failed: {body}");
    assert_eq!(
        next_message(&mut second).await,
        json!({ "type": "fleet.changed", "scope": "settings" })
    );

    let _ = second
        .send(tokio_tungstenite::tungstenite::Message::Close(None))
        .await;
    wait_for_connections(&harness.state.live, 0).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_live_ticket_cap_is_enforced_and_released() {
    use futures_util::SinkExt as _;

    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;

    // Fill to one below the cap directly so every ticket is issued inside one
    // TTL window; issuing all 1 024 over HTTP could let the oldest expire during
    // a slow run and make the cap assertion flaky.
    let mut newest = String::new();
    for _ in 0..(krida_server::live::MAX_TICKETS - 1) {
        let (secret, ttl) = harness
            .state
            .live
            .issue_ticket(krida_core::ids::UserId::new())
            .expect("a ticket below the cap");
        assert!(ttl > 0);
        newest = secret;
    }

    // Four callers race on separate worker threads for the last slot: exactly
    // one is admitted and the rest receive the stable capacity refusal.
    let attempts: Vec<_> = (0..4)
        .map(|_| {
            let app = app.clone();
            let cookie = cookie.clone();
            tokio::spawn(async move {
                send(&app, "POST", "/api/v1/auth/ws-ticket", Some(&cookie), None).await
            })
        })
        .collect();
    let mut admitted = 0;
    for attempt in attempts {
        let (status, body, _) = attempt.await.expect("ticket issuance task");
        match status {
            StatusCode::OK => {
                admitted += 1;
                newest = body["ticket"].as_str().expect("ticket").to_owned();
            }
            StatusCode::SERVICE_UNAVAILABLE => {
                assert_eq!(body["code"], "live_ticket_capacity", "{body}");
            }
            other => panic!("unexpected ticket response {other}: {body}"),
        }
    }
    assert_eq!(admitted, 1, "exactly one ticket fits the last slot");

    let (status, body, _) = send(&app, "POST", "/api/v1/auth/ws-ticket", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "live_ticket_capacity", "{body}");

    // Redeeming one ticket frees exactly one slot, and the cap applies again
    // once that slot is refilled.
    let addr = serve(app.clone()).await;
    let mut socket = connect_live(addr, &newest).await.expect("redeem newest");
    assert_eq!(next_message(&mut socket).await["type"], "hello");

    // Replaying the redeemed ticket while the cap is saturated is still a
    // single-use refusal, not a capacity refusal.
    let replay = match connect_live(addr, &newest).await {
        Ok(_) => panic!("a redeemed ticket must not open a second socket"),
        Err(error) => error,
    };
    match replay {
        tokio_tungstenite::tungstenite::Error::Http(response) => {
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
        other => panic!("expected an HTTP 401 replay refusal, got {other:?}"),
    }

    let (status, body, _) = send(&app, "POST", "/api/v1/auth/ws-ticket", Some(&cookie), None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a redemption frees one ticket slot: {body}"
    );
    assert!(body["ticket"].as_str().expect("ticket").len() >= 64);

    let (status, body, _) = send(&app, "POST", "/api/v1/auth/ws-ticket", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "live_ticket_capacity", "{body}");

    let _ = socket
        .send(tokio_tungstenite::tungstenite::Message::Close(None))
        .await;
    wait_for_connections(&harness.state.live, 0).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_live_socket_cap_is_enforced_and_released() {
    use futures_util::SinkExt as _;

    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let addr = serve(app.clone()).await;

    let mut sockets = Vec::with_capacity(krida_server::live::MAX_CONNECTIONS);
    for index in 0..krida_server::live::MAX_CONNECTIONS {
        let presented = ticket(&app, &cookie).await;
        let mut socket = match connect_live(addr, &presented).await {
            Ok(socket) => socket,
            Err(error) => panic!("socket {index} below the cap was refused: {error}"),
        };
        assert_eq!(next_message(&mut socket).await["type"], "hello");
        sockets.push(socket);
    }
    assert_eq!(
        harness.state.live.connection_count(),
        krida_server::live::MAX_CONNECTIONS
    );

    // Concurrent handshakes past the bound are refused with a stable capacity
    // code, and none of them disturbs the open sockets.
    let refused_tickets = [
        ticket(&app, &cookie).await,
        ticket(&app, &cookie).await,
        ticket(&app, &cookie).await,
        ticket(&app, &cookie).await,
    ];
    let refused = futures_util::future::join_all(
        refused_tickets
            .iter()
            .map(|presented| connect_live(addr, presented)),
    )
    .await;
    for attempt in refused {
        match attempt {
            Ok(_) => panic!("a socket above the cap must be refused"),
            Err(error) => assert_capacity_refusal(error),
        }
    }
    assert_eq!(
        harness.state.live.connection_count(),
        krida_server::live::MAX_CONNECTIONS
    );

    // The sockets at the cap are still subscribed, not merely counted.
    let (status, body, _) = send(
        &app,
        "PATCH",
        "/api/v1/settings/policy",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "warning_after_secs": 90,
            "grace_secs": 180
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "policy update failed: {body}");
    for socket in &mut sockets {
        let changed = next_message(socket).await;
        assert_eq!(
            changed,
            json!({ "type": "fleet.changed", "scope": "settings" }),
            "{changed}"
        );
    }

    // Closing one socket frees its permit and lets a new connection in.
    let mut closing = sockets.pop().expect("a full set of sockets");
    closing
        .send(tokio_tungstenite::tungstenite::Message::Close(None))
        .await
        .expect("send close");
    drop(closing);
    wait_for_connections(&harness.state.live, krida_server::live::MAX_CONNECTIONS - 1).await;

    let replacement_ticket = ticket(&app, &cookie).await;
    let mut replacement = connect_live(addr, &replacement_ticket)
        .await
        .expect("a freed permit admits a new socket");
    assert_eq!(next_message(&mut replacement).await["type"], "hello");
    assert_eq!(
        harness.state.live.connection_count(),
        krida_server::live::MAX_CONNECTIONS
    );
    sockets.push(replacement);

    for mut socket in sockets {
        let _ = socket
            .send(tokio_tungstenite::tungstenite::Message::Close(None))
            .await;
    }
    wait_for_connections(&harness.state.live, 0).await;
}

#[tokio::test]
async fn an_alert_reaches_the_dashboard_as_it_is_raised_and_changed() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-LIVE").await;
    let addr = serve(app.clone()).await;
    let mut socket = connect_live(addr, &ticket(&app, &cookie).await)
        .await
        .expect("socket");
    assert_eq!(next_message(&mut socket).await["type"], "hello");

    let (status, body, _) = send_agent(
        &app,
        &credential,
        Some(json!({
            "protocol_version": 1,
            "events": [unknown_event(&event_id(9_001), &pc_id, "serial:LIVE-1")],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "ingest failed: {body}");

    let created = next_message(&mut socket).await;
    assert_eq!(created["type"], "alert.created", "{created}");
    let alert = &created["alert"];
    assert_eq!(alert["kind"], "unknown_device");
    assert_eq!(alert["severity"], "warning");
    assert_eq!(alert["state"], "open");
    assert_eq!(alert["pc_name"], "PC-LIVE");
    let alert_id = alert["id"].as_str().expect("alert id").to_owned();

    // The pushed notice and the fetched alert row must agree on what an alert
    // is called. A field added to only one of them is how the dashboard ended up
    // discarding every pushed alert: it validated the notice against the row.
    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/alerts/{alert_id}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "alert fetch failed: {body}");
    let row = body["alert"]
        .as_object()
        .expect("alert detail carries the alert object");
    for (key, _) in alert.as_object().expect("notice object") {
        assert!(
            row.contains_key(key),
            "the pushed alert names `{key}`, which the alert API does not return: {body}"
        );
    }
    assert!(row.contains_key("id"), "the alert API must return ids");

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/alerts/{alert_id}/acknowledge"),
        Some(&cookie),
        Some(json!({ "reason": "checked the keyboard with the customer" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "acknowledge failed: {body}");

    let updated = next_message(&mut socket).await;
    assert_eq!(updated["type"], "alert.updated", "{updated}");
    assert_eq!(updated["alert"]["id"], alert_id.as_str());
    assert_eq!(updated["alert"]["state"], "acknowledged");
}

#[tokio::test]
async fn fleet_changes_reach_a_subscribed_dashboard_socket() {
    use futures_util::SinkExt as _;

    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &cookie, "PC-FLEET-LIVE").await;
    // A separate PC starts the session so the assigned unit above does not
    // trigger a desk-equipment alert ahead of the fleet frame under test.
    let (session_pc, _, _) = enrol(&app, &cookie, "PC-FLEET-SESSION").await;
    let addr = serve(app.clone()).await;
    let mut socket = connect_live(addr, &ticket(&app, &cookie).await)
        .await
        .expect("socket");
    assert_eq!(next_message(&mut socket).await["type"], "hello");

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({
            "label": "LIVE-KB",
            "category": "keyboard",
            "serial": "LIVE-KB-01"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "register failed: {body}");
    let asset_id = body["id"].as_str().expect("asset id").to_owned();
    let changed = next_message(&mut socket).await;
    assert_eq!(
        changed,
        json!({ "type": "fleet.changed", "scope": "assets" }),
        "{changed}"
    );

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{asset_id}/assign"),
        Some(&cookie),
        Some(json!({ "pc_id": pc_id })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "assign failed: {body}");
    let changed = next_message(&mut socket).await;
    assert_eq!(
        changed,
        json!({ "type": "fleet.changed", "scope": "assets" }),
        "{changed}"
    );

    // A refused mutation must not announce anything. Its response is awaited
    // before the next successful mutation, so a frame it published would arrive
    // ahead of that mutation's `sessions` frame and fail the assertion below.
    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({
            "label": "LIVE-KB-DUPLICATE",
            "category": "keyboard",
            "serial": "LIVE-KB-01"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "serial_taken", "{body}");

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&cookie),
        Some(json!({ "pc_id": session_pc, "customer": "Table 9 - Live" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "session start failed: {body}");
    let changed = next_message(&mut socket).await;
    assert_eq!(
        changed,
        json!({ "type": "fleet.changed", "scope": "sessions" }),
        "{changed}"
    );

    let (status, body, _) = send(
        &app,
        "PATCH",
        "/api/v1/settings/policy",
        Some(&cookie),
        Some(json!({
            "enabled": true,
            "warning_after_secs": 90,
            "grace_secs": 180
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "policy update failed: {body}");
    let changed = next_message(&mut socket).await;
    assert_eq!(
        changed,
        json!({ "type": "fleet.changed", "scope": "settings" }),
        "{changed}"
    );

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/pcs/{pc_id}/revoke"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "revoke failed: {body}");
    let changed = next_message(&mut socket).await;
    assert_eq!(
        changed,
        json!({ "type": "fleet.changed", "scope": "pcs" }),
        "{changed}"
    );

    let _ = socket
        .send(tokio_tungstenite::tungstenite::Message::Close(None))
        .await;
}

#[tokio::test]
async fn live_delivery_is_fast_enough_for_the_alert_to_beat_the_customer() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "PC-LATENCY").await;
    let addr = serve(app.clone()).await;
    let mut socket = connect_live(addr, &ticket(&app, &cookie).await)
        .await
        .expect("socket");
    assert_eq!(next_message(&mut socket).await["type"], "hello");

    let mut samples = Vec::new();
    for sample in 0..20u128 {
        let started = std::time::Instant::now();
        let (status, body, _) = send_agent(
            &app,
            &credential,
            Some(json!({
                "protocol_version": 1,
                "events": [unknown_event(
                    &event_id(10_000 + sample),
                    &pc_id,
                    &format!("serial:LAT-{sample}"),
                )],
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "ingest failed: {body}");
        let message = next_message(&mut socket).await;
        assert_eq!(message["type"], "alert.created", "{message}");
        samples.push(started.elapsed());
    }

    samples.sort();
    let percentile = |p: usize| samples[(samples.len() - 1) * p / 100];
    let median = percentile(50);
    let p95 = percentile(95);
    println!(
        "live delivery (ingest -> websocket frame, loopback): median {} ms, p95 {} ms, max {} ms",
        median.as_millis(),
        p95.as_millis(),
        samples.last().expect("samples").as_millis()
    );
    assert!(
        p95 < std::time::Duration::from_secs(2),
        "the roadmap budget is two seconds; p95 was {} ms",
        p95.as_millis()
    );
}

#[tokio::test]
async fn the_dashboard_is_served_from_the_same_origin_with_a_working_policy() {
    let Some(base) = require_database() else {
        return;
    };
    let root = std::env::temp_dir().join(format!("krida-static-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(root.join("assets")).expect("assets dir");
    std::fs::write(
        root.join("index.html"),
        "<!doctype html><html><body><div id=\"root\"></div><script type=\"module\" src=\"/assets/app.js\"></script></body></html>",
    )
    .expect("index");
    std::fs::write(root.join("assets").join("app.js"), "console.log('krida');").expect("asset");

    let harness = Harness::with_web_dir(&base, root.clone()).await;
    let app = harness.router();

    let (status, headers, body) = raw_get(&app, "/").await;
    assert_eq!(status, StatusCode::OK);
    let content_type = headers[header::CONTENT_TYPE].to_str().expect("type");
    assert!(content_type.starts_with("text/html"));
    let policy = headers[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .expect("csp");
    assert!(
        policy.contains("script-src 'self'") && !policy.contains("unsafe-eval"),
        "the shell policy must allow only its own scripts: {policy}"
    );
    assert!(
        headers[header::CACHE_CONTROL]
            .to_str()
            .expect("cache")
            .contains("no-store")
    );
    assert!(body.as_str().unwrap_or_default().contains("id=\"root\""));

    let (status, headers, _) = raw_get(&app, "/assets/app.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers[header::CONTENT_TYPE],
        "text/javascript; charset=utf-8"
    );
    assert!(
        headers[header::CACHE_CONTROL]
            .to_str()
            .expect("cache")
            .contains("immutable"),
        "hashed build output must be cacheable"
    );

    // A client-side route survives a reload by receiving the shell.
    let (status, _, body) = raw_get(&app, "/pcs/PC-1").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.as_str().unwrap_or_default().contains("id=\"root\""));

    // A missing module is not the shell: answering HTML would break the bundle.
    let (status, _, body) = raw_get(&app, "/assets/missing.js").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");

    // An unknown API path keeps the JSON contract.
    let (status, headers, body) = raw_get(&app, "/api/v1/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .expect("type")
            .starts_with("application/json")
    );

    // The dashboard is read-only over HTTP; a POST to the shell is refused.
    let (status, _, _) = send(&app, "POST", "/", None, None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn dashboard_assets_are_compressed_only_when_marked_and_accepted() {
    use std::io::Read as _;

    let Some(base) = require_database() else {
        return;
    };
    let root = std::env::temp_dir().join(format!("krida-static-gzip-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(root.join("assets")).expect("assets dir");
    let shell = format!(
        "<!doctype html><html><head>{}</head><body><div id=\"root\"></div><script type=\"module\" src=\"/assets/app.js\"></script></body></html>",
        "<meta name=\"viewport\" content=\"width=device-width\">".repeat(12)
    );
    std::fs::write(root.join("index.html"), &shell).expect("index");
    let script = "console.log('krida compression check');\n".repeat(64);
    std::fs::write(root.join("assets").join("app.js"), &script).expect("script");
    let font = [0x77u8, 0x4f, 0x46, 0x32].repeat(512);
    std::fs::write(root.join("assets").join("font.woff2"), &font).expect("font");
    std::fs::write(root.join("assets").join("tiny.txt"), "tiny").expect("tiny");

    let harness = Harness::with_web_dir(&base, root.clone()).await;
    let app = harness.router();

    // A gzip-capable client gets the asset compressed and still receives the
    // exact bytes after decoding.
    let (status, headers, compressed) =
        raw_get_encoding(&app, "/assets/app.js", Some("gzip")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_ENCODING], "gzip");
    assert_eq!(
        headers[header::CONTENT_TYPE],
        "text/javascript; charset=utf-8"
    );
    assert!(
        headers[header::CACHE_CONTROL]
            .to_str()
            .expect("cache")
            .contains("immutable"),
        "hashed build output must stay cacheable"
    );
    assert!(
        headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .expect("csp")
            .contains("default-src 'none'"),
        "a script asset keeps the API policy"
    );
    assert!(
        headers[header::VARY]
            .to_str()
            .expect("vary")
            .to_ascii_lowercase()
            .contains("accept-encoding"),
        "the negotiated encoding must be part of the cache key"
    );
    assert!(
        compressed.len() < script.len(),
        "gzip must reduce the transfer: {} vs {}",
        compressed.len(),
        script.len()
    );
    let mut decoder = flate2::read::GzDecoder::new(compressed.as_slice());
    let mut decoded = String::new();
    decoder
        .read_to_string(&mut decoded)
        .expect("gzip body decodes");
    assert_eq!(decoded, script);

    // Without a supported gzip offer the asset is sent unchanged, but caches
    // are still told that the representation varies by encoding.
    for accept in [None, Some("identity"), Some("br")] {
        let (status, headers, plain) = raw_get_encoding(&app, "/assets/app.js", accept).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            headers.get(header::CONTENT_ENCODING).is_none(),
            "{accept:?} must not receive a compressed asset"
        );
        assert!(
            headers[header::VARY]
                .to_str()
                .expect("vary")
                .to_ascii_lowercase()
                .contains("accept-encoding")
        );
        assert_eq!(plain, script.as_bytes());
    }

    // The shell is compressed too, and keeps the application policy and no-store.
    let (status, headers, compressed) = raw_get_encoding(&app, "/", Some("gzip")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_ENCODING], "gzip");
    assert!(
        headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .expect("csp")
            .contains("script-src 'self'")
    );
    assert!(
        headers[header::CACHE_CONTROL]
            .to_str()
            .expect("cache")
            .contains("no-store")
    );
    let mut decoder = flate2::read::GzDecoder::new(compressed.as_slice());
    let mut decoded = String::new();
    decoder
        .read_to_string(&mut decoded)
        .expect("gzip shell decodes");
    assert_eq!(decoded, shell);

    // Already-compressed formats and tiny assets are left alone.
    let (status, headers, bytes) = raw_get_encoding(&app, "/assets/font.woff2", Some("gzip")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get(header::CONTENT_ENCODING).is_none());
    assert_eq!(bytes, font);
    let (status, headers, bytes) = raw_get_encoding(&app, "/assets/tiny.txt", Some("gzip")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get(header::CONTENT_ENCODING).is_none());
    assert_eq!(bytes, b"tiny");

    // The API is not compressed, even when the client asks for gzip.
    let (status, headers, bytes) = raw_get_encoding(&app, "/healthz", Some("gzip")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get(header::CONTENT_ENCODING).is_none());
    assert!(serde_json::from_slice::<Value>(&bytes).is_ok());

    // Missing assets keep the JSON 404 contract, unencoded.
    let (status, headers, bytes) = raw_get_encoding(&app, "/assets/missing.js", Some("gzip")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(headers.get(header::CONTENT_ENCODING).is_none());
    let body: Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(body["code"], "not_found");

    std::fs::remove_dir_all(&root).ok();
}

/// Sends a GET with an optional `Accept-Encoding` and keeps the raw body bytes.
async fn raw_get_encoding(
    app: &axum::Router,
    uri: &str,
    accept_encoding: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method("GET").uri(uri);
    if let Some(encoding) = accept_encoding {
        builder = builder.header(header::ACCEPT_ENCODING, encoding);
    }
    let request = builder.body(Body::empty()).expect("request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}

/// Sends a GET and keeps the response headers, which the JSON helper discards.
async fn raw_get(app: &axum::Router, uri: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
    let request = Request::builder()
        .method("GET")
        .uri(uri)
        .body(Body::empty())
        .expect("request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let body = if headers[header::CONTENT_TYPE]
        .to_str()
        .is_ok_and(|value| value.starts_with("application/json"))
    {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    } else {
        Value::String(String::from_utf8_lossy(&bytes).into_owned())
    };
    (status, headers, body)
}

// --- Stage 08: fleet queries, alert filters and the asset register ---------

/// Creates an operator with `role` and signs it in.
async fn login_as(harness: &Harness, app: &axum::Router, email: &str, role: Role) -> String {
    let hash = hash_password(PASSWORD).expect("hash");
    store::create_user(&harness.pool, email, "Person", &hash, role)
        .await
        .expect("user");
    let (status, body, cookie) = send(
        app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": email, "password": PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login failed: {body}");
    cookie.expect("session cookie")
}

/// Creates one alert of a given kind and severity, without needing an event.
async fn seed_typed_alert(
    harness: &Harness,
    pc_id: &str,
    kind: &str,
    severity: &str,
    key: &str,
) -> String {
    store::create_alert_with_evidence(
        &harness.pool,
        pc_id.parse().expect("pc id"),
        None,
        None,
        kind,
        severity,
        "seeded for a query test",
        Some(key),
        None,
    )
    .await
    .expect("alert")
    .expect("created")
    .to_string()
}

#[tokio::test]
async fn the_fleet_list_searches_filters_sorts_and_pages() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    for name in ["Alpha-01", "Bravo-02", "Charlie-03"] {
        enrol(&app, &cookie, name).await;
    }

    let (status, body, _) = send(&app, "GET", "/api/v1/pcs", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["total"], 3,
        "the unpaged default must report the total"
    );
    let names: Vec<&str> = body["pcs"]
        .as_array()
        .expect("pcs")
        .iter()
        .map(|pc| pc["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, ["Alpha-01", "Bravo-02", "Charlie-03"]);

    // Search is a case-insensitive substring, not a prefix.
    let (status, body, _) = send(&app, "GET", "/api/v1/pcs?q=brav", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], 1);
    assert_eq!(body["pcs"][0]["name"], "Bravo-02");

    // A page is a window over the same total.
    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/pcs?limit=2&offset=0",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], 3);
    assert_eq!(body["pcs"].as_array().expect("pcs").len(), 2);
    assert_eq!(body["limit"], 2);

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/pcs?limit=2&offset=2",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["pcs"].as_array().expect("pcs").len(), 1);
    assert_eq!(body["pcs"][0]["name"], "Charlie-03");

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/pcs?sort=name&dir=desc",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["pcs"][0]["name"], "Charlie-03");

    // Nothing is revoked yet, so the filter must be empty rather than ignored.
    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/pcs?status=revoked",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], 0);

    // Unknown values are refused rather than silently ignored.
    for (uri, code) in [
        ("/api/v1/pcs?status=lost", "invalid_status"),
        ("/api/v1/pcs?sort=password", "invalid_sort"),
        ("/api/v1/pcs?dir=sideways", "invalid_direction"),
        ("/api/v1/pcs?limit=0", "invalid_limit"),
        ("/api/v1/pcs?limit=100000", "invalid_limit"),
        ("/api/v1/pcs?offset=-1", "invalid_offset"),
        ("/api/v1/pcs?limit=ten", "invalid_query"),
    ] {
        let (status, body, _) = send(&app, "GET", uri, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} -> {body}");
        assert_eq!(body["code"], code, "{uri}");
    }
}

#[tokio::test]
async fn the_alert_queue_combines_filters_and_pages() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (first, _, _) = enrol(&app, &cookie, "Alert-PC-1").await;
    let (second, _, _) = enrol(&app, &cookie, "Alert-PC-2").await;

    seed_typed_alert(&harness, &first, "peripheral_removed", "critical", "q:1").await;
    seed_typed_alert(&harness, &first, "unknown_device", "warning", "q:2").await;
    seed_typed_alert(&harness, &second, "pc_offline", "info", "q:3").await;

    let (status, body, _) = send(&app, "GET", "/api/v1/alerts", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 3);

    for (uri, expected) in [
        ("/api/v1/alerts?severity=critical", 1),
        ("/api/v1/alerts?kind=unknown_device", 1),
        ("/api/v1/alerts?state=open&severity=critical", 1),
        ("/api/v1/alerts?severity=info&kind=unknown_device", 0),
    ] {
        let (status, body, _) = send(&app, "GET", uri, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::OK, "{uri} -> {body}");
        assert_eq!(body["total"], expected, "{uri}");
    }

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/alerts?pc_id={second}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1);
    assert_eq!(body["alerts"][0]["pc_name"], "Alert-PC-2");

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/alerts?limit=1&offset=1",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], 3);
    assert_eq!(body["alerts"].as_array().expect("alerts").len(), 1);

    for (uri, code) in [
        ("/api/v1/alerts?severity=fatal", "invalid_severity"),
        ("/api/v1/alerts?kind=theft", "invalid_kind"),
        ("/api/v1/alerts?state=closed", "invalid_state"),
        ("/api/v1/alerts?pc_id=not-a-uuid", "invalid_query"),
    ] {
        let (status, body, _) = send(&app, "GET", uri, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} -> {body}");
        assert_eq!(body["code"], code, "{uri}");
    }
}

#[tokio::test]
async fn the_asset_register_is_audited_conflict_aware_and_permission_gated() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &cookie, "Desk-01").await;

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({ "label": "  KB-04 ", "category": "Keyboard", "serial": " kb-04 " })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let asset_id = body["id"].as_str().expect("id").to_owned();
    assert_eq!(body["label"], "KB-04");
    assert_eq!(body["serial"], "KB-04", "the serial is normalised");
    assert_eq!(body["state"], "in_stock");
    assert_eq!(body["observation"], "in_stock");

    // One live unit per serial, whatever the spelling.
    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({ "label": "KB-05", "category": "keyboard", "serial": "KB-04" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "serial_taken");

    for (payload, code) in [
        (
            json!({ "label": "", "category": "keyboard" }),
            "label_required",
        ),
        (
            json!({ "label": "Teapot", "category": "teapot" }),
            "invalid_category",
        ),
        (
            json!({ "label": "No serial", "category": "keyboard", "serial": "N/A" }),
            "invalid_serial",
        ),
        (
            json!({ "label": "x".repeat(81), "category": "keyboard" }),
            "label_too_long",
        ),
    ] {
        let (status, body, _) = send(
            &app,
            "POST",
            "/api/v1/inventory",
            Some(&cookie),
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], code);
    }

    // Editing keeps what the operator did not send.
    let (status, body, _) = send(
        &app,
        "PATCH",
        &format!("/api/v1/inventory/{asset_id}"),
        Some(&cookie),
        Some(json!({ "label": "KB-04a", "notes": "  desk 4  " })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["label"], "KB-04a");
    assert_eq!(body["serial"], "KB-04");
    assert_eq!(body["notes"], "desk 4");

    let (status, body, _) = send(
        &app,
        "PATCH",
        &format!("/api/v1/inventory/{asset_id}"),
        Some(&cookie),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "nothing_to_change");

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{asset_id}/assign"),
        Some(&cookie),
        Some(json!({ "pc_id": pc_id })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["state"], "assigned");
    assert_eq!(body["pc_name"], "Desk-01");
    assert_eq!(
        body["observation"], "missing",
        "an assigned serial no agent reports is missing, not in place"
    );

    // Retiring assigned equipment would leave a PC expecting something that
    // will never come back, so it is refused.
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{asset_id}/retire"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "asset_assigned");

    for action in ["unassign", "retire", "restore"] {
        let (status, body, _) = send(
            &app,
            "POST",
            &format!("/api/v1/inventory/{asset_id}/{action}"),
            Some(&cookie),
            None,
        )
        .await;
        let expected_state = match action {
            "unassign" | "restore" => "in_stock",
            _ => "retired",
        };
        assert_eq!(status, StatusCode::OK, "{action}: {body}");
        assert_eq!(body["state"], expected_state, "{action}");
    }

    // A retired asset cannot be assigned; it has to be restored first.
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{asset_id}/retire"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{asset_id}/assign"),
        Some(&cookie),
        Some(json!({ "pc_id": pc_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "asset_retired");

    let (status, _, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{}/assign", uuid::Uuid::now_v7()),
        Some(&cookie),
        Some(json!({ "pc_id": pc_id })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // List input is refused rather than coerced, so a typo never quietly shows
    // the wrong page.
    for (uri, code) in [
        ("/api/v1/inventory?sort=password", "invalid_sort"),
        ("/api/v1/inventory?dir=sideways", "invalid_direction"),
        ("/api/v1/inventory?limit=100000", "invalid_limit"),
        ("/api/v1/inventory?offset=-1", "invalid_offset"),
        ("/api/v1/inventory?state=lost", "invalid_state"),
        ("/api/v1/inventory?category=teapot", "invalid_category"),
        ("/api/v1/inventory?pc_id=not-a-uuid", "invalid_query"),
    ] {
        let (status, body, _) = send(&app, "GET", uri, Some(&cookie), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} -> {body}");
        assert_eq!(body["code"], code, "{uri}");
    }

    // A viewer may read the register and may not change it.
    let viewer = login_as(&harness, &app, "viewer-inventory@test.local", Role::Viewer).await;
    let (status, body, _) = send(&app, "GET", "/api/v1/inventory", Some(&viewer), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1, "the viewer sees the same register");
    let (status, _, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&viewer),
        Some(json!({ "label": "KB-99", "category": "keyboard" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Every mutation is in the audit trail with the operator attached.
    let (status, body, _) = send(&app, "GET", "/api/v1/audit", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let actions: Vec<&str> = body["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter(|entry| entry["target_id"] == asset_id.as_str())
        .map(|entry| entry["action"].as_str().expect("action"))
        .collect();
    for expected in [
        "asset.register",
        "asset.update",
        "asset.assign",
        "asset.unassign",
        "asset.retire",
        "asset.restore",
    ] {
        assert!(
            actions.contains(&expected),
            "the audit trail is missing {expected}: {actions:?}"
        );
    }
}

#[tokio::test]
async fn the_inventory_export_matches_the_filters_and_defuses_formula_cells() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &cookie, "Export-Desk").await;

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({
            "label": "=SUM(A1)",
            "category": "keyboard",
            "serial": " exp-01 ",
            "notes": "-note",
            "pc_id": pc_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({
            "label": "Plain mouse",
            "category": "mouse",
            "notes": "desk \"A\", stock",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({
            "label": "Old hub",
            "category": "hub",
            "serial": "OLD-01",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let retired_id = body["id"].as_str().expect("hub id").to_owned();
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{retired_id}/retire"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // The list reports the export cap so the screen can warn with the server's
    // own number rather than a number the UI guessed.
    let (status, body, _) = send(&app, "GET", "/api/v1/inventory", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["export_limit"], 20_000);

    // A filtered export ignores paging and carries the same filters as the list.
    let (status, headers, body) = raw_get_cookie(
        &app,
        "/api/v1/inventory/export?category=keyboard&limit=1&offset=10",
        &cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .expect("content type")
            .starts_with("text/csv"),
        "{headers:?}"
    );
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .expect("disposition")
            .starts_with("attachment; filename=\"krida-inventory-"),
        "{headers:?}"
    );
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(lines.len(), 2, "header and the one filtered row: {body}");
    assert_eq!(
        lines[0],
        "label,category,serial,notes,state,pc,observation,registered_at"
    );
    assert!(
        lines[1].starts_with("'=SUM(A1),keyboard,EXP-01,'-note,assigned,Export-Desk,missing,"),
        "formula-leading cells must be defused: {}",
        lines[1]
    );

    // A full export is ordered by label and includes retired and unassigned rows.
    let (status, _, body) =
        raw_get_cookie(&app, "/api/v1/inventory/export?limit=1&offset=1", &cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(
        lines.len(),
        4,
        "header plus all three units, regardless of paging: {body}"
    );
    assert!(
        lines[2].starts_with("Old hub,hub,OLD-01,,retired,,retired,"),
        "{}",
        lines[2]
    );
    assert!(
        lines[3]
            .starts_with("Plain mouse,mouse,,\"desk \"\"A\"\", stock\",in_stock,,unobservable,"),
        "{}",
        lines[3]
    );

    // Both exports are recorded; the filtered one records its filter as well.
    let entries: Vec<(i64, bool)> = sqlx::query_as(
        "SELECT (metadata->>'rows')::bigint, (metadata->>'truncated')::boolean \
         FROM audit_log WHERE action = 'assets.export'",
    )
    .fetch_all(&harness.pool)
    .await
    .expect("asset export audits");
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert!(entries.contains(&(1, false)), "{entries:?}");
    assert!(entries.contains(&(3, false)), "{entries:?}");
    let filtered_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log \
         WHERE action = 'assets.export' AND metadata->>'category' = 'keyboard'",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("filtered audit");
    assert_eq!(filtered_audits, 1);

    // Bad list filters are refused identically rather than silently ignored.
    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/inventory/export?sort=password",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_sort");

    // Exporting needs permission to take a copy, not just permission to look.
    let viewer = login_as(&harness, &app, "viewer-export@krida.local", Role::Viewer).await;
    let technician = login_as(&harness, &app, "tech-export@krida.local", Role::Technician).await;
    let manager = login_as(&harness, &app, "manager-export@krida.local", Role::Manager).await;
    for (role, cookie) in [("viewer", &viewer), ("technician", &technician)] {
        let (status, _, body) = raw_get_cookie(&app, "/api/v1/inventory/export", cookie).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{role}: {body}");
    }
    let (status, _, body) = raw_get_cookie(&app, "/api/v1/inventory/export", &manager).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn an_inventory_export_past_the_cap_is_marked_truncated() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;

    sqlx::query(
        "INSERT INTO assets (id, label, category, state) \
         SELECT gen_random_uuid(), 'Unit ' || g, 'mouse', 'in_stock' \
         FROM generate_series(1, 20001) AS g",
    )
    .execute(&harness.pool)
    .await
    .expect("seed assets past the export cap");

    let (status, _, body) = raw_get_cookie(&app, "/api/v1/inventory/export", &cookie).await;
    assert_eq!(status, StatusCode::OK);
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(
        lines.len(),
        20_002,
        "header + 20 000 rows + one truncation marker"
    );
    assert!(
        lines[20_001].starts_with("# TRUNCATED,"),
        "the final row must say the file is truncated: {}",
        lines[20_001]
    );
    assert_eq!(lines[20_001].split(',').count(), 8);

    let (rows, truncated): (i64, bool) = sqlx::query_as(
        "SELECT (metadata->>'rows')::bigint, (metadata->>'truncated')::boolean \
         FROM audit_log WHERE action = 'assets.export' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("assets.export audit entry");
    assert_eq!(rows, 20_000);
    assert!(truncated);
}

#[tokio::test]
async fn inventory_import_is_validated_atomic_and_permission_gated() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let technician = login_as(&harness, &app, "tech-import@krida.local", Role::Technician).await;
    let viewer = login_as(&harness, &app, "viewer-import@krida.local", Role::Viewer).await;

    let (_pc_id, _, _) = enrol(&app, &owner, "Imp-Desk").await;
    // Two PCs sharing a name make a `pc` cell ambiguous rather than a guess.
    enrol(&app, &owner, "Twin-Desk").await;
    enrol(&app, &owner, "Twin-Desk").await;
    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&owner),
        Some(json!({
            "label": "Live unit",
            "category": "keyboard",
            "serial": "LIVE-1",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // The template is available to anyone who may import, and to nobody else.
    let (status, _, body) =
        raw_get_cookie(&app, "/api/v1/inventory/import-template", &viewer).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, headers, template) =
        raw_get_cookie(&app, "/api/v1/inventory/import-template", &technician).await;
    assert_eq!(status, StatusCode::OK, "{template}");
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .expect("content type")
            .starts_with("text/csv"),
        "{headers:?}"
    );
    assert_eq!(template, "label,category,serial,notes,pc\n");

    let valid = "label,category,serial,notes,pc\nKB-T,keyboard,KB-T,\n";
    let (status, body) = send_csv(&app, "/api/v1/inventory/import", Some(&viewer), valid).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, body) = send_raw_body(
        &app,
        "POST",
        "/api/v1/inventory/import",
        Some(&technician),
        Some("application/json"),
        valid.as_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_content_type");
    let (status, body) = send_raw_body(
        &app,
        "POST",
        "/api/v1/inventory/import",
        Some(&technician),
        None,
        valid.as_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_content_type");
    let (status, body) = send_raw_body(
        &app,
        "POST",
        "/api/v1/inventory/import",
        Some(&technician),
        Some("text/csv"),
        b"label,category\n\xff,keyboard\n",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_import");

    // Malformed CSV, bad headers and empty files fail with specific messages.
    let (status, body) = send_csv(
        &app,
        "/api/v1/inventory/import",
        Some(&technician),
        "label,category\n\"unclosed,keyboard\n",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_import");
    assert!(
        body["message"]
            .as_str()
            .unwrap_or_default()
            .contains("row 2"),
        "{body}"
    );

    let (status, body) = send_csv(
        &app,
        "/api/v1/inventory/import",
        Some(&technician),
        "label,category,state\nKB,keyboard,in_stock\n",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap_or_default()
            .contains("Unknown column \"state\""),
        "{body}"
    );

    let (status, body) = send_csv(
        &app,
        "/api/v1/inventory/import",
        Some(&technician),
        "label,category\n",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_import");

    let mut too_many = String::from("label,category\n");
    for n in 0..=1000 {
        too_many.push_str(&format!("Bulk {n},mouse\n"));
    }
    let (status, body) = send_csv(
        &app,
        "/api/v1/inventory/import",
        Some(&technician),
        &too_many,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "too_many_rows");

    let assets_count = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM assets")
            .fetch_one(&pool)
            .await
            .expect("asset count")
    };
    assert_eq!(assets_count(harness.pool.clone()).await, 1);

    // A valid file imports every row and reports what it wrote.
    let csv = concat!(
        "\u{feff}label,category,serial,notes,pc\r\n",
        "\"KB, 01\",keyboard,kb-01,\"line1\nline2\",imp-desk\r\n",
        "\r\n",
        "MS-01,mouse,,,IMP-DESK\r\n",
        "Spare hub,hub,HUB-01,,\r\n",
    );
    let (status, body) = send_csv(&app, "/api/v1/inventory/import", Some(&technician), csv).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["imported"], 3, "{body}");
    assert_eq!(body["assigned"], 2, "{body}");
    assert_eq!(body["with_serial"], 2, "{body}");

    let row: (
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT a.label, a.category, a.serial, a.notes, a.state, p.name \
             FROM assets a LEFT JOIN pcs p ON p.id = a.pc_id WHERE a.label = 'KB, 01'",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("imported keyboard");
    assert_eq!(
        row,
        (
            "KB, 01".to_owned(),
            "keyboard".to_owned(),
            Some("KB-01".to_owned()),
            Some("line1\nline2".to_owned()),
            "assigned".to_owned(),
            Some("Imp-Desk".to_owned()),
        )
    );
    let spare: (String, Option<String>) =
        sqlx::query_as("SELECT state, pc_id::text FROM assets WHERE label = 'Spare hub'")
            .fetch_one(&harness.pool)
            .await
            .expect("imported hub");
    assert_eq!(spare, ("in_stock".to_owned(), None));
    let attributed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM assets a JOIN users u ON u.id = a.created_by \
         WHERE u.email = 'tech-import@krida.local'",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("import attribution");
    assert_eq!(
        attributed, 3,
        "rows belong to the operator who imported them"
    );
    let (email, imported, assigned, with_serial): (String, i64, i64, i64) = sqlx::query_as(
        "SELECT u.email, (al.metadata->>'imported')::bigint, \
                (al.metadata->>'assigned')::bigint, (al.metadata->>'with_serial')::bigint \
         FROM audit_log al JOIN users u ON u.id = al.actor_user_id \
         WHERE al.action = 'assets.import' ORDER BY al.created_at DESC LIMIT 1",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("import audit");
    assert_eq!(
        (email.as_str(), imported, assigned, with_serial),
        ("tech-import@krida.local", 3, 2, 2)
    );

    // Row-level failures name the row, write nothing and write no audit entry.
    let before = assets_count(harness.pool.clone()).await;
    let last_audit: Option<String> = sqlx::query_scalar(
        "SELECT id::text FROM audit_log WHERE action = 'assets.import' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_optional(&harness.pool)
    .await
    .expect("last import audit");
    for (csv, expected) in [
        (
            "label,category,serial,pc\nBad PC,keyboard,NEW-PC,No-Such-PC\n",
            "row 2: no PC named",
        ),
        (
            "label,category,serial,pc\nTwin,keyboard,NEW-TWIN,twin-desk\n",
            "matches 2 PCs",
        ),
        (
            "label,category,serial\nConflict,keyboard,live-1\n",
            "already registered",
        ),
        (
            "label,category,serial\nDup 1,keyboard,DUP-1\nDup 2,keyboard,dup-1\n",
            "first on row 2",
        ),
        (
            "label,category,serial\nGood,keyboard,GOOD-1\nBad,teapot,BAD-1\n",
            "row 3",
        ),
        (
            "label,category,serial,pc\nGood,keyboard,GOOD-2,No-Such-PC\nAlso,keyboard,GOOD-3,\n",
            "row 2: no PC named",
        ),
    ] {
        let (status, body) =
            send_csv(&app, "/api/v1/inventory/import", Some(&technician), csv).await;
        let message = body["message"].as_str().unwrap_or_default();
        assert_eq!(status, StatusCode::BAD_REQUEST, "{csv} -> {body}");
        assert_eq!(body["code"], "invalid_import", "{csv} -> {body}");
        assert!(message.contains(expected), "{csv} -> {body}");
    }
    assert_eq!(
        assets_count(harness.pool.clone()).await,
        before,
        "a rejected import must not leave a partial batch behind"
    );
    let last_audit_after: Option<String> = sqlx::query_scalar(
        "SELECT id::text FROM audit_log WHERE action = 'assets.import' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_optional(&harness.pool)
    .await
    .expect("last import audit");
    assert_eq!(last_audit_after, last_audit);

    // A retired unit releases its serial for a replacement in a later import.
    let hub_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM assets WHERE label = 'Spare hub'")
        .fetch_one(&harness.pool)
        .await
        .expect("hub id");
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{hub_id}/retire"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = send_csv(
        &app,
        "/api/v1/inventory/import",
        Some(&technician),
        "label,category,serial\nReplacement hub,hub,hub-01\n",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["imported"], 1, "{body}");
    let hub_count: i64 = sqlx::query_scalar("SELECT count(*) FROM assets WHERE serial = 'HUB-01'")
        .fetch_one(&harness.pool)
        .await
        .expect("hub serial history");
    assert_eq!(
        hub_count, 2,
        "the retired row is kept beside the replacement"
    );
}

#[tokio::test]
async fn a_registered_serial_is_matched_against_what_the_agents_report() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (alpha, _, _) = enrol(&app, &cookie, "Alpha-Desk").await;
    let (bravo, bravo_credential, _) = enrol(&app, &cookie, "Bravo-Desk").await;

    let (status, _, _) = send_agent(
        &app,
        &bravo_credential,
        Some(json!({
            "protocol_version": 1,
            "events": [device_event(&event_id(90), &bravo, "device_connected")]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({ "label": "KB-01", "category": "keyboard", "serial": "kb-001" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let asset_id = body["id"].as_str().expect("id").to_owned();
    assert_eq!(
        body["observation"], "plugged_in",
        "stock equipment an agent reports was never assigned"
    );
    assert_eq!(body["seen_pc_name"], "Bravo-Desk");

    // Assigning it where it actually is makes the register agree with the fleet.
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{asset_id}/assign"),
        Some(&cookie),
        Some(json!({ "pc_id": bravo })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["observation"], "in_place");
    assert_eq!(body["needs_attention"], false);

    // Assigning it elsewhere is a move the operator sees, not one that hides.
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{asset_id}/assign"),
        Some(&cookie),
        Some(json!({ "pc_id": alpha })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["observation"], "moved");
    assert_eq!(body["needs_attention"], true);

    // The PC detail view carries the register as it applies to that machine.
    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{alpha}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["assets"][0]["label"], "KB-01");
    assert_eq!(body["assets"][0]["observation"], "moved");

    let (status, body, _) =
        send(&app, "GET", "/api/v1/inventory?q=KB-0", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1);

    // "Needs attention" states the same rule as the badge, once, for the pager:
    // the moved unit is in it, and `total` agrees with the page it counts.
    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/inventory?attention=true",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1, "{body}");
    assert_eq!(body["assets"][0]["id"], asset_id.as_str());
    assert_eq!(body["assets"][0]["needs_attention"], true);

    // In place again, and the attention list is empty rather than wrong.
    let (status, _, _) = send(
        &app,
        "POST",
        &format!("/api/v1/inventory/{asset_id}/assign"),
        Some(&cookie),
        Some(json!({ "pc_id": bravo })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/inventory?attention=true",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 0, "{body}");
}

/// Two operators assigning one peripheral at once must not both record the same
/// previous assignment. The row lock serialises them, so the second audit entry
/// names the first operator's PC as the place it moved from.
#[tokio::test]
async fn concurrent_assignments_of_one_peripheral_are_serialised() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let (alpha, _, _) = enrol(&app, &owner, "Assign-Alpha").await;
    let (bravo, _, _) = enrol(&app, &owner, "Assign-Bravo").await;

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&owner),
        Some(json!({ "label": "KB-RACE", "category": "keyboard", "serial": "KB-RACE-01" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let asset_id = body["id"].as_str().expect("asset id").to_owned();
    let asset_uuid = uuid::Uuid::parse_str(&asset_id).expect("asset uuid");

    // Hold the asset row so both HTTP requests queue on `SELECT ... FOR UPDATE`.
    // Starting them without the blocker would make the overlap a matter of
    // timing; here both are provably waiting before either can read the row.
    let mut blocker = harness.pool.begin().await.expect("begin blocker");
    let locked: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM assets WHERE id = $1 FOR UPDATE")
            .bind(asset_uuid)
            .fetch_optional(&mut *blocker)
            .await
            .expect("lock asset");
    assert_eq!(locked, Some(asset_uuid));

    let assign = |pc_id: String| {
        let app = app.clone();
        let cookie = owner.clone();
        let uri = format!("/api/v1/inventory/{asset_id}/assign");
        tokio::spawn(async move {
            send(
                &app,
                "POST",
                &uri,
                Some(&cookie),
                Some(json!({ "pc_id": pc_id })),
            )
            .await
        })
    };
    let to_alpha = assign(alpha.clone());
    let to_bravo = assign(bravo.clone());

    wait_for_blocked_requests(&harness.pool, "FROM assets WHERE id = $1 FOR UPDATE", 2).await;
    blocker.commit().await.expect("release asset lock");

    let timeout = std::time::Duration::from_secs(10);
    let (from_alpha, from_bravo) = tokio::join!(
        tokio::time::timeout(timeout, to_alpha),
        tokio::time::timeout(timeout, to_bravo),
    );
    let (alpha_status, alpha_body, _) = from_alpha
        .expect("alpha assignment timed out")
        .expect("alpha assignment task");
    let (bravo_status, bravo_body, _) = from_bravo
        .expect("bravo assignment timed out")
        .expect("bravo assignment task");
    assert_eq!(alpha_status, StatusCode::OK, "{alpha_body}");
    assert_eq!(bravo_status, StatusCode::OK, "{bravo_body}");

    let final_pc: Option<uuid::Uuid> = sqlx::query_scalar("SELECT pc_id FROM assets WHERE id = $1")
        .bind(asset_uuid)
        .fetch_one(&harness.pool)
        .await
        .expect("stored assignment");
    let final_pc = final_pc.expect("asset is assigned").to_string();
    let first_pc = if final_pc == alpha {
        bravo.clone()
    } else {
        assert_eq!(final_pc, bravo, "the asset must be assigned to one racer");
        alpha.clone()
    };

    let mut transitions: Vec<(Option<String>, String)> = sqlx::query_as(
        "SELECT metadata->>'previous_pc_id', metadata->>'pc_id' FROM audit_log \
         WHERE action = 'asset.assign' AND target_id = $1",
    )
    .bind(&asset_id)
    .fetch_all(&harness.pool)
    .await
    .expect("assignment audit");
    transitions.sort();
    let mut expected = vec![
        (None, first_pc.clone()),
        (Some(first_pc.clone()), final_pc.clone()),
    ];
    expected.sort();
    assert_eq!(
        transitions, expected,
        "the second assignment must start from the first one's PC"
    );
}

#[tokio::test]
async fn a_peripheral_can_be_registered_from_the_device_the_fleet_reports() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "Prefill-Desk").await;

    let (status, _, _) = send_agent(
        &app,
        &credential,
        Some(json!({
            "protocol_version": 1,
            "events": [device_event(&event_id(91), &pc_id, "device_connected")]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{pc_id}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let device_id = body["devices"][0]["id"]
        .as_str()
        .expect("device")
        .to_owned();

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({ "device_id": device_id })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["serial"], "KB-001", "the reported serial is adopted");
    assert_eq!(body["category"], "keyboard");
    assert_eq!(body["state"], "assigned");
    assert_eq!(body["pc_id"], pc_id.as_str());
    assert_eq!(body["observation"], "in_place");

    // Registering the same unit twice is a conflict, not a second asset.
    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({ "device_id": device_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "serial_taken");
}

/// A device with no serial cannot be pre-filled into the register.
///
/// The register recognises one physical unit across machines by its serial. A
/// device whose identity is only a port path has no such thread — the same
/// keyboard on the same port of another PC is indistinguishable from a different
/// keyboard — so a register row created from it could never be confirmed. The
/// server refuses and says why, rather than storing a unit that permanently
/// reads `unobservable`.
#[tokio::test]
async fn a_device_without_a_serial_cannot_be_registered() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "Port-Desk").await;

    let (status, body, _) = send_agent(
        &app,
        &credential,
        Some(json!({
            "protocol_version": 1,
            "events": [{
                "event_id": event_id(92),
                "pc_id": pc_id,
                "occurred_at": "2026-01-01T00:00:00Z",
                "kind": "device_connected",
                "device": {
                    "key": "topology:PCIROOT(0)#USB(1)#4",
                    "tier": "topology",
                    "category": "keyboard",
                    "name": "Port Keyboard",
                    "vendor_id": 1133,
                    "product_id": 50076,
                    "port": "USB 1"
                }
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{pc_id}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let device = body["devices"]
        .as_array()
        .expect("devices")
        .iter()
        .find(|device| {
            device["stable_key"]
                .as_str()
                .is_some_and(|key| key.starts_with("topology:"))
        })
        .expect("the port-only device is listed")
        .clone();

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({ "device_id": device["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "device_has_no_serial");

    // The operator can still catalogue the unit by hand; it simply carries no
    // serial, so the register can never say where it is.
    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&cookie),
        Some(json!({ "label": "Port keyboard", "category": "keyboard" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.get("serial").is_some_and(|value| value.is_null()),
        "a hand-catalogued unit carries no serial: {body}"
    );
    assert_eq!(body["observation"], "unobservable");
    assert_eq!(body["needs_attention"], false);

    // The register is an operator surface. An agent credential is not a session
    // and cannot reach it, whatever the agent's machine is allowed to report.
    let (status, body, _) = send_with(
        &app,
        "GET",
        "/api/v1/inventory",
        Some((
            header::AUTHORIZATION.as_str(),
            &format!("Bearer {credential}"),
        )),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
}

#[tokio::test]
async fn search_boxes_treat_wildcards_and_quotes_as_text() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    enrol(&app, &cookie, "Alpha-01").await;

    for label in ["50% off", "Desk A"] {
        let (status, body, _) = send(
            &app,
            "POST",
            "/api/v1/inventory",
            Some(&cookie),
            Some(json!({ "label": label, "category": "other" })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    // `%` is a wildcard in ILIKE. Unescaped, this would return everything.
    let (status, body, _) = send(&app, "GET", "/api/v1/inventory?q=%25", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1);
    assert_eq!(body["assets"][0]["label"], "50% off");

    // `_` is the single-character wildcard; no label or PC name contains one.
    let (status, body, _) = send(&app, "GET", "/api/v1/pcs?q=_", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 0);

    // The same escaping protects the Stage 09 history screens: an unescaped `%`
    // in the event search would return the whole log.
    let (status, body, _) = send(&app, "GET", "/api/v1/events?q=%25", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["events"].as_array().expect("events").is_empty(),
        "an escaped % must match nothing: {body}"
    );
    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/audit?actor=%25&q=%25",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 0, "an escaped % must match nothing: {body}");

    // A quote is data. If it reached the statement, this would be a 500.
    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/inventory?q=%27%20OR%201%3D1%20--",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 0);
    assert!(body["assets"].as_array().expect("assets").is_empty());
}

// --- Stage 09: host health series, history export and the audit trail ------

/// Posts a heartbeat carrying a health sample taken at `sampled_at`.
async fn heartbeat_with_health(
    app: &axum::Router,
    credential: &str,
    sampled_at: &str,
    cpu_percent: f32,
) -> StatusCode {
    let value = format!("Bearer {credential}");
    let (status, _, _) = send_with(
        app,
        "POST",
        "/api/v1/agent/heartbeat",
        Some((header::AUTHORIZATION.as_str(), value.as_str())),
        Some(json!({
            "protocol_version": 1,
            "agent_version": "0.1.0",
            "uptime_secs": 1,
            "device_count": 0,
            "outbox_depth": 0,
            "health": {
                "sampled_at": sampled_at,
                "cpu_percent": cpu_percent,
                "memory_used_bytes": 4_294_967_296u64,
                "memory_total_bytes": 8_589_934_592u64,
                "disk_total_bytes": 107_374_182_400u64,
                "disk_available_bytes": 26_843_545_600u64
            }
        })),
    )
    .await;
    status
}

/// Reads a body with a session cookie, keeping the headers the CSV tests need.
async fn raw_get_cookie(
    app: &axum::Router,
    uri: &str,
    cookie: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let request = Request::builder()
        .method("GET")
        .uri(uri)
        .header(header::COOKIE.as_str(), cookie)
        .body(Body::empty())
        .expect("request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    (
        status,
        headers,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

#[tokio::test]
async fn a_health_sample_is_written_against_the_credential_not_the_body() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (alpha, alpha_credential, _) = enrol(&app, &cookie, "Alpha-Health").await;
    let (bravo, _, _) = enrol(&app, &cookie, "Bravo-Health").await;

    // An agent that names another PC in its heartbeat body must not be believed.
    // The PC is taken from the credential; the extra field is simply not read.
    let value = format!("Bearer {alpha_credential}");
    let (status, _, _) = send_with(
        &app,
        "POST",
        "/api/v1/agent/heartbeat",
        Some((header::AUTHORIZATION.as_str(), value.as_str())),
        Some(json!({
            "protocol_version": 1,
            "agent_version": "0.1.0",
            "uptime_secs": 1,
            "device_count": 0,
            "outbox_depth": 0,
            "pc_id": bravo,
            "health": {
                "sampled_at": timestamp::format(timestamp::now()),
                "cpu_percent": 30.0,
                "memory_used_bytes": 1_073_741_824u64,
                "memory_total_bytes": 8_589_934_592u64,
                "disk_total_bytes": 107_374_182_400u64,
                "disk_available_bytes": 53_687_091_200u64
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{alpha}/health?range=1h"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let alpha_samples: i64 = body["points"]
        .as_array()
        .expect("points")
        .iter()
        .map(|point| point["samples"].as_i64().expect("samples"))
        .sum();
    assert_eq!(alpha_samples, 1, "the reporting PC owns the sample: {body}");

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{bravo}/health?range=1h"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let bravo_samples: i64 = body["points"]
        .as_array()
        .expect("points")
        .iter()
        .map(|point| point["samples"].as_i64().expect("samples"))
        .sum();
    assert_eq!(
        bravo_samples, 0,
        "the PC named in the body must gain no history: {body}"
    );
}

#[tokio::test]
async fn a_repeated_heartbeat_stores_one_sample_per_timestamp() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "Health-Desk").await;

    let sampled_at = timestamp::format(timestamp::now());
    for _ in 0..2 {
        assert_eq!(
            heartbeat_with_health(&app, &credential, &sampled_at, 25.0).await,
            StatusCode::OK
        );
    }

    // The agent resends its latest sample on every heartbeat; the second
    // heartbeat must not create a second row.
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM host_samples WHERE pc_id = $1")
        .bind(pc_id.parse::<uuid::Uuid>().expect("uuid"))
        .fetch_one(&harness.pool)
        .await
        .expect("sample count");
    assert_eq!(stored, 1, "the repeated heartbeat duplicated the sample");

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{pc_id}/health?range=15m"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["range"], "15m");
    assert_eq!(body["bucket_secs"], 60);
    assert_eq!(body["retention_days"], 90);

    let points = body["points"].as_array().expect("points");
    assert_eq!(points.len(), 15, "a 15-minute range is fifteen buckets");
    let populated: Vec<&Value> = points
        .iter()
        .filter(|point| point["samples"].as_i64().unwrap_or(0) > 0)
        .collect();
    assert_eq!(populated.len(), 1, "{body}");
    // 4 GiB used of 8 GiB installed is 50 %; 25 GiB free of 100 GiB is 25 %.
    assert!(
        (populated[0]["memory_used_percent"]
            .as_f64()
            .expect("memory")
            - 50.0)
            .abs()
            < 1e-6
    );
    assert!((populated[0]["disk_free_percent"].as_f64().expect("disk") - 25.0).abs() < 1e-6);
    assert!((populated[0]["cpu_percent"].as_f64().expect("cpu") - 25.0).abs() < 1e-6);
}

#[tokio::test]
async fn the_health_series_leaves_a_gap_where_no_sample_was_taken() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "Gap-Desk").await;

    let now = timestamp::now();
    let older = timestamp::format(now - time::Duration::seconds(300));
    assert_eq!(
        heartbeat_with_health(&app, &credential, &older, 10.0).await,
        StatusCode::OK
    );
    assert_eq!(
        heartbeat_with_health(&app, &credential, &timestamp::format(now), 90.0).await,
        StatusCode::OK
    );

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{pc_id}/health?range=15m"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let points = body["points"].as_array().expect("points");
    let sampled: i64 = points
        .iter()
        .map(|point| point["samples"].as_i64().expect("samples"))
        .sum();
    assert_eq!(sampled, 2, "both samples must appear exactly once: {body}");

    // Five minutes of silence between the two samples is four empty buckets.
    let empty: Vec<&Value> = points
        .iter()
        .filter(|point| point["samples"].as_i64() == Some(0))
        .collect();
    assert!(
        !empty.is_empty(),
        "an outage must be a gap, not a line through it: {body}"
    );
    assert!(
        empty.iter().all(|point| point["cpu_percent"].is_null()
            && point["memory_used_percent"].is_null()
            && point["disk_free_percent"].is_null()),
        "an empty bucket must report no measurement rather than zero: {body}"
    );
}

#[tokio::test]
async fn a_health_read_validates_the_range_and_the_pc() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &cookie, "Bounds-Desk").await;

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{pc_id}/health?range=5m"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_range");

    let unknown = uuid::Uuid::now_v7();
    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{unknown}/health?range=24h"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test]
async fn event_history_filters_by_free_text_and_exports_the_same_rows() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &cookie, "History-Desk").await;

    let (status, _, _) = send_agent(
        &app,
        &credential,
        Some(json!({
            "protocol_version": 1,
            "events": [device_event(&event_id(401), &pc_id, "device_connected")]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/events?q=test%20keyboard",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["events"].as_array().expect("events").len(),
        1,
        "{body}"
    );
    assert_eq!(body["events"][0]["kind"], "device_connected");
    assert_eq!(body["retention"]["days"], 365, "{body}");
    assert!(
        body["retention"]["oldest_occurred_at"].is_string(),
        "{body}"
    );

    // The search is free text over the payload, the event kind and the PC name
    // together, because an operator who types "keyboard" does not know where the
    // word lives.
    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/events?q=no-such-device",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["events"].as_array().expect("events").is_empty());

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/events?q=device_connected",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["events"].as_array().expect("events").len(),
        1,
        "the kind is searchable: {body}"
    );

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/events?q=History-Desk",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["events"].as_array().expect("events").len(),
        1,
        "the PC name is searchable: {body}"
    );

    let (status, headers, body) =
        raw_get_cookie(&app, "/api/v1/events/export?q=test%20keyboard", &cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .expect("content type")
            .starts_with("text/csv"),
        "{headers:?}"
    );
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .expect("disposition")
            .starts_with("attachment; filename=\"krida-events-"),
        "{headers:?}"
    );
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(
        lines.len(),
        2,
        "the export must hold the header and the one filtered row: {body}"
    );
    assert_eq!(
        lines[0],
        "occurred_at,received_at,pc,kind,device_id,payload"
    );
    assert!(lines[1].contains("device_connected"), "{body}");

    // The export is the filtered result, not the page in view: a paging limit
    // must not narrow the file.
    let (status, _, body) = raw_get_cookie(
        &app,
        "/api/v1/events/export?q=test%20keyboard&limit=1",
        &cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body.lines().count(),
        2,
        "an export must ignore the page limit: {body}"
    );
}

#[tokio::test]
async fn an_export_past_the_cap_stops_at_the_limit_and_marks_the_file_truncated() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &cookie, "History-Cap").await;

    // Seed one row more than the cap so the export must detect truncation
    // without loading an unbounded table.
    sqlx::query(
        "INSERT INTO device_events (id, pc_id, kind, occurred_at, payload) \
         SELECT gen_random_uuid(), $1::uuid, 'agent_started', \
                timestamptz '2026-01-01T00:00:00+00' + (g || ' milliseconds')::interval, \
                jsonb_build_object('n', g) \
         FROM generate_series(1, 20001) AS g",
    )
    .bind(&pc_id)
    .execute(&harness.pool)
    .await
    .expect("seed events past the export cap");

    let (status, _, body) = raw_get_cookie(
        &app,
        &format!("/api/v1/events/export?pc_id={pc_id}"),
        &cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(
        lines.len(),
        20_002,
        "header + 20 000 rows + one truncation marker"
    );
    assert_eq!(
        lines[0],
        "occurred_at,received_at,pc,kind,device_id,payload"
    );
    assert!(
        lines[20_001].starts_with("# TRUNCATED,"),
        "the final row must say the file is truncated: {}",
        lines[20_001]
    );
    assert_eq!(lines[20_001].split(',').count(), 6);
    let (recorded, recorded_truncated): (i64, bool) = sqlx::query_as(
        "SELECT (metadata->>'rows')::bigint, (metadata->>'truncated')::boolean \
         FROM audit_log WHERE action = 'events.export' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("events.export audit entry");
    assert_eq!(recorded, 20_000);
    assert!(recorded_truncated);

    // The audit export uses the same cap and marker rule. Seed more matching
    // entries directly because audit_log is append-only by database trigger.
    sqlx::query(
        "INSERT INTO audit_log (id, actor_kind, action, metadata, created_at) \
         SELECT gen_random_uuid(), 'system', 'export.cap-test', '{}'::jsonb, \
                timestamptz '2026-01-01T00:00:00+00' + (g || ' milliseconds')::interval \
         FROM generate_series(1, 20001) AS g",
    )
    .execute(&harness.pool)
    .await
    .expect("seed audit rows past the export cap");

    let (status, _, body) =
        raw_get_cookie(&app, "/api/v1/audit/export?action=export.cap-test", &cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(
        lines.len(),
        20_002,
        "header + 20 000 rows + one truncation marker"
    );
    assert_eq!(
        lines[0],
        "created_at,actor_kind,actor_email,action,target_type,target_id,metadata"
    );
    assert!(
        lines[20_001].starts_with("# TRUNCATED,"),
        "the final row must say the file is truncated: {}",
        lines[20_001]
    );
    assert_eq!(lines[20_001].split(',').count(), 7);
    let (recorded, recorded_truncated): (i64, bool) = sqlx::query_as(
        "SELECT (metadata->>'rows')::bigint, (metadata->>'truncated')::boolean \
         FROM audit_log WHERE action = 'audit.export' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&harness.pool)
    .await
    .expect("audit.export audit entry");
    assert_eq!(recorded, 20_000);
    assert!(recorded_truncated);
}

#[tokio::test]
async fn exporting_history_needs_a_separate_permission_from_reading_it() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let technician = login_as(&harness, &app, "tech-history@krida.local", Role::Technician).await;
    let manager = login_as(&harness, &app, "manager-history@krida.local", Role::Manager).await;
    let viewer = login_as(&harness, &app, "viewer-history@krida.local", Role::Viewer).await;
    let owner = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &owner, "History-Desk").await;
    assert_eq!(
        heartbeat_with_health(
            &app,
            &credential,
            &timestamp::format(timestamp::now()),
            40.0
        )
        .await,
        StatusCode::OK
    );

    // Reading history is part of seeing the fleet.
    let (status, body, _) = send(&app, "GET", "/api/v1/events", Some(&technician), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body, _) = send(&app, "GET", "/api/v1/events", Some(&viewer), None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a viewer may read the event log: {body}"
    );
    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/pcs/{pc_id}/health?range=1h"),
        Some(&viewer),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a viewer may see health history: {body}"
    );
    let (status, body, _) = send(&app, "GET", "/api/v1/audit", Some(&technician), None).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a technician must not read the audit trail: {body}"
    );

    // Taking a copy of it is a separate permission.
    let (status, _, body) = raw_get_cookie(&app, "/api/v1/events/export", &viewer).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a viewer must not export history: {body}"
    );
    let (status, _, body) = raw_get_cookie(&app, "/api/v1/events/export", &technician).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a technician must not export history: {body}"
    );
    let (status, _, body) = raw_get_cookie(&app, "/api/v1/audit/export", &technician).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let (status, _, body) = raw_get_cookie(&app, "/api/v1/events/export", &manager).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = raw_get_cookie(&app, "/api/v1/audit/export", &manager).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn the_audit_trail_filters_by_action_and_exports_csv() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let manager = login_as(&harness, &app, "manager-audit@krida.local", Role::Manager).await;

    let (status, body, _) = send(&app, "GET", "/api/v1/audit?limit=10", Some(&manager), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["total"].as_i64().expect("total") >= 1, "{body}");
    assert_eq!(body["retention"]["days"], Value::Null, "{body}");

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/audit?action=auth.login&limit=50",
        Some(&manager),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let entries = body["entries"].as_array().expect("entries");
    assert!(!entries.is_empty(), "{body}");
    assert!(
        entries.iter().all(|entry| entry["action"] == "auth.login"),
        "{body}"
    );

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/audit?q=no-such-action",
        Some(&manager),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], 0);

    // The actor filter is the operator's own address, and it must narrow to that
    // operator rather than to everything they touched on a screen.
    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/audit?actor=manager-audit%40krida.local&limit=50",
        Some(&manager),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let entries = body["entries"].as_array().expect("entries");
    assert!(!entries.is_empty(), "{body}");
    assert!(
        entries
            .iter()
            .all(|entry| entry["actor_email"] == "manager-audit@krida.local"),
        "{body}"
    );

    let (status, headers, body) = raw_get_cookie(&app, "/api/v1/audit/export", &manager).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .expect("disposition")
            .starts_with("attachment; filename=\"krida-audit-"),
        "{headers:?}"
    );
    assert!(
        body.starts_with(
            "created_at,actor_kind,actor_email,action,target_type,target_id,metadata\n"
        ),
        "{body}"
    );
    assert!(body.contains("auth.login"), "{body}");
    let full = body.lines().count();

    // Paging parameters belong to the screen, not the file: a limit of one and a
    // non-zero offset must still produce the whole filtered result.
    let (status, _, body) =
        raw_get_cookie(&app, "/api/v1/audit/export?limit=1&offset=5", &manager).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // One row more than the first file: the first export's own `audit.export`
    // entry is now in the trail, which is also proof that taking a copy is
    // recorded.
    assert_eq!(
        body.lines().count(),
        full + 1,
        "an export must ignore paging and record itself: {body}"
    );
}

// --- Stage 10: customer sessions and the disconnection policy --------------
//
// The HTTP surface an operator uses. The policy's clock-driven decisions are
// pinned in `tests/engine.rs`, where a sweep can be run by hand; what is checked
// here is that every route exists, is permissioned, and records what it did.

/// Registers one peripheral against a PC and returns the created asset.
async fn register_asset(
    app: &axum::Router,
    cookie: &str,
    pc_id: &str,
    label: &str,
    serial: &str,
) -> Value {
    let (status, body, _) = send(
        app,
        "POST",
        "/api/v1/inventory",
        Some(cookie),
        Some(json!({
            "label": label,
            "category": "keyboard",
            "serial": serial,
            "pc_id": pc_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "register failed: {body}");
    assert_eq!(body["state"], "assigned", "{body}");
    body
}

/// Records a peripheral as the agent's ingestion path would.
async fn attach_device(harness: &Harness, pc_id: &str, serial: &str) -> krida_core::ids::DeviceId {
    let pc = pc_id.parse().expect("pc id");
    let snapshot = krida_core::device::DeviceSnapshot {
        key: format!("serial:{serial}"),
        tier: krida_core::device::IdentityTier::Serial,
        category: krida_core::device::DeviceCategory::Keyboard,
        name: format!("Keyboard {serial}"),
        vendor_id: 1133,
        product_id: 50076,
        port: Some("USB 1".to_owned()),
    };
    let id = store::upsert_device(&harness.pool, pc, &snapshot)
        .await
        .expect("device");
    store::set_device_presence(&harness.pool, id, true)
        .await
        .expect("presence");
    id
}

#[tokio::test]
async fn a_pc_cannot_hold_two_customer_sessions_at_once() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &owner, "PC-SESSION-01").await;

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&owner),
        Some(json!({
            "pc_id": pc_id,
            "customer": "  Table 7 — Alex  ",
            "minutes": 60,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["customer"], "Table 7 — Alex",
        "the label is trimmed: {body}"
    );
    assert_eq!(body["active"], true);
    assert_eq!(body["duration_secs"], 0);
    assert!(body["planned_end_at"].is_string(), "{body}");
    let first = body["id"].as_str().expect("session id").to_owned();

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&owner),
        Some(json!({ "pc_id": pc_id, "customer": "Table 7 — Sam" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "session_active", "{body}");

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/sessions?state=active",
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1, "{body}");
    assert_eq!(body["active"], 1, "{body}");
    assert_eq!(body["sessions"][0]["id"], first.as_str());

    // The partial unique index only covers live rows, so ending the first makes
    // a second rental possible. This is the half of the conflict rule a check
    // performed only at insert time would get wrong.
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/sessions/{first}/end"),
        Some(&owner),
        Some(json!({ "reason": "customer_left" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["end_reason"], "customer_left");
    assert_eq!(body["end_reason_label"], "Customer left");
    assert_eq!(body["active"], false);

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&owner),
        Some(json!({ "pc_id": pc_id, "customer": "Table 7 — Sam" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// Two front-desk operators starting a session on the same PC at once must
/// produce one live session and one `session_active` conflict, with one audit
/// entry. A table lock holds both inserts at the boundary so the overlap is
/// observed rather than hoped for.
#[tokio::test]
async fn concurrent_session_starts_on_one_pc_leave_one_active_session() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &owner, "PC-SESSION-RACE-01").await;

    let mut blocker = harness.pool.begin().await.expect("begin blocker");
    sqlx::query("LOCK TABLE customer_sessions IN SHARE MODE")
        .execute(&mut *blocker)
        .await
        .expect("hold customer_sessions");

    let start = |customer: &str| {
        let app = app.clone();
        let cookie = owner.clone();
        let pc_id = pc_id.clone();
        let customer = customer.to_owned();
        tokio::spawn(async move {
            send(
                &app,
                "POST",
                "/api/v1/sessions",
                Some(&cookie),
                Some(json!({ "pc_id": pc_id, "customer": customer })),
            )
            .await
        })
    };
    // Spawn before waiting for two blocked requests so both inserts reach the
    // table lock while it is held.
    let first = start("Table 7 - First");
    let second = start("Table 7 - Second");
    wait_for_blocked_requests(&harness.pool, "INSERT INTO customer_sessions", 2).await;
    blocker.commit().await.expect("release session table");

    let timeout = std::time::Duration::from_secs(10);
    let (first, second) = tokio::join!(
        tokio::time::timeout(timeout, first),
        tokio::time::timeout(timeout, second),
    );
    let first = first
        .expect("first session start timed out")
        .expect("first session start task");
    let second = second
        .expect("second session start timed out")
        .expect("second session start task");

    let (winner, loser) = if first.0 == StatusCode::OK {
        (first, second)
    } else {
        (second, first)
    };
    let (winner_status, winner_body, _) = winner;
    let (loser_status, loser_body, _) = loser;
    assert_eq!(winner_status, StatusCode::OK, "{winner_body}");
    assert_eq!(loser_status, StatusCode::CONFLICT, "{loser_body}");
    assert_eq!(loser_body["code"], "session_active", "{loser_body}");
    let winner_id = winner_body["id"].as_str().expect("session id").to_owned();
    let winner_customer = winner_body["customer"]
        .as_str()
        .expect("customer")
        .to_owned();

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/sessions?state=active",
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1, "{body}");
    assert_eq!(body["sessions"][0]["id"], winner_id.as_str());
    assert_eq!(body["sessions"][0]["customer"], winner_customer.as_str());

    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM customer_sessions WHERE pc_id = $1 AND ended_at IS NULL",
    )
    .bind(uuid::Uuid::parse_str(&pc_id).expect("pc uuid"))
    .fetch_one(&harness.pool)
    .await
    .expect("count live sessions");
    assert_eq!(stored, 1, "the partial unique index leaves one live row");
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'session.start' \
         AND target_id = $1",
    )
    .bind(&winner_id)
    .fetch_one(&harness.pool)
    .await
    .expect("count start audits");
    assert_eq!(audits, 1, "only the winning start is audited");
}

/// Two front-desk operators ending the same session at once must leave one
/// ended row and one `session.end` audit entry; the loser gets
/// `session_ended` without overwriting the winner's reason, note or actor. A
/// row lock holds both updates at the boundary so the overlap is observed.
#[tokio::test]
async fn concurrent_session_ends_leave_one_winner_and_one_audit_entry() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &owner, "PC-SESSION-RACE-END").await;

    // One attached asset so the winning end writes a desk snapshot and the
    // loser cannot leave a second or partial snapshot behind.
    let asset = register_asset(&app, &owner, &pc_id, "KB-END", "KB-END-SN").await;
    attach_device(&harness, &pc_id, "KB-END-SN").await;

    let first_operator =
        login_as(&harness, &app, "end-race-one@test.local", Role::Technician).await;
    let second_operator =
        login_as(&harness, &app, "end-race-two@test.local", Role::Technician).await;

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&owner),
        Some(json!({ "pc_id": pc_id, "customer": "Table 9 - Race" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let session_id = body["id"].as_str().expect("session id").to_owned();
    let session_uuid = uuid::Uuid::parse_str(&session_id).expect("session uuid");

    let mut blocker = harness.pool.begin().await.expect("begin blocker");
    sqlx::query("SELECT id FROM customer_sessions WHERE id = $1 FOR UPDATE")
        .bind(session_uuid)
        .fetch_one(&mut *blocker)
        .await
        .expect("lock session row");

    let end = |cookie: &str, email: &'static str, reason: &'static str, note: &'static str| {
        let app = app.clone();
        let cookie = cookie.to_owned();
        let session_id = session_id.clone();
        tokio::spawn(async move {
            let (status, body, _) = send(
                &app,
                "POST",
                &format!("/api/v1/sessions/{session_id}/end"),
                Some(&cookie),
                Some(json!({ "reason": reason, "note": note })),
            )
            .await;
            (email, reason, note, status, body)
        })
    };
    let first = end(
        &first_operator,
        "end-race-one@test.local",
        "customer_left",
        "Station one closed",
    );
    let second = end(
        &second_operator,
        "end-race-two@test.local",
        "operator_ended",
        "Station two closed",
    );
    wait_for_blocked_requests(&harness.pool, "UPDATE customer_sessions", 2).await;
    blocker.commit().await.expect("release session row");

    let timeout = std::time::Duration::from_secs(10);
    let (first, second) = tokio::join!(
        tokio::time::timeout(timeout, first),
        tokio::time::timeout(timeout, second),
    );
    let first = first
        .expect("first session end timed out")
        .expect("first session end task");
    let second = second
        .expect("second session end timed out")
        .expect("second session end task");

    let (winner, loser) = if first.3 == StatusCode::OK {
        (first, second)
    } else {
        (second, first)
    };
    let (winner_email, winner_reason, winner_note, winner_status, winner_body) = winner;
    let (_, _, _, loser_status, loser_body) = loser;
    assert_eq!(winner_status, StatusCode::OK, "{winner_body}");
    assert_eq!(loser_status, StatusCode::CONFLICT, "{loser_body}");
    assert_eq!(loser_body["code"], "session_ended", "{loser_body}");
    assert_eq!(winner_body["end_reason"], winner_reason, "{winner_body}");
    assert_eq!(winner_body["end_note"], winner_note, "{winner_body}");
    assert_eq!(winner_body["active"], false, "{winner_body}");
    assert!(winner_body["ended_at"].is_string(), "{winner_body}");

    let stored: (String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT end_reason, end_note, ended_by::text \
         FROM customer_sessions WHERE id = $1",
    )
    .bind(session_uuid)
    .fetch_one(&harness.pool)
    .await
    .expect("read ended session");
    assert_eq!(stored.0, winner_reason);
    assert_eq!(stored.1.as_deref(), Some(winner_note));
    let winner_user: String = sqlx::query_scalar("SELECT id::text FROM users WHERE email = $1")
        .bind(winner_email)
        .fetch_one(&harness.pool)
        .await
        .expect("winner user id");
    assert_eq!(stored.2.as_deref(), Some(winner_user.as_str()));

    let audits: Vec<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT actor_user_id::text, metadata->>'reason', metadata->>'note' \
         FROM audit_log WHERE action = 'session.end' AND target_id = $1",
    )
    .bind(&session_id)
    .fetch_all(&harness.pool)
    .await
    .expect("read end audits");
    assert_eq!(audits.len(), 1, "only the winning end is audited");
    assert_eq!(audits[0].0.as_deref(), Some(winner_user.as_str()));
    assert_eq!(audits[0].1.as_deref(), Some(winner_reason));
    assert_eq!(audits[0].2.as_deref(), Some(winner_note));

    let snapshot: Vec<(String, String)> =
        sqlx::query_as("SELECT asset_id::text, state FROM session_equipment WHERE session_id = $1")
            .bind(session_uuid)
            .fetch_all(&harness.pool)
            .await
            .expect("read desk snapshot");
    assert_eq!(
        snapshot,
        vec![(
            asset["id"].as_str().expect("asset id").to_owned(),
            "verified".to_owned()
        )]
    );

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/sessions?state=active",
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["total"], 0,
        "the session board shows no live session: {body}"
    );
}

#[tokio::test]
async fn ending_a_session_reconciles_the_desk_and_raises_the_shortfall_alert() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &owner, "PC-SESSION-02").await;

    // Two registered keyboards on this desk; both reported by the agent.
    let present = register_asset(&app, &owner, &pc_id, "KB-01", "KB-01-SN").await;
    let gone = register_asset(&app, &owner, &pc_id, "KB-02", "KB-02-SN").await;
    attach_device(&harness, &pc_id, "KB-01-SN").await;
    let gone_id = attach_device(&harness, &pc_id, "KB-02-SN").await;

    // A unit with no serial is recorded as unverifiable rather than guessed.
    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/inventory",
        Some(&owner),
        Some(json!({
            "label": "KB-03 (no serial)",
            "category": "keyboard",
            "pc_id": pc_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&owner),
        Some(json!({ "pc_id": pc_id, "customer": "Table 7 — Alex" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let session_id = body["id"].as_str().expect("session id").to_owned();

    // Everything is where the register says it is at the start.
    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/sessions/{session_id}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let states: Vec<&str> = body["equipment"]
        .as_array()
        .expect("equipment")
        .iter()
        .map(|item| item["state"].as_str().expect("state"))
        .collect();
    assert_eq!(
        states,
        vec!["verified", "verified", "unverified"],
        "the start check must report what it actually saw: {body}"
    );
    assert_eq!(
        body["alerts"].as_array().expect("alerts").len(),
        0,
        "nothing is missing yet: {body}"
    );

    // The keyboard walks out during the session.
    store::set_device_presence(&harness.pool, gone_id, false)
        .await
        .expect("absence");

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/sessions/{session_id}/end"),
        Some(&owner),
        Some(json!({
            "reason": "operator_ended",
            "note": "Customer left without the keyboard",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["end_note"], "Customer left without the keyboard");

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/sessions/{session_id}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let equipment = body["equipment"].as_array().expect("equipment");
    let missing = equipment
        .iter()
        .find(|item| item["asset_id"] == gone["id"])
        .expect("missing row");
    assert_eq!(missing["state"], "missing", "{body}");
    let verified = equipment
        .iter()
        .find(|item| item["asset_id"] == present["id"])
        .expect("verified row");
    assert_eq!(verified["state"], "verified", "{body}");

    let alerts = body["alerts"].as_array().expect("alerts");
    assert_eq!(alerts.len(), 1, "one shortfall, one alert: {body}");
    assert_eq!(
        alerts[0]["kind"], "session_equipment_missing",
        "the alert names the actual problem: {body}"
    );
    assert!(
        alerts[0]["detail"]
            .as_str()
            .expect("detail")
            .contains("at the end of"),
        "{body}"
    );
    assert!(
        alerts[0]["detail"]
            .as_str()
            .expect("detail")
            .contains("KB-02"),
        "the alert names the missing unit: {body}"
    );
}

#[tokio::test]
async fn session_alerts_use_the_in_session_severity() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &owner, "PC-SESSION-02B").await;

    register_asset(&app, &owner, &pc_id, "KB-01", "KB-01-SN").await;
    let keyboard = attach_device(&harness, &pc_id, "KB-01-SN").await;

    let (status, body, _) = send(
        &app,
        "PATCH",
        "/api/v1/alert-rules/session_equipment_missing",
        Some(&owner),
        Some(json!({ "session_severity": "critical" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["severity"], "warning", "outside-session default stays");
    assert_eq!(body["session_severity"], "critical", "{body}");

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&owner),
        Some(json!({ "pc_id": pc_id, "customer": "Table 8 - Cy" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let session_id = body["id"].as_str().expect("session id").to_owned();

    store::set_device_presence(&harness.pool, keyboard, false)
        .await
        .expect("absence");
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/sessions/{session_id}/end"),
        Some(&owner),
        Some(json!({ "reason": "operator_ended" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/sessions/{session_id}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let alerts = body["alerts"].as_array().expect("alerts");
    assert_eq!(alerts.len(), 1, "{body}");
    assert_eq!(alerts[0]["kind"], "session_equipment_missing");
    assert_eq!(alerts[0]["severity"], "critical", "{body}");
}

#[tokio::test]
async fn extending_a_session_moves_its_booked_end_and_is_audited() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &owner, "PC-SESSION-03").await;

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&owner),
        Some(json!({ "pc_id": pc_id, "customer": "Table 3 — Kim", "minutes": 30 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let session_id = body["id"].as_str().expect("id").to_owned();
    let first_end = body["planned_end_at"].as_str().expect("end").to_owned();

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/sessions/{session_id}/extend"),
        Some(&owner),
        Some(json!({ "minutes": 15 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let second_end = body["planned_end_at"].as_str().expect("end").to_owned();
    assert_ne!(first_end, second_end, "the booked end must move: {body}");

    // An extension of zero or a negative length is a mistake, not a no-op.
    for minutes in [0, -15, 1_441] {
        let (status, body, _) = send(
            &app,
            "POST",
            &format!("/api/v1/sessions/{session_id}/extend"),
            Some(&owner),
            Some(json!({ "minutes": minutes })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{minutes}: {body}");
        assert_eq!(body["code"], "invalid_duration", "{minutes}: {body}");
    }

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/audit?q=session.extend",
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["total"], 1,
        "exactly one extension happened and one entry records it: {body}"
    );

    // An ended session cannot be extended: the row is history.
    let (status, _, _) = send(
        &app,
        "POST",
        &format!("/api/v1/sessions/{session_id}/end"),
        Some(&owner),
        Some(json!({ "reason": "customer_left" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/sessions/{session_id}/extend"),
        Some(&owner),
        Some(json!({ "minutes": 30 })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "session_ended", "{body}");
}

#[tokio::test]
async fn sessions_are_watched_by_anyone_and_changed_only_by_staff() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let (pc_id, _, _) = enrol(&app, &owner, "PC-SESSION-04").await;

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&owner),
        Some(json!({ "pc_id": pc_id, "customer": "Table 1 — Ada" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let session_id = body["id"].as_str().expect("id").to_owned();

    let viewer = login_as(&harness, &app, "viewer-sessions@krida.local", Role::Viewer).await;
    let (status, body, _) = send(&app, "GET", "/api/v1/sessions", Some(&viewer), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1, "{body}");

    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/sessions/{session_id}/end"),
        Some(&viewer),
        Some(json!({ "reason": "customer_left" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "permission_denied", "{body}");

    let (status, body, _) = send(
        &app,
        "GET",
        &format!("/api/v1/sessions/{session_id}"),
        Some(&viewer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // The front desk may end what the front desk started.
    let tech = login_as(
        &harness,
        &app,
        "tech-sessions@krida.local",
        Role::Technician,
    )
    .await;
    let (status, body, _) = send(
        &app,
        "POST",
        &format!("/api/v1/sessions/{session_id}/end"),
        Some(&tech),
        Some(json!({ "reason": "customer_left" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // There is no customer credential to authenticate with, so the only way to
    // reach a mutation is as an operator. This asserts the structural property
    // rather than a rule someone could later relax.
    let (status, _, _) = send(
        &app,
        "POST",
        &format!("/api/v1/sessions/{session_id}/end"),
        None,
        Some(json!({ "reason": "customer_left" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "an unauthenticated caller cannot touch a session"
    );
}

#[tokio::test]
async fn the_disconnection_policy_starts_off_and_only_the_owner_may_change_it() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;

    let (status, body, _) = send(&app, "GET", "/api/v1/settings/policy", Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["enabled"], false,
        "the default must not change behaviour: {body}"
    );
    assert_eq!(body["warning_after_secs"], 120, "{body}");
    assert_eq!(body["grace_secs"], 300, "{body}");
    assert_eq!(body["escalate_after_secs"], 420, "{body}");

    let manager = login_as(&harness, &app, "manager-policy@krida.local", Role::Manager).await;
    let (status, body, _) = send(
        &app,
        "PATCH",
        "/api/v1/settings/policy",
        Some(&manager),
        Some(json!({ "enabled": true, "warning_after_secs": 60, "grace_secs": 60 })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    for (warning, grace, code) in [
        (29, 300, "invalid_warning_after"),
        (120, 3_601, "invalid_grace"),
    ] {
        let (status, body, _) = send(
            &app,
            "PATCH",
            "/api/v1/settings/policy",
            Some(&owner),
            Some(json!({
                "enabled": true,
                "warning_after_secs": warning,
                "grace_secs": grace,
            })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], code, "{body}");
    }

    let (status, body, _) = send(
        &app,
        "PATCH",
        "/api/v1/settings/policy",
        Some(&owner),
        Some(json!({ "enabled": true, "warning_after_secs": 90, "grace_secs": 180 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["enabled"], true);
    assert_eq!(body["escalate_after_secs"], 270);
    assert!(body["updated_at"].is_string(), "{body}");

    let (status, body, _) = send(
        &app,
        "GET",
        "/api/v1/audit?q=settings.policy",
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1, "the change is audited once: {body}");
    let entry = &body["entries"][0];
    assert_eq!(entry["target_type"], "settings", "{entry}");
    assert_eq!(entry["target_id"], "disconnection_policy", "{entry}");
    assert_eq!(
        entry["metadata"]["previous"]["enabled"], false,
        "the trail records what was replaced: {entry}"
    );
}

#[tokio::test]
async fn a_heartbeat_tells_the_agent_which_customer_is_at_the_machine() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let owner = owner_cookie(&app).await;
    let (pc_id, credential, _) = enrol(&app, &owner, "PC-SESSION-05").await;

    let heartbeat = json!({
        "protocol_version": 1,
        "agent_version": "0.1.0",
        "uptime_secs": 60,
        "device_count": 2,
        "outbox_depth": 0,
    });

    let (status, body, _) = send_with(
        &app,
        "POST",
        "/api/v1/agent/heartbeat",
        Some((
            header::AUTHORIZATION.as_str(),
            &format!("Bearer {credential}"),
        )),
        Some(heartbeat.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.get("session").is_none(),
        "an unrented machine is not told about a session: {body}"
    );

    let (status, body, _) = send(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(&owner),
        Some(json!({ "pc_id": pc_id, "customer": "Table 9 — Bo", "minutes": 45 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body, _) = send_with(
        &app,
        "POST",
        "/api/v1/agent/heartbeat",
        Some((
            header::AUTHORIZATION.as_str(),
            &format!("Bearer {credential}"),
        )),
        Some(heartbeat),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["session"]["state"], "active", "{body}");
    assert_eq!(body["session"]["customer"], "Table 9 — Bo", "{body}");
    assert!(
        body["session"]["ends_at"].is_string(),
        "the booked end travels so a desk screen can show it: {body}"
    );
    // There is no restriction field on the notice at all. Asserting the absence
    // is the point: the agent cannot be instructed to act on a session.
    let notice = body["session"].as_object().expect("notice");
    let mut keys: Vec<&str> = notice.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec!["customer", "ends_at", "started_at", "state"],
        "the notice carries display data only: {body}"
    );
}

// --- Stage 11: the authorisation matrix, the limiter and the body cap ------

/// Sends a request and keeps the response headers, which the JSON helper drops.
async fn send_keeping_headers(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
        .expect("request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, headers, value)
}

/// The whole HTTP surface, against every role, from one table.
///
/// Stage 04 proved that selected routes respect selected permissions. This test
/// proves the property for every route that exists, including the ones added
/// since, and it derives the expectation from `routes::catalogue` — the same
/// table `tests/security.rs` cross-checks against the router's own
/// declarations. A route whose handler forgets `require` fails here even if
/// nobody wrote a test for that route by hand.
#[tokio::test]
async fn every_route_enforces_the_access_the_catalogue_declares() {
    let Some(base) = require_database() else {
        return;
    };
    let mut harness = Harness::new(&base).await;
    // The matrix calls every login-class route (login and password change)
    // once per role and once anonymously, on top of the four sign-ins above.
    // Give this test enough login budget that the flood limiter does not turn
    // an authorisation assertion into an incidental 429; the flood behaviour
    // has its own test below.
    harness.state.limiter = std::sync::Arc::new(RequestLimiter::new(Limits {
        login: 64,
        ..Limits::default()
    }));
    let app = harness.router();

    let owner = owner_cookie(&app).await;
    let manager = login_as(&harness, &app, "matrix-manager@test.local", Role::Manager).await;
    let technician = login_as(&harness, &app, "matrix-tech@test.local", Role::Technician).await;
    let viewer = login_as(&harness, &app, "matrix-viewer@test.local", Role::Viewer).await;

    for (role, cookie) in [
        (Role::Owner, owner),
        (Role::Manager, manager),
        (Role::Technician, technician),
        (Role::Viewer, viewer),
    ] {
        for route in ROUTES {
            let method = route.method.as_str();
            let url = route.probe_url();
            let (status, _, _) = send(&app, method, &url, Some(&cookie), Some(json!({}))).await;

            assert_ne!(
                status,
                StatusCode::METHOD_NOT_ALLOWED,
                "{method} {url} is catalogued but the router does not answer that method"
            );

            let context = format!("{method} {url} as {}", role.code());
            match route.access {
                // These routes authenticate by body, by bearer token or by
                // ticket, so a dashboard cookie neither helps nor hurts.
                Access::Anonymous => {}
                Access::Session => assert!(
                    status != StatusCode::UNAUTHORIZED && status != StatusCode::FORBIDDEN,
                    "a signed-in operator must reach this route — {context}"
                ),
                Access::Permissions(required) => {
                    let permitted = required.iter().all(|permission| role.can(*permission));
                    if permitted {
                        assert!(
                            status != StatusCode::UNAUTHORIZED && status != StatusCode::FORBIDDEN,
                            "the role holds every permission the route names — {context}"
                        );
                    } else {
                        assert_eq!(
                            status,
                            StatusCode::FORBIDDEN,
                            "the role lacks a named permission and must be refused — {context}"
                        );
                    }
                }
                // A cookie is not an agent credential, and a cookie is not a
                // WebSocket ticket: both must be refused on their own.
                Access::Agent | Access::Ticket => assert_eq!(
                    status,
                    StatusCode::UNAUTHORIZED,
                    "the route requires a credential this caller does not hold — {context}"
                ),
            }
        }
    }

    // And with no credential at all, every route except the three public ones
    // answers 401 — not 403, and certainly not 200.
    for route in ROUTES {
        let method = route.method.as_str();
        let url = route.probe_url();
        let (status, _, _) = send(&app, method, &url, None, Some(json!({}))).await;
        match route.access {
            Access::Anonymous => assert_ne!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {url} is public but refused an anonymous caller: {status}"
            ),
            _ => assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {url} answered an anonymous caller: {status}"
            ),
        }
    }
}

#[tokio::test]
async fn a_flood_from_one_address_is_refused_while_health_still_answers() {
    let Some(base) = require_database() else {
        return;
    };
    let mut harness = Harness::new(&base).await;
    // Small budgets so the test spends three requests, not six hundred.
    harness.state.limiter = std::sync::Arc::new(RequestLimiter::new(Limits {
        login: 2,
        agent: 1,
        api: 3,
    }));
    let app = harness.router();

    for attempt in 1..=3 {
        let (status, headers, body) = send_keeping_headers(
            &app,
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "email": "nobody@test.local", "password": "wrong" })),
        )
        .await;
        if attempt < 3 {
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "attempt {attempt}: {body}"
            );
        } else {
            assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
            assert_eq!(body["code"], "rate_limited");
            assert!(
                headers.contains_key(header::RETRY_AFTER),
                "a 429 must say when the caller may retry"
            );
        }
    }

    // A spent login budget must not take the rest of the API down with it.
    for attempt in 1..=4 {
        let (status, _, _) = send_keeping_headers(&app, "GET", "/api/v1/auth/me", None).await;
        if attempt < 4 {
            assert_eq!(status, StatusCode::UNAUTHORIZED);
        } else {
            assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        }
    }

    // The liveness probe is deliberately outside every budget: a supervisor
    // must be able to ask the question even while a flood is being refused.
    for _ in 0..12 {
        let (status, _, _) = send_keeping_headers(&app, "GET", "/healthz", None).await;
        assert_eq!(status, StatusCode::OK);
    }
}

#[tokio::test]
async fn an_oversized_body_is_refused_before_it_is_read() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();

    // A body one byte past the documented cap, with the length declared the way
    // a browser or an agent declares it. Nothing should be buffered.
    let oversized = json!({
        "email": "x".repeat(krida_server::routes::MAX_BODY_BYTES + 1),
        "password": "irrelevant",
    })
    .to_string();
    let declared = oversized.len();
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, declared)
        .body(Body::from(oversized))
        .expect("request");
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    assert_eq!(
        status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "an over-cap body must be refused, not hashed: {}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(
        headers
            .get(header::CONNECTION)
            .and_then(|value| value.to_str().ok()),
        Some("close"),
        "the server must not keep reading a body it refused"
    );

    // And the streaming backstop: the same body with no declared length is cut
    // off anyway. The extractor reports that as a malformed request, which is
    // accurate — it received a truncated body it cannot parse.
    let (status, _, _) = send_keeping_headers(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "email": "x".repeat(1024 * 1024), "password": "irrelevant" })),
    )
    .await;
    assert!(
        status == StatusCode::PAYLOAD_TOO_LARGE || status == StatusCode::BAD_REQUEST,
        "an undeclared over-cap body must still be refused, got {status}"
    );
    assert_ne!(
        status,
        StatusCode::UNAUTHORIZED,
        "the login handler must never see an over-cap body"
    );
}

/// A dashboard cookie does not open a live socket, however the request is shaped.
///
/// The socket route takes a ticket, not a session cookie. A cookie is sent with
/// every request the page makes; a socket outlives the request/response cycle,
/// so accepting the cookie would leave a socket open after its session ended.
#[tokio::test]
async fn a_dashboard_cookie_cannot_open_a_live_socket() {
    let Some(base) = require_database() else {
        return;
    };
    let harness = Harness::new(&base).await;
    let app = harness.router();
    let cookie = owner_cookie(&app).await;

    // A real handshake, with the cookie and no ticket.
    for uri in ["/api/v1/ws", "/api/v1/ws?ticket=not-a-ticket"] {
        let request = Request::builder()
            .method("GET")
            .uri(uri)
            .header(header::CONNECTION, "Upgrade")
            .header(header::UPGRADE, "websocket")
            .header("Sec-WebSocket-Version", "13")
            .header("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ==")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .expect("request");
        let response = app.clone().oneshot(request).await.expect("response");
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{uri} answered a handshake made with a cookie and no ticket"
        );
    }

    // And a plain GET, so the refusal does not depend on the request looking
    // like a handshake at all.
    let (status, _, _) = send(&app, "GET", "/api/v1/ws", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
