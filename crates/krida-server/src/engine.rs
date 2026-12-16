//! Background maintenance.
//!
//! The loop runs every [`TICK`] and does four things, all idempotent so a restart
//! mid-cycle loses nothing:
//!
//! 1. Expire operator sessions.
//! 2. Notice PCs whose heartbeat lapsed and raise `pc_offline` for them.
//! 3. Apply the alert engine's time-based rules: raise removals that survived
//!    their verification window, close repeated-removal alerts whose pattern
//!    ended, and resolve offline alerts for PCs that are reporting again.
//! 4. Apply the venue's disconnection policy to running customer sessions.
//! 5. Prune the in-memory login throttle and the per-address request limiter.
//! 6. Delete event history and host samples older than their retention window.
//!
//! The rules themselves live in [`crate::alerts`]; this module owns the clock and
//! the order of operations, not the policy.

use std::sync::Arc;
use std::time::Duration;

use krida_core::timestamp;
use time::Duration as TimeDuration;
use tokio::time::{MissedTickBehavior, interval};
use tracing::{info, warn};

use crate::alerts;
use crate::state::AppState;
use crate::store;

/// How often maintenance runs.
pub const TICK: Duration = Duration::from_secs(15);

/// Starts the maintenance loop.
///
/// The task runs until the process exits; it holds a clone of the state rather
/// than a reference so it outlives the request scope.
pub fn spawn(state: AppState) {
    let state = Arc::new(state);
    tokio::spawn(async move {
        let mut ticker = interval(TICK);
        ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            if let Err(error) = sweep(&state).await {
                warn!(error = %error, "maintenance sweep failed");
            }
        }
    });
}

/// One maintenance pass.
///
/// # Errors
///
/// Propagates database failures so the loop can log them without stopping.
pub async fn sweep(state: &AppState) -> anyhow::Result<()> {
    let purged = store::purge_expired_sessions(&state.db).await?;
    if purged > 0 {
        info!(count = purged, "expired sessions removed");
    }

    let threshold = i64::try_from(state.config.offline_after.as_secs()).unwrap_or(45);
    for (pc_id, name) in store::mark_pcs_offline(&state.db, threshold).await? {
        warn!(%pc_id, pc = %name, "PC went offline");
        // A rule failure costs one alert; the PC is already marked offline and
        // the next tick sees it in the same state, so the alert is retried
        // rather than lost.
        if let Err(error) = alerts::on_pc_offline(state, pc_id, &name, threshold).await {
            warn!(%pc_id, error = %error, "could not raise offline alert");
        }
    }

    alerts::reconcile(state).await?;
    // Last of the decision passes: the policy reads the session and the PC's last
    // heartbeat, both of which the steps above have just finished updating. A
    // failure here costs one pass; the session row only records a threshold that
    // actually fired, so the next tick tries again from the same state.
    if let Err(error) = crate::sessions::reconcile_policy(state).await {
        warn!(error = %error, "disconnection policy pass failed");
    }
    state.live.prune_tickets();
    state.throttle.prune();
    state.limiter.prune();

    // Retention runs last: it is maintenance, not an alert input, and a slow
    // delete must not delay noticing a PC that stopped reporting.
    let now = timestamp::now();
    let event_cutoff = now - TimeDuration::days(i64::from(state.config.event_retention_days));
    let events = store::purge_events(&state.db, event_cutoff).await?;
    if events > 0 {
        info!(
            count = events,
            days = state.config.event_retention_days,
            "event history older than retention removed"
        );
    }

    let sample_cutoff = now - TimeDuration::days(i64::from(state.config.health_retention_days));
    let samples = store::purge_host_samples(&state.db, sample_cutoff).await?;
    if samples > 0 {
        info!(
            count = samples,
            days = state.config.health_retention_days,
            "host samples older than retention removed"
        );
    }

    Ok(())
}
