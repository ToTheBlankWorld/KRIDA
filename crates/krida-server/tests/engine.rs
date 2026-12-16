//! Alert-engine, lifecycle and event-history checks against a real database.
#![cfg(feature = "integration")]
// A skipped test must say so; suppressing output is what makes a silent skip
// possible in the first place.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::time::Instant;

use krida_core::alert::{AlertKind, AlertState};
use krida_core::device::{DeviceCategory, DeviceSnapshot, IdentityTier};
use krida_core::event::{DeviceEvent, EventKind};
use krida_core::ids::{AlertId, DeviceId, EventId, PcId};
use krida_core::protocol::HealthSample;
use krida_core::timestamp;
use krida_server::alerts;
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
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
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
            credential_max_age: std::time::Duration::from_secs(24 * 60 * 3600),
            cookie_secure: false,
            tls: None,
            web_dir: std::path::PathBuf::from("web/dist"),
            health_retention_days: 90,
            event_retention_days: 365,
            log_dir: None,
        };
        let state = AppState::new(pool.clone(), config);
        Self {
            pool,
            state,
            schema,
        }
    }

    /// Counts alerts, optionally filtered by kind.
    async fn alert_count(&self, kind: Option<&str>) -> i64 {
        match kind {
            Some(kind) => sqlx::query_scalar("SELECT count(*) FROM alerts WHERE kind = $1")
                .bind(kind)
                .fetch_one(&self.pool)
                .await
                .expect("alert count"),
            None => sqlx::query_scalar("SELECT count(*) FROM alerts")
                .fetch_one(&self.pool)
                .await
                .expect("alert count"),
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
///
/// The credential hash must be unique per PC (the schema enforces it), so it is
/// derived from the identifier rather than a constant.
async fn enrol(pool: &PgPool, name: &str) -> PcId {
    let id = PcId::new();
    let mut digest = [0u8; 32];
    digest[..16].copy_from_slice(id.as_uuid().as_bytes());
    store::insert_pc(pool, id, name, "Windows 11 Pro", "0.1.0", &digest)
        .await
        .expect("enrol");
    id
}

fn snapshot(key: &str, category: DeviceCategory, name: &str) -> DeviceSnapshot {
    DeviceSnapshot {
        key: key.to_owned(),
        tier: IdentityTier::Serial,
        category,
        name: name.to_owned(),
        vendor_id: 1133,
        product_id: 50076,
        port: Some("USB 1".to_owned()),
    }
}

/// Records a device exactly as ingestion does, returning its identifier.
async fn attach(pool: &PgPool, pc: PcId, device: &DeviceSnapshot) -> DeviceId {
    let id = store::upsert_device(pool, pc, device)
        .await
        .expect("device");
    store::set_device_presence(pool, id, true)
        .await
        .expect("presence");
    id
}

/// Removes a device exactly as ingestion does.
async fn detach(pool: &PgPool, device_id: DeviceId) {
    store::set_device_presence(pool, device_id, false)
        .await
        .expect("absence");
}

/// Stores an event and applies the rules to it, returning the stored event.
async fn observe(
    db: &Db,
    pc: PcId,
    kind: EventKind,
    device: Option<&DeviceSnapshot>,
) -> DeviceEvent {
    let event = DeviceEvent {
        event_id: EventId::new(),
        pc_id: pc,
        occurred_at: timestamp::now(),
        kind,
        device: device.cloned(),
    };
    let device_id = match device {
        Some(snapshot) => {
            let id = store::upsert_device(&db.pool, pc, snapshot)
                .await
                .expect("device");
            store::set_device_presence(&db.pool, id, kind != EventKind::DeviceDisconnected)
                .await
                .expect("presence");
            Some(id)
        }
        None => None,
    };
    let payload = serde_json::to_value(&event).expect("payload");
    let inserted = store::insert_event(&db.pool, &event, device_id, &payload)
        .await
        .expect("event");
    assert!(inserted, "a fresh event must be stored");
    alerts::on_event(&db.state, &event, device_id)
        .await
        .expect("rules");
    event
}

/// Sets a rule's policy directly, as the settings endpoint would.
async fn set_rule(db: &Db, kind: AlertKind, severity: &str, verification: i32, cooldown: i32) {
    store::update_alert_rule(
        &db.pool,
        kind.code(),
        store::AlertRuleUpdate {
            severity: Some(severity),
            session_severity: None,
            verification_secs: Some(verification),
            cooldown_secs: Some(cooldown),
            enabled: Some(true),
            actor: None,
        },
    )
    .await
    .expect("rule");
}

#[tokio::test]
async fn a_removal_alerts_only_after_the_verification_window() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let keyboard = snapshot("serial:KB-1", DeviceCategory::Keyboard, "Test Keyboard");
    let device = attach(&db.pool, pc, &keyboard).await;

    // A long window is the "cable knocked out and pushed back in" case: the
    // removal is recorded as evidence, but nothing is raised.
    set_rule(&db, AlertKind::PeripheralRemoved, "critical", 3600, 0).await;
    let event = observe(&db, pc, EventKind::DeviceDisconnected, Some(&keyboard)).await;
    engine::sweep(&db.state).await.expect("sweep");
    assert_eq!(db.alert_count(None).await, 0, "the window must suppress it");

    // With the window elapsed the same absence is reported. Zero is the
    // elapsed form of "the delay has passed", not a shortened test of the rule.
    set_rule(&db, AlertKind::PeripheralRemoved, "critical", 0, 0).await;
    engine::sweep(&db.state).await.expect("sweep");
    assert_eq!(db.alert_count(Some("peripheral_removed")).await, 1);

    let alert = store::list_alerts(
        &db.pool,
        &store::AlertFilter {
            limit: 10,
            ..Default::default()
        },
    )
    .await
    .expect("alerts")
    .into_iter()
    .next()
    .expect("alert");
    assert_eq!(alert.severity, "critical");
    assert_eq!(alert.state, "open");

    // The chain alert -> event must be reconstructable, which is what makes the
    // alert explainable rather than a notification with no evidence.
    let event_id = alert.event_id.expect("the alert must reference its event");
    assert_eq!(event_id, event.event_id);
    let event_row = store::event_by_id(&db.pool, event_id)
        .await
        .expect("event")
        .expect("event row");
    assert_eq!(event_row.kind, "device_disconnected");
    assert_eq!(event_row.device_id, Some(device));

    // Every alert the engine raises is audited as the system actor.
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'alert.created' AND actor_kind = 'system'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audit");
    assert_eq!(audited, 1);
}

#[tokio::test]
async fn a_device_that_returns_before_the_window_raises_nothing() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let keyboard = snapshot("serial:KB-1", DeviceCategory::Keyboard, "Test Keyboard");
    let device = attach(&db.pool, pc, &keyboard).await;

    detach(&db.pool, device).await;
    // The device is back before the sweep runs with a zero window, so it is not
    // in the absent set at all: nothing was ever raised, so nothing is resolved.
    attach(&db.pool, pc, &keyboard).await;
    engine::sweep(&db.state).await.expect("sweep");

    assert_eq!(db.alert_count(None).await, 0);
    let state: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT absent_since FROM devices WHERE id = $1")
            .bind(device.as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("device");
    assert!(state.is_none(), "a present device is not absent");
}

#[tokio::test]
async fn a_hub_removal_raises_one_alert_and_suppresses_its_children() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let hub = snapshot("serial:HUB-1", DeviceCategory::Hub, "Powered Hub");
    let mouse = snapshot("serial:MS-1", DeviceCategory::Mouse, "Gaming Mouse");
    let keyboard = snapshot("serial:KB-1", DeviceCategory::Keyboard, "Keyboard");
    let hub_id = attach(&db.pool, pc, &hub).await;
    let mouse_id = attach(&db.pool, pc, &mouse).await;
    let keyboard_id = attach(&db.pool, pc, &keyboard).await;

    set_rule(&db, AlertKind::PeripheralRemoved, "critical", 0, 0).await;
    // The operating system reports the whole tree within one notification burst.
    detach(&db.pool, hub_id).await;
    detach(&db.pool, mouse_id).await;
    detach(&db.pool, keyboard_id).await;
    engine::sweep(&db.state).await.expect("sweep");

    let alerts = store::list_alerts(
        &db.pool,
        &store::AlertFilter {
            limit: 10,
            ..Default::default()
        },
    )
    .await
    .expect("alerts");
    assert_eq!(
        alerts.len(),
        1,
        "one unplugged hub is one alert, not one per child: {alerts:?}"
    );
    assert_eq!(alerts[0].device_id, Some(hub_id));
    assert!(alerts[0].detail.contains("Powered Hub"));
}

