//! Alert rules: the decisions that turn observations into alerts.
//!
//! Policy is data. Every severity, verification window and cooldown the engine
//! uses comes from `alert_rules`, so a venue can make a rule quieter without a
//! rebuild and an operator can see what the server is actually configured to do
//! (D-035).
//!
//! Three rules need time rather than a single event:
//!
//! - A removal is not raised at the instant of the disconnect. The device is
//!   marked absent, and the alert is raised by the sweep only once the rule's
//!   verification window has passed with the device still gone. A cable knocked
//!   out and pushed back in raises nothing, which is the false-positive window
//!   the roadmap asks for (D-036).
//! - Repeated removals are counted over a window per device, and the same cause
//!   is not re-raised for the rule's cooldown (D-037).
//! - A PC that stops reporting is noticed by the sweep from its last heartbeat,
//!   not by anything the agent sends. An agent that is switched off cannot
//!   report its own absence (D-038).
//!
//! Every alert this module raises or closes is written to the audit trail, with
//! the rule that produced it and the event that justified it, so the chain
//! observation -> event -> alert -> transition is always reconstructable.

use krida_core::alert::AlertKind;
use krida_core::device::DeviceCategory;
use krida_core::event::{DeviceEvent, EventKind};
use krida_core::ids::{AlertId, DeviceId, EventId, PcId};
use serde_json::json;
use tracing::{debug, info};

use crate::state::AppState;
use crate::store::{self, Actor, AuditTarget};

/// How many removals in the window constitute repeated removals.
pub const REPEAT_THRESHOLD: i64 = 3;

/// Window, in minutes, for repeated-removal detection.
pub const REPEAT_WINDOW_MINUTES: i32 = 10;

/// How far back a device seen on another PC counts as having moved here.
///
/// A day is long enough to catch a peripheral swapped between two machines
/// during a shift and short enough that a device legitimately re-deployed last
/// month does not raise a permanent alert when it first reports.
pub const MOVED_LOOKBACK_HOURS: i32 = 24;

/// Whether losing this category of device is worth an alert.
///
/// Protected peripherals are the ones the venue would lose money on. A hub is
/// included because unplugging a powered hub is how several peripherals leave at
/// once: the hub's own alert is the one that explains the rest, and the children
/// are suppressed rather than reported eleven times (see [`reconcile`]).
#[must_use]
pub const fn removal_is_alertable(category: DeviceCategory) -> bool {
    category.is_protected_peripheral() || matches!(category, DeviceCategory::Hub)
}

/// Applies the event rules to one ingested event.
///
/// Called only for events that were actually stored, so a replayed batch cannot
/// raise a second alert.
///
/// # Errors
///
/// Propagates database failures. Ingestion records the event regardless, so a
/// rule failure costs an alert rather than the evidence.
pub async fn on_event(
    state: &AppState,
    event: &DeviceEvent,
    device_id: Option<DeviceId>,
) -> anyhow::Result<()> {
    match event.kind {
        EventKind::DeviceDisconnected => on_disconnect(state, event, device_id).await,
        EventKind::DeviceConnected => on_connect(state, event, device_id).await,
        EventKind::UnknownDevice => on_unknown_device(state, event, device_id).await,
        EventKind::AgentStarted | EventKind::AgentStopped | EventKind::AgentResync => Ok(()),
    }
}

/// A removal that keeps happening is its own alert.
///
/// The first removal is not raised here: it has to survive the verification
/// window first, which the sweep enforces in [`reconcile`]. Escalation to
/// "this device keeps coming loose" is immediate, because by the third removal
/// the evidence is already in the database.
async fn on_disconnect(
    state: &AppState,
    event: &DeviceEvent,
    device_id: Option<DeviceId>,
) -> anyhow::Result<()> {
    let (Some(device), Some(device_id)) = (&event.device, device_id) else {
        return Ok(());
    };
    // The same predicate as the removal rule: a hub that keeps dropping takes
    // its children with it every time, which is exactly the pattern this alert
    // exists to report.
    if !removal_is_alertable(device.category) {
        return Ok(());
    }

    let removals =
        store::count_recent_disconnects(&state.db, device_id, REPEAT_WINDOW_MINUTES).await?;
    if removals < REPEAT_THRESHOLD {
        return Ok(());
    }

    let kind = AlertKind::RepeatedRemovals;
    let dedupe = format!("repeat:{device_id}");
    let detail = format!(
        "{} was disconnected {removals} times in {REPEAT_WINDOW_MINUTES} minutes",
        device.name
    );
    if raise(
        state,
        event.pc_id,
        Some(device_id),
        kind,
        &detail,
        &dedupe,
        Some(event.event_id),
    )
    .await?
    .is_some()
    {
        info!(%device_id, pc_id = %event.pc_id, "repeated removals alert raised");
    }
    Ok(())
}

