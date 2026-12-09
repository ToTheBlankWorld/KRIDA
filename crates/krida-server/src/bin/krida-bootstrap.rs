//! First-run bootstrap.
//!
//! Creating the first owner is a chicken-and-egg problem: every endpoint that
//! creates a user requires a session, and a session requires a user. Rather than
//! leaving a default password in the schema, the binary creates an owner only
//! when the user table is empty and takes the password from the environment.

use std::env;

use anyhow::{Context, bail};
use krida_core::rbac::Role;
use krida_server::auth::hash_password;
use krida_server::db;
use krida_server::store;

/// Minimum password length for the bootstrap owner.
pub const MIN_PASSWORD_LENGTH: usize = 12;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_target(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let database_url = env::var("KRIDA_DATABASE_URL").context("KRIDA_DATABASE_URL must be set")?;
    let email = env::var("KRIDA_BOOTSTRAP_EMAIL").context("KRIDA_BOOTSTRAP_EMAIL must be set")?;
    let password =
        env::var("KRIDA_BOOTSTRAP_PASSWORD").context("KRIDA_BOOTSTRAP_PASSWORD must be set")?;
    let display_name = env::var("KRIDA_BOOTSTRAP_NAME").unwrap_or_else(|_| "Owner".to_owned());

    let email = email.trim().to_lowercase();
    if email.is_empty() || !email.contains('@') {
        bail!("KRIDA_BOOTSTRAP_EMAIL is not a valid email address");
    }
    if password.len() < MIN_PASSWORD_LENGTH {
        bail!("KRIDA_BOOTSTRAP_PASSWORD must be at least {MIN_PASSWORD_LENGTH} characters");
    }

    let pool = db::connect(&database_url).await?;

    let existing = store::count_users(&pool).await?;
    if existing > 0 {
        // Refusing rather than overwriting keeps this binary safe to leave in
        // a deployment script: it cannot be used to reset a forgotten password.
        bail!("{existing} user account(s) already exist; bootstrap is a first-run step only");
    }

    let hash = hash_password(&password)?;
    let id = store::create_user(&pool, &email, display_name.trim(), &hash, Role::Owner).await?;

    store::record_audit(
        &pool,
        store::Actor::Anonymous,
        "user.bootstrap",
        Some(store::AuditTarget {
            kind: "user",
            id: &id.to_string(),
        }),
        &serde_json::json!({ "email": email, "role": "owner" }),
        None,
    )
    .await?;

    tracing::info!(user_id = %id, %email, "owner account created");
    Ok(())
}