#[tokio::test]
async fn a_flapping_hub_is_reported_as_repeated_removals() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let hub = snapshot("serial:HUB-1", DeviceCategory::Hub, "Powered Hub");
    attach(&db.pool, pc, &hub).await;

    // A hub that keeps dropping takes its children down with it every time, so
    // it is counted by the same rule as a peripheral even though it is not a
    // protected category.
    for _ in 0..alerts::REPEAT_THRESHOLD {
        observe(&db, pc, EventKind::DeviceDisconnected, Some(&hub)).await;
    }

    let alerts = store::list_alerts(
        &db.pool,
        &store::AlertFilter {
            limit: 10,
            ..Default::default()
        },
    )
    .await
    .expect("alerts");
    assert_eq!(alerts.len(), 1, "one hub, one alert: {alerts:?}");
    assert_eq!(alerts[0].kind, "repeated_removals");
    assert!(
        alerts[0].detail.contains("Powered Hub"),
        "the alert must name the device: {}",
        alerts[0].detail
    );
}

#[tokio::test]
async fn a_registered_peripheral_on_a_new_pc_is_reported_as_moved() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let first = enrol(&db.pool, "PC-1").await;
    let second = enrol(&db.pool, "PC-2").await;
    let mouse = snapshot("serial:MS-1", DeviceCategory::Mouse, "Gaming Mouse");
    attach(&db.pool, first, &mouse).await;

    let event = observe(&db, second, EventKind::DeviceConnected, Some(&mouse)).await;

    let alerts = store::list_alerts(
        &db.pool,
        &store::AlertFilter {
            limit: 10,
            ..Default::default()
        },
    )
    .await
    .expect("alerts");
    assert_eq!(alerts.len(), 1, "one appearance, one alert: {alerts:?}");
    assert_eq!(alerts[0].kind, "peripheral_moved");
    assert_eq!(alerts[0].pc_id, second);
    assert!(
        alerts[0].detail.contains("PC-1"),
        "the alert must say where it came from: {}",
        alerts[0].detail
    );
    assert_eq!(alerts[0].event_id, Some(event.event_id));
}

