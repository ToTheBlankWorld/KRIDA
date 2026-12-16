//! Migration backfill checks that need a real PostgreSQL database.
//!
//! Full migrations are exercised by every integration test that calls
//! `db::connect`; this file covers data transformations that only matter for an
//! existing venue upgrading across a migration.
#![cfg(feature = "integration")]
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::time::Duration;

use sqlx::PgPool;

/// Reads the test database URL, or skips the test while saying so.
fn require_database() -> Option<String> {
    match std::env::var("KRIDA_TEST_DATABASE_URL") {
        Ok(url) => Some(url),
        Err(_) => {
            println!(
                "skipping migration test: KRIDA_TEST_DATABASE_URL is not set, so the database is unavailable"
            );
            None
        }
    }
}

/// Creates an isolated schema and returns its pool.
async fn isolated_schema(base_url: &str, prefix: &str) -> (PgPool, PgPool, String) {
    let schema = format!("{prefix}_{}", uuid::Uuid::now_v7().simple());
    let admin = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(5))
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
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&url)
        .await
        .expect("schema pool");
    (admin, pool, schema)
}

#[tokio::test]
async fn session_severity_migration_updates_untouched_seeds_and_keeps_calibrated_rules() {
    let Some(base) = require_database() else {
        return;
    };
    let (admin, pool, schema) = isolated_schema(&base, "mig").await;

    // The pre-0009 shape of `alert_rules` and the rows a venue could hold at
    // that point: untouched seeds, an operator-calibrated rule, and a rule whose
    // operator was deleted later (`updated_by` reset to NULL by the foreign key)
    // but whose severity was deliberately set to something other than the seed.
    sqlx::query(
        "CREATE TABLE alert_rules ( \
             kind text PRIMARY KEY, \
             severity text NOT NULL CHECK (severity IN ('info', 'warning', 'critical')), \
             updated_by uuid \
         )",
    )
    .execute(&pool)
    .await
    .expect("legacy table");
    sqlx::query(
        "INSERT INTO alert_rules (kind, severity, updated_by) VALUES \
             ('peripheral_removed', 'info', '0192f0c1-0000-7000-8000-000000000001'), \
             ('repeated_removals', 'info', NULL), \
             ('unknown_device', 'warning', NULL), \
             ('pc_offline', 'warning', NULL), \
             ('peripheral_moved', 'warning', NULL), \
             ('tamper_suspected', 'critical', NULL), \
             ('session_interrupted', 'warning', NULL), \
             ('session_disconnected', 'critical', NULL), \
             ('session_equipment_missing', 'warning', NULL)",
    )
    .execute(&pool)
    .await
    .expect("rows");

    sqlx::raw_sql(include_str!(
        "../migrations/0009_session_alert_severity.sql"
    ))
    .execute(&pool)
    .await
    .expect("0009 migration");

    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT kind, severity, session_severity FROM alert_rules ORDER BY kind")
            .fetch_all(&pool)
            .await
            .expect("backfilled rules");
    let rule = |kind: &str| {
        rows.iter()
            .find(|(name, _, _)| name == kind)
            .map(|(_, severity, session)| (severity.as_str(), session.as_str()))
            .expect("rule row")
    };

    assert_eq!(
        rule("peripheral_removed"),
        ("info", "info"),
        "operator-calibrated rule keeps its value in both contexts"
    );
    assert_eq!(
        rule("repeated_removals"),
        ("info", "info"),
        "a changed severity does not match the seed predicate and is preserved"
    );
    assert_eq!(
        rule("unknown_device"),
        ("warning", "critical"),
        "untouched unknown-device seed defaults lower outside and higher during a session"
    );
    assert_eq!(
        rule("session_interrupted"),
        ("warning", "warning"),
        "session-specific rules keep their existing severity"
    );
    assert_eq!(
        rule("tamper_suspected"),
        ("critical", "critical"),
        "other untouched seeds copy their existing severity"
    );

    let invalid = sqlx::query(
        "UPDATE alert_rules SET session_severity = 'severe' WHERE kind = 'unknown_device'",
    )
    .execute(&pool)
    .await;
    assert!(
        invalid.is_err(),
        "CHECK constraint must reject bad severity"
    );

    pool.close().await;
    let _ = sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&admin)
        .await;
    admin.close().await;
}
