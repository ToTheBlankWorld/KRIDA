//! Customer session lifecycle and the venue's disconnection policy.
//!
//! The routes translate HTTP; this module holds the rules. Three of them are
//! worth stating before the code:
//!
//! - **One live session per PC.** The database enforces it with a partial unique
//!   index, so `start` reports the conflict instead of checking and racing.
//! - **The register is checked at both boundaries.** Starting a rental records
//!   what the desk was supposed to have; ending it records the same again. The
//!   two rows together are the evidence that a keyboard left the desk during a
//!   named customer's time, rather than an operator's recollection.
//! - **Nothing is enforced on the machine.** The policy raises alerts and marks
//!   the session. It never locks, logs off or throttles a PC, and the agent is
//!   only ever told what the session *is* (D-010).

use krida_core::ids::{AssetId, CustomerSessionId, PcId};
use krida_core::session::{
    self, CustomerSession, DisconnectionPolicy, PolicyAction, SessionEndReason,
    SessionEquipmentState,
};
use krida_core::timestamp;
use serde_json::json;
use time::Duration as TimeDuration;
use tracing::{info, warn};

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::store::{self, Actor, AuditTarget, CustomerSessionRecord};

/// Rows in the session detail's alert list.
pub const SESSION_ALERTS_LIMIT: i64 = 50;

/// One asset as the register held it at a boundary, with what the fleet saw.
pub struct EquipmentCheck {
    /// The registered asset.
    pub asset_id: AssetId,
    /// Its label at the moment of the check.
    pub label: String,
    /// `verified`, `missing` or `unverified`.
    pub state: SessionEquipmentState,
}

impl EquipmentCheck {
    /// The database code, which is also the wire code.
    fn code(&self) -> &'static str {
        self.state.code()
    }
}

/// Builds the equipment snapshot for one PC.
///
/// Only assets the register *assigned* to this PC are checked; in-stock and
/// retired units are somebody else's problem. Presence is decided by the serial
/// the agent derives (D-021): a unit the fleet sees on another machine is
/// missing here, and a unit with no serial cannot be located at all, which is
/// recorded as such rather than guessed either way.
///
/// # Errors
///
/// Propagates database failures.
pub async fn equipment_check(pool: &sqlx::PgPool, pc_id: PcId) -> ApiResult<Vec<EquipmentCheck>> {
    let assigned = store::assets_assigned_to_pc(pool, pc_id)
        .await
        .map_err(ApiError::Internal)?;

    let mut checks = Vec::with_capacity(assigned.len());
    for (asset_id, label, serial) in assigned {
        let state = match serial.as_deref() {
            None => SessionEquipmentState::Unverified,
            Some(serial) => {
                let seen = store::serial_seen_on(pool, serial)
                    .await
                    .map_err(ApiError::Internal)?;
                if seen == Some(pc_id) {
                    SessionEquipmentState::Verified
                } else {
                    SessionEquipmentState::Missing
                }
            }
        };
        checks.push(EquipmentCheck {
            asset_id,
            label,
            state,
        });
    }
    Ok(checks)
}

/// The tuple form the store writes.
fn rows(checks: &[EquipmentCheck]) -> Vec<(AssetId, String, &str)> {
    checks
        .iter()
        .map(|check| (check.asset_id, check.label.clone(), check.code()))
        .collect()
}