#[tokio::test]
async fn acknowledgement_records_actor_and_reason_and_cannot_repeat() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let user = store::create_user(
        &db.pool,
        "op@test.local",
        "Operator",
        &krida_server::auth::hash_password("test-password").expect("hash"),
        krida_core::rbac::Role::Owner,
    )
    .await
    .expect("user");

    let keyboard = snapshot("serial:KB-1", DeviceCategory::Keyboard, "Keyboard");
    let device = attach(&db.pool, pc, &keyboard).await;
    let alert_id = store::create_alert_with_evidence(
        &db.pool,
        pc,
        Some(device),
        None,
        AlertKind::PeripheralRemoved.code(),
        "critical",
        "gone",
        Some("removed:test"),
        None,
    )
    .await
    .expect("alert")
    .expect("created");

    let first = store::transition_alert_with_reason(
        &db.pool,
        alert_id,
        AlertState::Acknowledged,
        "user",
        Some(user),
        "  reviewed camera footage  ",
    )
    .await
    .expect("ack");
    assert_eq!(
        first,
        store::TransitionOutcome::Applied {
            from: AlertState::Open
        }
    );

    let history = store::alert_transitions(&db.pool, alert_id)
        .await
        .expect("history");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].actor_kind, "user");
    assert_eq!(history[0].actor_user_id, Some(user));
    assert_eq!(history[0].reason, "reviewed camera footage");
    assert_eq!(history[0].from_state, "open");
    assert_eq!(history[0].to_state, "acknowledged");

    // A second acknowledgement is not a transition; the caller must be told it
    // is a conflict rather than shown a success for a change that did not happen.
    let second = store::transition_alert_with_reason(
        &db.pool,
        alert_id,
        AlertState::Acknowledged,
        "user",
        Some(user),
        "again",
    )
    .await
    .expect("ack");
    assert_eq!(
        second,
        store::TransitionOutcome::Illegal {
            from: AlertState::Acknowledged
        }
    );

    let missing = store::transition_alert_with_reason(
        &db.pool,
        AlertId::new(),
        AlertState::Resolved,
        "user",
        Some(user),
        "nothing",
    )
    .await
    .expect("ack");
    assert_eq!(missing, store::TransitionOutcome::Missing);

    let resolved = store::transition_alert_with_reason(
        &db.pool,
        alert_id,
        AlertState::Resolved,
        "user",
        Some(user),
        "peripheral returned to the shelf",
    )
    .await
    .expect("resolve");
    assert_eq!(
        resolved,
        store::TransitionOutcome::Applied {
            from: AlertState::Acknowledged
        }
    );
    let row: String = sqlx::query_scalar("SELECT state FROM alerts WHERE id = $1")
        .bind(alert_id.as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(row, "resolved");
}