/// A device that comes back closes its own removal alert, and a device that
/// turns up on a different PC than the one that last saw it is reported as
/// moved rather than as a second, unrelated appearance.
async fn on_connect(
    state: &AppState,
    event: &DeviceEvent,
    device_id: Option<DeviceId>,
) -> anyhow::Result<()> {
    let (Some(device), Some(device_id)) = (&event.device, device_id) else {
        return Ok(());
    };
    if !removal_is_alertable(device.category) {
        return Ok(());
    }

    let removed = store::auto_resolve_by_dedupe(
        &state.db,
        &format!("removed:{device_id}"),
        "the device was reattached",
    )
    .await?;
    audit_resolved(state, &removed, "the device was reattached").await?;

    let Some((from_pc, from_name)) =
        store::previous_holder(&state.db, event.pc_id, &device.key, MOVED_LOOKBACK_HOURS).await?
    else {
        return Ok(());
    };

    // Keyed by the pair that moved, not by the device alone: a peripheral that
    // travels back and forth is one story per direction per cooldown.
    let dedupe = format!("moved:{}:{}:{}", device.key, from_pc, event.pc_id);
    let detail = format!("{} was last seen on {from_name}", device.name);
    if raise(
        state,
        event.pc_id,
        Some(device_id),
        AlertKind::PeripheralMoved,
        &detail,
        &dedupe,
        Some(event.event_id),
    )
    .await?
    .is_some()
    {
        info!(
            %device_id,
            %from_pc,
            to = %event.pc_id,
            "peripheral moved alert raised"
        );
    }
    Ok(())
}

async fn on_unknown_device(
    state: &AppState,
    event: &DeviceEvent,
    device_id: Option<DeviceId>,
) -> anyhow::Result<()> {
    let Some(device) = &event.device else {
        return Ok(());
    };
    let dedupe = format!("unknown:{}:{}", event.pc_id, device.key);
    let detail = format!(
        "Unrecognised {} was attached: {}",
        device.category.label(),
        device.name
    );
    raise(
        state,
        event.pc_id,
        device_id,
        AlertKind::UnknownDevice,
        &detail,
        &dedupe,
        Some(event.event_id),
    )
    .await?;
    Ok(())
}

/// Raises the `pc_offline` alert for one PC that stopped reporting.
///
/// Called by the sweep, which is the only place that knows the heartbeat
/// threshold. The alert is not raised if the PC already has a live one: the
/// partial unique index on `dedupe_key` refuses the duplicate, and the rule's
/// cooldown keeps a flapping link to one alert per window.
pub async fn on_pc_offline(
    state: &AppState,
    pc_id: PcId,
    name: &str,
    threshold_secs: i64,
) -> anyhow::Result<()> {
    let detail = format!("No heartbeat from {name} for {threshold_secs} seconds");
    raise(
        state,
        pc_id,
        None,
        AlertKind::PcOffline,
        &detail,
        &format!("pc_offline:{pc_id}"),
        None,
    )
    .await?;
    Ok(())
}

/// Applies the time-based rules.
///
/// Called from the maintenance sweep. Every part is idempotent: the alert is
/// deduplicated by key, and a resolution that finds nothing to resolve writes
/// nothing.
///
/// # Errors
///
/// Propagates database failures to the sweep, which logs them and tries again
/// on the next tick.
pub async fn reconcile(state: &AppState) -> anyhow::Result<()> {
    reconcile_removals(state).await?;
    reconcile_repeated_removals(state).await?;
    let resolved = store::resolve_offline_alerts(&state.db).await?;
    audit_resolved(state, &resolved, "the PC reported again").await?;
    Ok(())
}

/// Raises removal alerts whose verification window has passed.
async fn reconcile_removals(state: &AppState) -> anyhow::Result<()> {
    let kind = AlertKind::PeripheralRemoved;
    let Some(rule) = store::alert_rule(&state.db, kind.code()).await? else {
        debug!("no rule row for peripheral_removed; removal alerts are disabled");
        return Ok(());
    };
    if !rule.enabled {
        return Ok(());
    }

    for device in store::devices_absent_for(&state.db, rule.verification_secs).await? {
        if device.hub_correlated {
            // The hub's own alert tells the story. Raising one per child would
            // page the owner eleven times for one cable.
            debug!(
                device_id = %device.device_id,
                pc_id = %device.pc_id,
                "removal explained by a hub; no separate alert"
            );
            continue;
        }

        let Some(category) = DeviceCategory::from_code(&device.category) else {
            // A category the build does not know cannot be judged; treating it
            // as protected would alert on furniture, ignoring it would hide a
            // real loss. The row is left for the next release to classify.
            debug!(category = %device.category, "unknown category; no removal alert");
            continue;
        };
        if !removal_is_alertable(category) {
            continue;
        }

        let event_id = store::latest_disconnect_event(&state.db, device.device_id).await?;
        let detail = format!("{} was disconnected and has not returned", device.name);
        if raise(
            state,
            device.pc_id,
            Some(device.device_id),
            kind,
            &detail,
            &format!("removed:{}", device.device_id),
            event_id,
        )
        .await?
        .is_some()
        {
            info!(
                device_id = %device.device_id,
                pc_id = %device.pc_id,
                absent_since = %device.absent_since,
                "peripheral removal alert raised"
            );
        }
    }
    Ok(())
}