/// Raises one alert naming what the desk was short of.
///
/// Only `missing` equipment is alertable. An item without a serial is a gap in
/// the register, not evidence of a loss, and paging the owner for it would train
/// them to ignore the alert.
async fn raise_shortfall(
    state: &AppState,
    session: &CustomerSessionRecord,
    checks: &[EquipmentCheck],
    boundary: &str,
) -> ApiResult<()> {
    let missing: Vec<&str> = checks
        .iter()
        .filter(|check| check.state == SessionEquipmentState::Missing)
        .map(|check| check.label.as_str())
        .collect();
    if missing.is_empty() {
        return Ok(());
    }

    let kind = krida_core::alert::AlertKind::SessionEquipmentMissing;
    let Some(rule) = store::alert_rule(&state.db, kind.code())
        .await
        .map_err(ApiError::Internal)?
    else {
        return Ok(());
    };
    if !rule.enabled {
        return Ok(());
    }

    let detail = format!(
        "{} of the equipment registered to {} was not found at the {} of {}'s session: {}",
        missing.len(),
        session.pc_name,
        boundary,
        session.customer,
        missing.join(", ")
    );
    let dedupe = format!(
        "session-equipment:{}:{}",
        session.id,
        if boundary == "start" { "start" } else { "end" }
    );
    let severity = rule.severity_for(true);
    let created = store::create_session_alert(
        &state.db,
        session.pc_id,
        session.id,
        kind.code(),
        severity,
        &detail,
        &dedupe,
    )
    .await
    .map_err(ApiError::Internal)?;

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
                "pc_id": session.pc_id,
                "session_id": session.id,
                "missing": missing,
            }),
            None,
        )
        .await
        .map_err(ApiError::Internal)?;
        crate::live::announce_created(state, alert_id).await;
        info!(
            %alert_id,
            session_id = %session.id,
            pc_id = %session.pc_id,
            boundary,
            "session equipment alert raised"
        );
    }
    Ok(())
}