#[tokio::test]
async fn repeated_removals_alert_closes_when_the_pattern_ends() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let keyboard = snapshot("serial:KB-1", DeviceCategory::Keyboard, "Test Keyboard");
    let device = attach(&db.pool, pc, &keyboard).await;

    let mut last = EventId::new();
    for _ in 0..alerts::REPEAT_THRESHOLD {
        let event = observe(&db, pc, EventKind::DeviceDisconnected, Some(&keyboard)).await;
        last = event.event_id;
    }
    assert_eq!(db.alert_count(Some("repeated_removals")).await, 1);

    // Still inside the window: the pattern is ongoing and must stay open.
    engine::sweep(&db.state).await.expect("sweep");
    let state: String =
        sqlx::query_scalar("SELECT state FROM alerts WHERE kind = 'repeated_removals'")
            .fetch_one(&db.pool)
            .await
            .expect("state");
    assert_eq!(state, "open");

    // Age the evidence past the window; the count now says the pattern ended.
    sqlx::query(
        "UPDATE device_events SET occurred_at = now() - interval '1 hour' \
         WHERE device_id = $1 AND kind = 'device_disconnected'",
    )
    .bind(device.as_uuid())
    .execute(&db.pool)
    .await
    .expect("age");
    engine::sweep(&db.state).await.expect("sweep");

    let state: String =
        sqlx::query_scalar("SELECT state FROM alerts WHERE kind = 'repeated_removals'")
            .fetch_one(&db.pool)
            .await
            .expect("state");
    assert_eq!(state, "resolved");

    let reason: String = sqlx::query_scalar(
        "SELECT reason FROM alert_transitions WHERE to_state = 'resolved' ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&db.pool)
    .await
    .expect("reason");
    assert!(
        reason.contains("no further removals"),
        "the closure must say why: {reason}"
    );
    let audited: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'alert.resolved'")
            .fetch_one(&db.pool)
            .await
            .expect("audit");
    assert_eq!(
        audited, 1,
        "an automatic resolution is still an alert action"
    );
    assert_ne!(last, EventId::new());
}

#[tokio::test]
async fn cooldown_suppresses_a_repeat_of_the_same_cause() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let stranger = snapshot("serial:UNKNOWN-1", DeviceCategory::Other, "Unknown Device");

    // A ten-minute cooldown is the venue's protection against one flapping
    // device producing an alert per reconnect.
    set_rule(&db, AlertKind::UnknownDevice, "warning", 0, 600).await;
    observe(&db, pc, EventKind::UnknownDevice, Some(&stranger)).await;

    let alerts = store::list_alerts(
        &db.pool,
        &store::AlertFilter {
            limit: 10,
            ..Default::default()
        },
    )
    .await
    .expect("alerts");
    assert_eq!(alerts.len(), 1);
    let dedupe_key = format!("unknown:{pc}:serial:UNKNOWN-1");

    // The operator closes it; five seconds later the same device is attached
    // again. That is one incident, not two.
    let resolved = store::auto_resolve_by_dedupe(&db.pool, &dedupe_key, "operator closed it")
        .await
        .expect("resolve");
    assert_eq!(resolved.len(), 1);

    observe(&db, pc, EventKind::UnknownDevice, Some(&stranger)).await;
    assert_eq!(db.alert_count(Some("unknown_device")).await, 1);
}

