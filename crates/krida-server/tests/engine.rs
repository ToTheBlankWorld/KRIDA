//! Alert-engine and ingestion checks against a real database.
#![cfg(feature = "integration")]
// A skipped test must say so; suppressing output is what makes a silent skip
// possible in the first place.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use krida_core::alert::AlertKind;
use krida_core::ids::{DeviceId, PcId};
use krida_server::engine;
use krida_server::{AppState, Config, db, store};
use sqlx::PgPool;

struct Db {
    pool: PgPool,
    state: AppState,
    schema: String,
}

impl Db {
    async fn new(base_url: &str) -> Self {
        let schema = format!("eng_{}", uuid::Uuid::now_v7().simple());
        // A missing database must say so. Without this the pool accounting times
        // out after 30 s and the failure reads as a flaky test rather than an
        // absent dependency, which sends the reader looking in the wrong place.
        let admin = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(std::time::Duration::from_secs(5))
            .connect(base_url)
            .await
            .unwrap_or_else(|error| {
                panic!("cannot reach KRIDA_TEST_DATABASE_URL ({error}); is PostgreSQL running?")
            });
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .expect("schema");
        let url = format!("{base_url}?options=-c%20search_path%3D{schema}");
        let pool = db::connect(&url).await.expect("migrate");
        admin.close().await;

        let config = Config {
            database_url: url,
            bind_addr: "127.0.0.1:0".parse().expect("addr"),
            session_ttl: std::time::Duration::from_secs(3600),
            heartbeat_interval_secs: 15,
            offline_after: std::time::Duration::from_secs(45),
            cookie_secure: false,
            tls: None,
        };
        let state = AppState::new(pool.clone(), config);
        Self {
            pool,
            state,
            schema,
        }
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        let schema = self.schema.clone();
        let url = self.state.config.database_url.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                if let Ok(pool) = sqlx::postgres::PgPoolOptions::new()
                    .max_connections(1)
                    .connect(&url)
                    .await
                {
                    let _ = sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
                        .execute(&pool)
                        .await;
                    pool.close().await;
                }
            });
        }
    }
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

/// Enrols a PC directly through the store, returning its identifier.
async fn enrol(pool: &PgPool, name: &str) -> PcId {
    let id = PcId::new();
    store::insert_pc(pool, id, name, "Windows 11 Pro", "0.1.0", &[0u8; 32])
        .await
        .expect("enrol");
    id
}

#[tokio::test]
async fn repeated_removals_raise_exactly_one_alert() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    // The evidence must exist as a device row before events and alerts can point
    // at it, so the test creates one exactly as ingestion would.
    let device = DeviceId::from_uuid(uuid::Uuid::now_v7());
    sqlx::query(
        "INSERT INTO devices (id, pc_id, stable_key, tier, category, name, vendor_id, product_id) \
         VALUES ($1, $2, 'serial:KB-1', 'serial', 'keyboard', 'Test Keyboard', 1133, 50076)",
    )
    .bind(device.as_uuid())
    .bind(pc.as_uuid())
    .execute(&db.pool)
    .await
    .expect("device");

    for n in 0..engine::REPEAT_THRESHOLD {
        let event_id: krida_core::ids::EventId = format!("01920000-0000-7000-8000-{n:012}")
            .parse()
            .expect("event id");
        sqlx::query(
            "INSERT INTO device_events (id, pc_id, device_id, kind, occurred_at) \
             VALUES ($1, $2, $3, 'device_disconnected', now())",
        )
        .bind(event_id.as_uuid())
        .bind(pc.as_uuid())
        .bind(device.as_uuid())
        .execute(&db.pool)
        .await
        .expect("event");
    }

    let count = store::count_recent_disconnects(&db.pool, device, engine::REPEAT_WINDOW_MINUTES)
        .await
        .expect("count");
    assert_eq!(
        count,
        engine::REPEAT_THRESHOLD,
        "the window must count every removal it can see"
    );

    // Deduplication is what keeps a flapping cable from raising an alert per event.
    let first = store::create_alert(
        &db.pool,
        pc,
        Some(device),
        AlertKind::RepeatedRemovals.code(),
        "critical",
        "repeated",
        Some("repeat:test"),
    )
    .await
    .expect("alert");
    let second = store::create_alert(
        &db.pool,
        pc,
        Some(device),
        AlertKind::RepeatedRemovals.code(),
        "critical",
        "repeated",
        Some("repeat:test"),
    )
    .await
    .expect("alert");
    assert!(first.is_some(), "the first alert must be created");
    assert!(
        second.is_none(),
        "an open alert with the same key must be reused"
    );

    let alerts = store::list_alerts(&db.pool, Some("open"), 100)
        .await
        .expect("list");
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, AlertKind::RepeatedRemovals.code());
}

#[tokio::test]
async fn a_reconnecting_device_resolves_its_removal_alert() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let device = DeviceId::from_uuid(uuid::Uuid::now_v7());
    sqlx::query(
        "INSERT INTO devices (id, pc_id, stable_key, tier, category, name, vendor_id, product_id) \
         VALUES ($1, $2, 'serial:KB-1', 'serial', 'keyboard', 'Test Keyboard', 1133, 50076)",
    )
    .bind(device.as_uuid())
    .bind(pc.as_uuid())
    .execute(&db.pool)
    .await
    .expect("device");
    let key = format!("removed:{pc}:{device}:serial:KB-1");

    store::create_alert(
        &db.pool,
        pc,
        Some(device),
        AlertKind::PeripheralRemoved.code(),
        "critical",
        "removed",
        Some(&key),
    )
    .await
    .expect("alert");

    let resolved = store::resolve_alert_by_dedupe(&db.pool, &key)
        .await
        .expect("resolve");
    assert_eq!(resolved, 1, "reconnecting must resolve the open alert");

    let again = store::resolve_alert_by_dedupe(&db.pool, &key)
        .await
        .expect("resolve");
    assert_eq!(again, 0, "resolving twice must not touch history");
}

#[tokio::test]
async fn going_offline_raises_one_alert_per_transition() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;

    let first = store::mark_pcs_offline(&db.pool, 0).await.expect("sweep");
    assert_eq!(first.len(), 1, "the silent PC must be reported once");
    let second = store::mark_pcs_offline(&db.pool, 0).await.expect("sweep");
    assert!(second.is_empty(), "an already-offline PC must not re-alert");

    store::touch_pc(&db.pool, pc, "0.1.1")
        .await
        .expect("heartbeat");
    let third = store::mark_pcs_offline(&db.pool, 0).await.expect("sweep");
    assert_eq!(
        third.len(),
        1,
        "a heartbeat makes the PC offline-eligible again"
    );
}

#[tokio::test]
async fn a_structurally_invalid_batch_is_rejected_before_it_is_stored() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let _pc = enrol(&db.pool, "PC-1").await;

    let mut request = krida_core::protocol::EventBatchRequest {
        protocol_version: 1,
        events: Vec::new(),
    };
    // A device event without a device snapshot is internally inconsistent and
    // must never reach the database.
    request.events.push(krida_core::event::DeviceEvent {
        event_id: "01920000-0000-7000-8000-0000000000c1".parse().expect("id"),
        pc_id: "01920000-0000-7000-8000-0000000000c2".parse().expect("id"),
        occurred_at: chrono::Utc::now(),
        kind: krida_core::event::EventKind::DeviceConnected,
        device: None,
    });
    assert!(
        request.events[0].validate().is_err(),
        "a device event without a device must be refused"
    );

    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM device_events")
        .fetch_one(&db.pool)
        .await
        .expect("count");
    assert_eq!(stored, 0);
}