/// Closes repeated-removal alerts once the device has stopped coming loose.
///
/// A count below the threshold over the same window is the evidence that the
/// pattern ended, which is a fact the server already has. That makes closure a
/// measurement rather than an operator's guess, while an operator can still
/// resolve it first and the sweep then finds nothing to do.
async fn reconcile_repeated_removals(state: &AppState) -> anyhow::Result<()> {
    let kind = AlertKind::RepeatedRemovals;
    for (alert_id, device_id) in store::live_alerts_of_kind(&state.db, kind.code()).await? {
        let Some(device_id) = device_id else {
            continue;
        };
        let removals =
            store::count_recent_disconnects(&state.db, device_id, REPEAT_WINDOW_MINUTES).await?;
        if removals >= REPEAT_THRESHOLD {
            continue;
        }
        let reason = format!(
            "no further removals in the last {REPEAT_WINDOW_MINUTES} minutes ({removals} of \
             {REPEAT_THRESHOLD})"
        );
        let outcome = store::transition_alert_with_reason(
            &state.db,
            alert_id,
            krida_core::alert::AlertState::Resolved,
            "system",
            None,
            &reason,
        )
        .await?;
        if matches!(
            outcome,
            store::TransitionOutcome::Applied {
                from: krida_core::alert::AlertState::Open
                    | krida_core::alert::AlertState::Acknowledged
            }
        ) {
            audit_alert_action(state, alert_id, "alert.resolved", &reason).await?;
            crate::live::announce_updated(state, alert_id).await;
            info!(%alert_id, "repeated removals alert closed: the pattern ended");
        }
    }
    Ok(())
}

/// Raises one alert under the stored rule, honouring cooldown.
///
/// Every alert the engine creates goes through here, so "was this raised" and
/// "was it audited" have exactly one answer.
async fn raise(
    state: &AppState,
    pc_id: PcId,
    device_id: Option<DeviceId>,
    kind: AlertKind,
    detail: &str,
    dedupe_key: &str,
    event_id: Option<EventId>,
) -> anyhow::Result<Option<AlertId>> {
    let Some(rule) = store::alert_rule(&state.db, kind.code()).await? else {
        debug!(kind = kind.code(), "no rule row; alert not raised");
        return Ok(None);
    };
    if !rule.enabled {
        return Ok(None);
    }
    if rule.cooldown_secs > 0
        && store::alert_raised_within(&state.db, dedupe_key, rule.cooldown_secs).await?
    {
        debug!(
            kind = kind.code(),
            dedupe = dedupe_key,
            cooldown_secs = rule.cooldown_secs,
            "alert suppressed by cooldown"
        );
        return Ok(None);
    }

    // A live customer session changes which severity row applies and is recorded
    // on the alert, so "who was sitting there" survives even for event-driven
    // alerts rather than only the session layer's own three kinds.
    let active_session = store::active_session_for_pc(&state.db, pc_id).await?;
    let in_session = active_session.is_some();
    let severity = rule.severity_for(in_session);
    let session_id = active_session.as_ref().map(|session| session.id);

    let created = store::create_alert_with_evidence(
        &state.db,
        pc_id,
        device_id,
        session_id,
        kind.code(),
        severity,
        detail,
        Some(dedupe_key),
        event_id,
    )
    .await?;

    if let Some(alert_id) = created {
        store::record_audit(
            &state.db,
            Actor::System,
            "alert.created",
            Some(AuditTarget {
                kind: "alert",
                id: &alert_id.to_string(),
            }),
            &json!({
                "kind": kind.code(),
                "severity": severity,
                "pc_id": pc_id,
                "device_id": device_id,
                "session_id": session_id,
                "dedupe_key": dedupe_key,
                "event_id": event_id,
            }),
            None,
        )
        .await?;
        crate::live::announce_created(state, alert_id).await;
        debug!(
            %alert_id,
            kind = kind.code(),
            severity = %severity,
            in_session,
            "alert raised"
        );
    }
    Ok(created)
}

/// Audits an alert action the engine took on an operator's behalf.
async fn audit_alert_action(
    state: &AppState,
    alert_id: AlertId,
    action: &str,
    reason: &str,
) -> anyhow::Result<()> {
    store::record_audit(
        &state.db,
        Actor::System,
        action,
        Some(AuditTarget {
            kind: "alert",
            id: &alert_id.to_string(),
        }),
        &json!({ "reason": reason, "actor": "system" }),
        None,
    )
    .await
}

/// Audits a batch of resolutions, which the engine closes with a fixed reason.
async fn audit_resolved(
    state: &AppState,
    resolved: &[AlertId],
    reason: &str,
) -> anyhow::Result<()> {
    for alert_id in resolved {
        audit_alert_action(state, *alert_id, "alert.resolved", reason).await?;
        crate::live::announce_updated(state, *alert_id).await;
        info!(%alert_id, reason, "alert resolved automatically");
    }
    Ok(())
}