#[tokio::test]
async fn severity_comes_from_the_rule_not_the_agent_payload() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let keyboard = snapshot("serial:KB-1", DeviceCategory::Keyboard, "Test Keyboard");
    let device = attach(&db.pool, pc, &keyboard).await;

    // The venue turns a removal down to `info` through the API.
    set_rule(&db, AlertKind::PeripheralRemoved, "info", 0, 0).await;
    detach(&db.pool, device).await;
    engine::sweep(&db.state).await.expect("sweep");
    let severity: String = sqlx::query_scalar("SELECT severity FROM alerts LIMIT 1")
        .fetch_one(&db.pool)
        .await
        .expect("severity");
    assert_eq!(severity, "info", "the rule, not the kind, decides severity");

    // An agent cannot escalate through its payload: the field is ignored on the
    // way in and the alert uses the stored rule.
    let stranger = snapshot("serial:UNKNOWN-2", DeviceCategory::Other, "Unknown Device");
    let mut event = DeviceEvent {
        event_id: EventId::new(),
        pc_id: pc,
        occurred_at: timestamp::now(),
        kind: EventKind::UnknownDevice,
        device: Some(stranger.clone()),
    };
    let mut payload = serde_json::to_value(&event).expect("payload");
    payload["severity"] = serde_json::json!("critical");
    payload["alert_severity"] = serde_json::json!("critical");
    // Tolerating the extra fields proves they reach no decision; the severity
    // below proves it came from `alert_rules`.
    let from_json: DeviceEvent =
        serde_json::from_value(payload.clone()).expect("unknown fields are tolerated");
    assert_eq!(from_json.kind, EventKind::UnknownDevice);
    event.event_id = from_json.event_id;
    let device_id = store::upsert_device(&db.pool, pc, &stranger)
        .await
        .expect("device");
    store::insert_event(&db.pool, &event, Some(device_id), &payload)
        .await
        .expect("event");
    alerts::on_event(&db.state, &from_json, Some(device_id))
        .await
        .expect("rules");

    let severity: String =
        sqlx::query_scalar("SELECT severity FROM alerts WHERE kind = 'unknown_device' LIMIT 1")
            .fetch_one(&db.pool)
            .await
            .expect("severity");
    assert_eq!(severity, "warning");
}

#[tokio::test]
async fn severity_follows_whether_a_customer_session_is_live_and_links_the_alert() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let rented = enrol(&db.pool, "PC-RENTED").await;
    let idle = enrol(&db.pool, "PC-IDLE").await;
    let rented_mouse = snapshot("serial:MS-RENT", DeviceCategory::Mouse, "Rented Mouse");
    let idle_mouse = snapshot("serial:MS-IDLE", DeviceCategory::Mouse, "Idle Mouse");
    let rented_device = attach(&db.pool, rented, &rented_mouse).await;
    let idle_device = attach(&db.pool, idle, &idle_mouse).await;

    let session = store::create_customer_session(&db.pool, rented, "Table 7", None, None, &[])
        .await
        .expect("session")
        .expect("no conflict on a free PC");

    // Compress only the verification window; both severity values stay at
    // the seeded defaults so the test exercises the real out-of-the-box rule.
    store::update_alert_rule(
        &db.pool,
        AlertKind::PeripheralRemoved.code(),
        store::AlertRuleUpdate {
            verification_secs: Some(0),
            cooldown_secs: Some(0),
            ..Default::default()
        },
    )
    .await
    .expect("rule");

    detach(&db.pool, rented_device).await;
    detach(&db.pool, idle_device).await;
    engine::sweep(&db.state).await.expect("sweep");

    let rented_alert: (String, Option<String>) = sqlx::query_as(
        "SELECT severity, session_id::text FROM alerts \
         WHERE pc_id = $1 AND kind = 'peripheral_removed'",
    )
    .bind(rented.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("rented alert");
    assert_eq!(
        rented_alert.0, "critical",
        "a removal during a paid session uses the in-session rule"
    );
    assert_eq!(
        rented_alert.1,
        Some(session.id.to_string()),
        "the alert records which session was live"
    );

    let idle_alert: (String, Option<String>) = sqlx::query_as(
        "SELECT severity, session_id::text FROM alerts \
         WHERE pc_id = $1 AND kind = 'peripheral_removed'",
    )
    .bind(idle.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("idle alert");
    assert_eq!(
        idle_alert.0, "warning",
        "the same removal on an idle PC uses the lower default"
    );
    assert_eq!(idle_alert.1, None, "no session was live on the idle PC");

    let audited: (String, Option<String>) = sqlx::query_as(
        "SELECT metadata->>'severity', metadata->>'session_id' FROM audit_log \
         WHERE action = 'alert.created' AND metadata->>'pc_id' = $1",
    )
    .bind(rented.to_string())
    .fetch_one(&db.pool)
    .await
    .expect("alert audit");
    assert_eq!(audited.0, "critical");
    assert_eq!(audited.1, Some(session.id.to_string()));
}

#[tokio::test]
async fn a_disabled_rule_raises_nothing() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let keyboard = snapshot("serial:KB-1", DeviceCategory::Keyboard, "Keyboard");
    let device = attach(&db.pool, pc, &keyboard).await;

    store::update_alert_rule(
        &db.pool,
        AlertKind::PeripheralRemoved.code(),
        store::AlertRuleUpdate {
            enabled: Some(false),
            verification_secs: Some(0),
            ..Default::default()
        },
    )
    .await
    .expect("rule");
    detach(&db.pool, device).await;
    engine::sweep(&db.state).await.expect("sweep");
    assert_eq!(db.alert_count(None).await, 0);
}

