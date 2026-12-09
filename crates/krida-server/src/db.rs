//! Database connectivity and migrations.

use std::time::Duration;

use anyhow::{Context, Result};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

/// Builds a connection pool and applies pending migrations.
///
/// Migrations run before the listener binds: serving requests against a
/// half-migrated schema would produce failures that look like application bugs.
///
/// # Errors
///
/// Returns an error when the database is unreachable or a migration fails.
pub async fn connect(database_url: &str) -> Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(16)
        .min_connections(2)
        .acquire_timeout(Duration::from_secs(5))
        .idle_timeout(Duration::from_secs(600))
        .connect(database_url)
        .await
        .context("could not connect to PostgreSQL")?;

    sqlx::migrate!()
        .run(&pool)
        .await
        .context("database migration failed")?;

    Ok(pool)
}

/// Runs a trivial query to confirm the pool is usable.
///
/// # Errors
///
/// Returns an error when the database does not answer.
pub async fn ping(pool: &PgPool) -> Result<()> {
    sqlx::query("SELECT 1")
        .execute(pool)
        .await
        .context("database ping failed")?;
    Ok(())
}