/// Starts a rental on one PC.
///
/// # Errors
///
/// Returns `not_found` for an unknown PC, `pc_revoked` for a machine an operator
/// revoked, `invalid_customer`/`invalid_duration` for a rejected field, and
/// `session_active` when the PC already has a live session.
pub async fn start(
    state: &AppState,
    user: &AuthUser,
    pc_id: PcId,
    customer_raw: &str,
    minutes: Option<i64>,
) -> ApiResult<CustomerSessionRecord> {
    let pc = store::get_pc(&state.db, pc_id)
        .await
        .map_err(ApiError::Internal)?
        .ok_or(ApiError::NotFound)?;
    if pc.revoked_at.is_some() {
        return Err(ApiError::conflict(
            "pc_revoked",
            "This PC was revoked. Enrol it again before renting it out.",
        ));
    }

    let customer = session::validate_customer(customer_raw)
        .map_err(|message| ApiError::invalid("invalid_customer", message))?;
    let planned_end_at = match minutes {
        None => None,
        Some(minutes) => {
            let minutes = session::validate_minutes(minutes)
                .map_err(|message| ApiError::invalid("invalid_duration", message))?;
            Some(timestamp::now() + TimeDuration::minutes(minutes))
        }
    };

    let checks = equipment_check(&state.db, pc_id).await?;
    let created = store::create_customer_session(
        &state.db,
        pc_id,
        &customer,
        planned_end_at,
        Some(user.id),
        &rows(&checks),
    )
    .await
    .map_err(ApiError::Internal)?;

    let Some(session) = created else {
        return Err(ApiError::conflict(
            "session_active",
            "A customer session is already running on this PC. End it first.",
        ));
    };

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "session.start",
        Some(AuditTarget {
            kind: "session",
            id: &session.id.to_string(),
        }),
        &json!({
            "pc_id": pc_id,
            "pc_name": pc.name,
            "customer": session.customer,
            "planned_end_at": session.planned_end_at.map(timestamp::format),
            "equipment": checks
                .iter()
                .map(|check| json!({ "label": check.label, "state": check.code() }))
                .collect::<Vec<_>>(),
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    info!(
        session_id = %session.id,
        pc_id = %pc_id,
        operator = %user.email,
        "customer session started"
    );

    raise_shortfall(state, &session, &checks, "start").await?;
    crate::live::announce_fleet(state, "sessions");
    Ok(session)
}

/// Extends a running session's booked time.
///
/// The extension is measured from whichever is later: the booked end, or now.
/// A session that is already overdue therefore gains exactly the minutes asked
/// for rather than paying back the overrun first.
///
/// # Errors
///
/// `not_found` for an unknown session, `session_ended` when it is already over,
/// `invalid_duration` for a rejected value.
pub async fn extend(
    state: &AppState,
    user: &AuthUser,
    id: CustomerSessionId,
    minutes: i64,
) -> ApiResult<CustomerSessionRecord> {
    let minutes = session::validate_minutes(minutes)
        .map_err(|message| ApiError::invalid("invalid_duration", message))?;
    let existing = load(state, id).await?;
    if existing.ended_at.is_some() {
        return Err(ApiError::conflict(
            "session_ended",
            "This session has already ended and cannot be extended.",
        ));
    }

    let now = timestamp::now();
    let base = existing.planned_end_at.unwrap_or(now).max(now);
    let planned_end_at = base + TimeDuration::minutes(minutes);

    let updated = store::set_session_planned_end(&state.db, id, planned_end_at)
        .await
        .map_err(ApiError::Internal)?
        .ok_or_else(|| {
            ApiError::conflict(
                "session_ended",
                "This session has already ended and cannot be extended.",
            )
        })?;

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "session.extend",
        Some(AuditTarget {
            kind: "session",
            id: &id.to_string(),
        }),
        &json!({
            "minutes": minutes,
            "previous_planned_end_at": existing.planned_end_at.map(timestamp::format),
            "planned_end_at": timestamp::format(planned_end_at),
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    info!(%id, minutes, operator = %user.email, "customer session extended");
    crate::live::announce_fleet(state, "sessions");
    Ok(updated)
}

/// Ends a running session and reconciles the desk's equipment.
///
/// # Errors
///
/// `not_found` for an unknown session, `session_ended` when it is already over,
/// `invalid_reason` for a code an operator may not use, and
/// `invalid_note` for an over-long note.
pub async fn end(
    state: &AppState,
    user: &AuthUser,
    id: CustomerSessionId,
    reason_code: &str,
    note: Option<&str>,
) -> ApiResult<CustomerSessionRecord> {
    let reason = SessionEndReason::from_code(reason_code.trim()).ok_or_else(|| {
        ApiError::invalid(
            "invalid_reason",
            "reason must be customer_left or operator_ended.",
        )
    })?;
    // `pc_offline` is the server's own conclusion; an operator who wants to close
    // a silent session says so explicitly and the reason stays honest.
    if reason == SessionEndReason::PcOffline {
        return Err(ApiError::invalid(
            "invalid_reason",
            "reason must be customer_left or operator_ended.",
        ));
    }

    let note = note.map(str::trim).filter(|text| !text.is_empty());
    if let Some(note) = note
        && note.chars().count() > 500
    {
        return Err(ApiError::invalid(
            "invalid_note",
            "A note may be at most 500 characters.",
        ));
    }

    let existing = load(state, id).await?;
    if existing.ended_at.is_some() {
        return Err(ApiError::conflict(
            "session_ended",
            "This session has already ended.",
        ));
    }

    let checks = equipment_check(&state.db, existing.pc_id).await?;
    let ended = store::end_customer_session(
        &state.db,
        id,
        reason.code(),
        note,
        Some(user.id),
        &rows(&checks),
    )
    .await
    .map_err(ApiError::Internal)?
    .ok_or_else(|| ApiError::conflict("session_ended", "This session has already ended."))?;

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "session.end",
        Some(AuditTarget {
            kind: "session",
            id: &id.to_string(),
        }),
        &json!({
            "pc_id": existing.pc_id,
            "customer": existing.customer,
            "reason": reason.code(),
            "note": note,
            "started_at": timestamp::format(existing.started_at),
            "duration_secs": ended
                .ended_at
                .map(|at| timestamp::elapsed_secs(at, ended.started_at))
                .unwrap_or_default(),
            "equipment": checks
                .iter()
                .map(|check| json!({ "label": check.label, "state": check.code() }))
                .collect::<Vec<_>>(),
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    info!(
        session_id = %id,
        reason = reason.code(),
        operator = %user.email,
        "customer session ended"
    );

    raise_shortfall(state, &ended, &checks, "end").await?;
    crate::live::announce_fleet(state, "sessions");
    Ok(ended)
}

/// Loads one session or reports it missing.
///
/// # Errors
///
/// `not_found` when the identifier is unknown.
pub async fn load(state: &AppState, id: CustomerSessionId) -> ApiResult<CustomerSessionRecord> {
    store::customer_session(&state.db, id)
        .await
        .map_err(ApiError::Internal)?
        .ok_or(ApiError::NotFound)
}

/// The notice the agent displays for a machine, if it is rented.
///
/// # Errors
///
/// Propagates database failures.
pub async fn notice(
    pool: &sqlx::PgPool,
    pc_id: PcId,
) -> ApiResult<Option<krida_core::protocol::SessionNotice>> {
    let Some(active) = store::active_session_for_pc(pool, pc_id)
        .await
        .map_err(ApiError::Internal)?
    else {
        return Ok(None);
    };

    let state = if active.warned_at.is_some() {
        krida_core::protocol::SessionNoticeState::Warning
    } else {
        krida_core::protocol::SessionNoticeState::Active
    };
    Ok(Some(krida_core::protocol::SessionNotice {
        state,
        customer: active.customer,
        started_at: active.started_at,
        ends_at: active.planned_end_at,
    }))
}

/// Rebuilds the domain session the policy evaluates.
fn as_domain(record: &CustomerSessionRecord) -> CustomerSession {
    CustomerSession {
        id: record.id,
        pc_id: record.pc_id,
        customer: record.customer.clone(),
        started_at: record.started_at,
        planned_end_at: record.planned_end_at,
        ended_at: record.ended_at,
        end_reason: record
            .end_reason
            .as_deref()
            .and_then(SessionEndReason::from_code),
        warned_at: record.warned_at,
        escalated_at: record.escalated_at,
    }
}

/// Applies the venue's disconnection policy to every running session.
///
/// The doctrine comes from [`krida_core::session::evaluate`], a pure function
/// the tests pin; this function is the part that talks to the database. Each
/// threshold fires at most once per session because the session row records that
/// it fired, and the comparison-and-set is a conditional `UPDATE` rather than a
/// read followed by a write, so two sweeps cannot both win.
///
/// Nothing is done to the PC. The alert is the whole action (D-010).
///
/// # Errors
///
/// Propagates database failures; the sweep logs them and retries next tick.
pub async fn reconcile_policy(state: &AppState) -> anyhow::Result<()> {
    let policy: DisconnectionPolicy = store::venue_policy(&state.db).await?;
    if !policy.enabled {
        return Ok(());
    }

    let now = timestamp::now();
    for (record, last_seen) in store::active_sessions_with_last_seen(&state.db).await? {
        let domain = as_domain(&record);
        let Some(action) = session::evaluate(now, policy, &domain, last_seen) else {
            continue;
        };

        let kind = match action {
            PolicyAction::Warn => krida_core::alert::AlertKind::SessionInterrupted,
            PolicyAction::Escalate => krida_core::alert::AlertKind::SessionDisconnected,
        };
        let Some(rule) = store::alert_rule(&state.db, kind.code()).await? else {
            continue;
        };
        if !rule.enabled {
            continue;
        }

        let claimed = match action {
            PolicyAction::Warn => store::mark_session_warned(&state.db, record.id, now).await?,
            PolicyAction::Escalate => {
                store::mark_session_escalated(&state.db, record.id, now).await?
            }
        };
        if !claimed {
            // Another sweep won the race, or an operator ended the session
            // between the read and the update. Either way this pass says nothing.
            continue;
        }

        let silence_secs = timestamp::elapsed_secs(
            now,
            last_seen
                .map(|seen| seen.max(record.started_at))
                .unwrap_or(record.started_at),
        );
        let detail = match action {
            PolicyAction::Warn => format!(
                "{} has stopped reporting for {silence_secs} s during {}'s session",
                record.pc_name, record.customer
            ),
            PolicyAction::Escalate => format!(
                "{} has been unreachable for {silence_secs} s; {}'s session is still open",
                record.pc_name, record.customer
            ),
        };
        let severity = rule.severity_for(true);
        let dedupe = format!("session:{}:{}", record.id, kind.code());
        let created = store::create_session_alert(
            &state.db,
            record.pc_id,
            record.id,
            kind.code(),
            severity,
            &detail,
            &dedupe,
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
                    "pc_id": record.pc_id,
                    "session_id": record.id,
                    "silence_secs": silence_secs,
                }),
                None,
            )
            .await?;
            crate::live::announce_created(state, alert_id).await;
            info!(
                %alert_id,
                session_id = %record.id,
                pc_id = %record.pc_id,
                kind = kind.code(),
                "disconnection policy raised an alert"
            );
        } else {
            warn!(
                session_id = %record.id,
                kind = kind.code(),
                "session alert already open for this cause"
            );
        }
    }
    Ok(())
}