#[tokio::test]
async fn an_offline_pc_alerts_and_the_alert_clears_when_it_returns() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;

    store::mark_pcs_offline(&db.pool, 0).await.expect("offline");
    alerts::on_pc_offline(&db.state, pc, "PC-1", 0)
        .await
        .expect("alert");
    assert_eq!(db.alert_count(Some("pc_offline")).await, 1);

    // Still offline: the live alert is not raised twice.
    engine::sweep(&db.state).await.expect("sweep");
    assert_eq!(db.alert_count(Some("pc_offline")).await, 1);

    store::touch_pc(&db.pool, pc, "0.1.1")
        .await
        .expect("heartbeat");
    engine::sweep(&db.state).await.expect("sweep");
    let state: String = sqlx::query_scalar("SELECT state FROM alerts WHERE kind = 'pc_offline'")
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "resolved", "a heartbeat closes the offline alert");
}

#[tokio::test]
async fn event_history_pages_without_skipping_or_repeating() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;

    // Five events in the same millisecond is what a batch produces, and it is
    // the case a timestamp-only cursor gets wrong.
    let at: time::OffsetDateTime = timestamp::parse("2026-01-01T00:00:00Z").expect("time");
    let mut ids = Vec::new();
    for _ in 0..5u128 {
        let event = DeviceEvent {
            event_id: EventId::new(),
            pc_id: pc,
            occurred_at: at,
            kind: EventKind::AgentStarted,
            device: None,
        };
        let payload = serde_json::to_value(&event).expect("payload");
        store::insert_event(&db.pool, &event, None, &payload)
            .await
            .expect("event");
        ids.push(event.event_id.to_string());
    }

    let mut seen = Vec::new();
    let mut cursor = None;
    for _ in 0..5 {
        let page = store::list_events(
            &db.pool,
            store::EventFilter {
                pc_id: Some(pc),
                limit: 2,
                before: cursor,
                ..Default::default()
            },
        )
        .await
        .expect("page");
        if page.is_empty() {
            break;
        }
        cursor = page.last().map(|event| (event.occurred_at, event.id));
        seen.extend(page.iter().map(|event| event.id.to_string()));
    }

    assert_eq!(seen.len(), 5, "every event must appear exactly once");
    let mut unique = seen.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 5, "no event may repeat across pages");
    for id in &ids {
        assert!(seen.contains(id), "{id} was skipped");
    }
}

#[tokio::test]
async fn a_two_hundred_event_burst_raises_one_alert_and_stores_every_event() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;
    let keyboard = snapshot("serial:KB-1", DeviceCategory::Keyboard, "Test Keyboard");
    let device = attach(&db.pool, pc, &keyboard).await;
    detach(&db.pool, device).await;

    let started = Instant::now();
    for _ in 0..200 {
        observe(&db, pc, EventKind::DeviceDisconnected, Some(&keyboard)).await;
    }
    let elapsed = started.elapsed();

    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM device_events")
        .fetch_one(&db.pool)
        .await
        .expect("events");
    assert_eq!(events, 200, "every event is evidence and must be stored");
    assert_eq!(
        db.alert_count(Some("repeated_removals")).await,
        1,
        "one flapping device is one alert under burst"
    );
    println!(
        "burst: 200 events in {} ms ({:.2} ms/event)",
        elapsed.as_millis(),
        elapsed.as_secs_f64() * 1000.0 / 200.0
    );
    assert!(
        elapsed < std::time::Duration::from_secs(30),
        "200 events took {elapsed:?}; the rule path is not usable at that rate"
    );
}

