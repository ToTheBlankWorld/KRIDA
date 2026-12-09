//! Background maintenance.
//!
//! Two jobs run on a timer: expiring sessions, and noticing PCs that have stopped
//! reporting. Both are idempotent, so a restart mid-cycle loses nothing.

use std::sync::Arc;
use std::time::Duration;

use tokio::time::{MissedTickBehavior, interval};
use tracing::{info, warn};

use krida_core::alert::{AlertKind, Severity};
use krida_core::event::{DeviceEvent, EventKind};
use krida_core::ids::DeviceId;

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

/// How many removals in the window constitute repeated removals.
pub const REPEAT_THRESHOLD: i64 = 3;
/// Window, in minutes, for repeated-removal detection.
pub const REPEAT_WINDOW_MINUTES: i32 = 10;

/// Applies the alert rules to one ingested event.
///
/// Rules live here rather than in the ingestion handler so that the same
/// decision is made no matter how an event arrived.
///
/// # Errors
///
/// Propagates database failures. The caller records the event regardless, so a
/// rule failure costs an alert rather than the evidence.
pub async fn on_event(
    state: &AppState,
    event: &DeviceEvent,
    device_id: Option<DeviceId>,
) -> anyhow::Result<()> {
    match event.kind {
        EventKind::DeviceDisconnected => {
            let (Some(device), Some(device_id)) = (&event.device, device_id) else {
                return Ok(());
            };
            if !device.category.is_protected_peripheral() {
                return Ok(());
            }

            let dedupe = format!("removed:{}:{}:{}", event.pc_id, device_id, device.key);
            let kind = AlertKind::PeripheralRemoved;
            store::create_alert(
                &state.db,
                event.pc_id,
                Some(device_id),
                kind.code(),
                severity_code(kind.default_severity()),
                &format!("{} was disconnected", device.name),
                Some(&dedupe),
            )
            .await?;

            let removals =
                store::count_recent_disconnects(&state.db, device_id, REPEAT_WINDOW_MINUTES)
                    .await?;
            if removals >= REPEAT_THRESHOLD {
                let repeat = AlertKind::RepeatedRemovals;
                let repeat_dedupe = format!("repeat:{}:{}:{}", event.pc_id, device_id, device.key);
                store::create_alert(
                    &state.db,
                    event.pc_id,
                    Some(device_id),
                    repeat.code(),
                    severity_code(repeat.default_severity()),
                    &format!(
                        "{} was disconnected {removals} times in {REPEAT_WINDOW_MINUTES} minutes",
                        device.name
                    ),
                    Some(&repeat_dedupe),
                )
                .await?;
            }
        }
        EventKind::DeviceConnected => {
            if let (Some(device), Some(device_id)) = (&event.device, device_id) {
                let dedupe = format!("removed:{}:{}:{}", event.pc_id, device_id, device.key);
                let resolved = store::resolve_alert_by_dedupe(&state.db, &dedupe).await?;
                if resolved > 0 {
                    info!(%device_id, "peripheral returned; removal alert resolved");
                }
            }
        }
        EventKind::UnknownDevice => {
            let Some(device) = &event.device else {
                return Ok(());
            };
            let kind = AlertKind::UnknownDevice;
            let dedupe = format!("unknown:{}:{}", event.pc_id, device.key);
            store::create_alert(
                &state.db,
                event.pc_id,
                device_id,
                kind.code(),
                severity_code(kind.default_severity()),
                &format!(
                    "Unrecognised {} was attached: {}",
                    device.category.label(),
                    device.name
                ),
                Some(&dedupe),
            )
            .await?;
        }
        EventKind::AgentStarted | EventKind::AgentStopped | EventKind::AgentResync => {}
    }
    Ok(())
}

/// Maps a severity to its wire code.
#[must_use]
pub const fn severity_code(severity: Severity) -> &'static str {
    match severity {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Critical => "critical",
    }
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
    let went_offline = store::mark_pcs_offline(&state.db, threshold).await?;

    for (pc_id, name) in went_offline {
        warn!(%pc_id, pc = %name, "PC went offline");
        let detail = format!("No heartbeat from {name} for {threshold} seconds");
        let dedupe = format!("pc_offline:{pc_id}");
        store::create_alert(
            &state.db,
            pc_id,
            None,
            "pc_offline",
            "warning",
            &detail,
            Some(&dedupe),
        )
        .await?;
    }

    state.throttle.prune();

    Ok(())
}