#[tokio::test]
async fn alert_latency_from_event_to_row() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-1").await;

    let mut samples = Vec::new();
    for n in 0..50 {
        let device = snapshot(
            &format!("serial:UNKNOWN-{n}"),
            DeviceCategory::Other,
            "Unknown Device",
        );
        let started = Instant::now();
        observe(&db, pc, EventKind::UnknownDevice, Some(&device)).await;
        samples.push(started.elapsed());
    }
    samples.sort();
    let median = samples[samples.len() / 2];
    let p95 = samples[samples.len() * 95 / 100];
    println!(
        "alert latency (ingestion -> row, loopback PostgreSQL): median {} ms, p95 {} ms, max {} ms",
        median.as_millis(),
        p95.as_millis(),
        samples.last().expect("sample").as_millis()
    );
    assert_eq!(db.alert_count(Some("unknown_device")).await, 50);
    assert!(
        p95 < std::time::Duration::from_secs(2),
        "p95 alert latency was {p95:?} on loopback"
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
    request.events.push(DeviceEvent {
        event_id: "01920000-0000-7000-8000-0000000000c1".parse().expect("id"),
        pc_id: "01920000-0000-7000-8000-0000000000c2".parse().expect("id"),
        occurred_at: timestamp::now(),
        kind: EventKind::DeviceConnected,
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

#[tokio::test]
async fn retention_removes_only_history_older_than_its_window() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-Retention").await;
    let now = timestamp::now();

    // The configured windows are 365 days for events and 90 for samples; each
    // pair straddles its cutoff.
    for days in [500i64, 1] {
        let event = DeviceEvent {
            event_id: EventId::new(),
            pc_id: pc,
            occurred_at: now - time::Duration::days(days),
            kind: EventKind::AgentStarted,
            device: None,
        };
        store::insert_event(&db.pool, &event, None, &serde_json::json!({}))
            .await
            .expect("event");
    }
    for days in [200i64, 0] {
        let sample = HealthSample {
            sampled_at: now - time::Duration::days(days),
            cpu_percent: 5.0,
            memory_used_bytes: 1,
            memory_total_bytes: 2,
            disk_total_bytes: 10,
            disk_available_bytes: 5,
        };
        store::insert_host_sample(&db.pool, pc, &sample)
            .await
            .expect("sample");
    }

    engine::sweep(&db.state).await.expect("sweep");

    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM device_events")
        .fetch_one(&db.pool)
        .await
        .expect("events");
    assert_eq!(events, 1, "the event outside the 365-day window survived");
    let samples: i64 = sqlx::query_scalar("SELECT count(*) FROM host_samples")
        .fetch_one(&db.pool)
        .await
        .expect("samples");
    assert_eq!(samples, 1, "the sample outside the 90-day window survived");
}

// --- Stage 10: the disconnection policy -----------------------------------
//
// The policy is clock-driven, so it is exercised here rather than through HTTP:
// a sweep can be run by hand and the session's timestamps moved into the past.
// The pure decision itself is pinned in `krida-core::session`.

/// Turns the policy on with explicit thresholds, as the owner would.
async fn enable_policy(db: &Db, warning_secs: i32, grace_secs: i32) {
    sqlx::query(
        "UPDATE venue_settings \
         SET policy_enabled = true, policy_warning_secs = $1, policy_grace_secs = $2",
    )
    .bind(warning_secs)
    .bind(grace_secs)
    .execute(&db.pool)
    .await
    .expect("policy");
}

/// Opens a session and moves it, and the PC's heartbeat, `minutes` into the past.
async fn rented_and_silent(db: &Db, pc: PcId, customer: &str, minutes: i32) -> uuid::Uuid {
    let session = store::create_customer_session(&db.pool, pc, customer, None, None, &[])
        .await
        .expect("session")
        .expect("no conflict");
    for sql in [
        "UPDATE customer_sessions SET started_at = now() - make_interval(mins => $2) WHERE id = $1",
        "UPDATE pcs SET last_seen_at = now() - make_interval(mins => $2) WHERE id = $1",
    ] {
        // The second statement targets `pcs`, so its identifier is the PC.
        let id = if sql.contains("customer_sessions") {
            session.id.as_uuid()
        } else {
            pc.as_uuid()
        };
        sqlx::query(sql)
            .bind(id)
            .bind(minutes)
            .execute(&db.pool)
            .await
            .expect("backdate");
    }
    session.id.as_uuid()
}

#[tokio::test]
async fn a_disabled_policy_reports_nothing_about_a_silent_session() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-POLICY-OFF").await;
    rented_and_silent(&db, pc, "Table 2 — Ada", 60).await;

    // The migration seeds the policy disabled; nothing in this test turns it on.
    engine::sweep(&db.state).await.expect("sweep");
    engine::sweep(&db.state).await.expect("sweep");

    assert_eq!(
        db.alert_count(Some("session_interrupted")).await,
        0,
        "a venue that never enabled the policy sees no session alerts"
    );
    assert_eq!(
        db.alert_count(Some("session_disconnected")).await,
        0,
        "a venue that never enabled the policy sees no session alerts"
    );
}

#[tokio::test]
async fn the_policy_warns_then_escalates_once_and_never_touches_the_machine() {
    let Some(base) = require_database() else {
        return;
    };
    let db = Db::new(&base).await;
    let pc = enrol(&db.pool, "PC-POLICY-ON").await;
    enable_policy(&db, 120, 300).await;
    let session_id = rented_and_silent(&db, pc, "Table 4 — Bo", 20).await;

    engine::sweep(&db.state).await.expect("first sweep");

    let (warned, escalated): (Option<time::OffsetDateTime>, Option<time::OffsetDateTime>) =
        sqlx::query_as("SELECT warned_at, escalated_at FROM customer_sessions WHERE id = $1")
            .bind(session_id)
            .fetch_one(&db.pool)
            .await
            .expect("session row");
    assert!(warned.is_some(), "the warning threshold fired");
    assert!(
        escalated.is_none(),
        "the warning comes first even when the clock is already past both thresholds"
    );
    assert_eq!(db.alert_count(Some("session_interrupted")).await, 1);

    // A second pass escalates: the warning is recorded, so the next decision is
    // the escalation even though one glance at the clock crossed both
    // thresholds. The record then reads in the order a person would see it.
    engine::sweep(&db.state).await.expect("second sweep");
    assert_eq!(
        db.alert_count(Some("session_interrupted")).await,
        1,
        "a threshold fires once per session, not once per tick"
    );

    let escalated: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT escalated_at FROM customer_sessions WHERE id = $1")
            .bind(session_id)
            .fetch_one(&db.pool)
            .await
            .expect("session row");
    assert!(escalated.is_some(), "the escalation fired on the next pass");
    assert_eq!(db.alert_count(Some("session_disconnected")).await, 1);

    // Further passes add nothing: both thresholds have fired.
    engine::sweep(&db.state).await.expect("third sweep");
    engine::sweep(&db.state).await.expect("fourth sweep");
    assert_eq!(
        db.alert_count(Some("session_interrupted")).await,
        1,
        "no second warning"
    );
    assert_eq!(
        db.alert_count(Some("session_disconnected")).await,
        1,
        "no second escalation"
    );

    // The alert carries the session, so the queue can say who was at the machine.
    let linked: i64 =
        sqlx::query_scalar("SELECT count(*) FROM alerts WHERE kind = $1 AND session_id = $2")
            .bind("session_disconnected")
            .bind(session_id)
            .fetch_one(&db.pool)
            .await
            .expect("linked alerts");
    assert_eq!(linked, 1);

    // Nothing was done to the machine: the session is still open, and a venue
    // that has not been paid has to end it themselves.
    let ended: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT ended_at FROM customer_sessions WHERE id = $1")
            .bind(session_id)
            .fetch_one(&db.pool)
            .await
            .expect("session row");
    assert!(
        ended.is_none(),
        "the policy reports a disconnection; it never ends the rental (D-010)"
    );
}
