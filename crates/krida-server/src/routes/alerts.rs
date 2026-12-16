//! Alert queue, alert detail, lifecycle and rule configuration.
//!
//! The lifecycle is `open -> acknowledged -> resolved`, and every move requires
//! an operator and a reason. A reason is not decoration: six months later it is
//! the only thing that explains why a theft alert was closed, and it is stored
//! with the transition and repeated in the audit trail.
//!
//! Rules are read and written here as data. The engine never hard-codes a
//! severity, so the API is the supported way to change how loudly a venue's rules
//! fire (D-035).

use axum::extract::{Path, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use krida_core::alert::{AlertKind, AlertState, Severity};
use krida_core::ids::{AlertId, PcId};
use krida_core::rbac::Permission;
use krida_core::timestamp;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::extract::{JsonBody, QueryParams};
use crate::paging::{self, Paging};
use crate::state::AppState;
use crate::store::{self, Actor, AlertFilter, AuditTarget, TransitionOutcome};

/// Minimum length of an operator's reason, matching the database constraint.
pub const MIN_REASON: usize = 3;

/// Maximum length of an operator's reason, matching the database constraint.
pub const MAX_REASON: usize = 500;

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/alerts", get(list_alerts))
        .route("/alerts/{id}", get(alert_detail))
        .route("/alerts/{id}/acknowledge", post(acknowledge))
        .route("/alerts/{id}/resolve", post(resolve))
        .route("/alert-rules", get(list_rules))
        .route("/alert-rules/{kind}", patch(update_rule))
}

/// Alert queue query parameters.
///
/// Every filter is optional and combinable, because the questions an operator
/// actually asks are combinations: "critical, still open, on PC-07".
#[derive(Debug, Deserialize)]
struct ListQuery {
    /// Lifecycle state code.
    state: Option<String>,
    /// Severity code.
    severity: Option<String>,
    /// Alert kind code.
    kind: Option<String>,
    /// Restrict to one PC.
    pc_id: Option<Uuid>,
    /// Page size.
    limit: Option<i64>,
    /// Rows to skip.
    offset: Option<i64>,
}

async fn list_alerts(
    State(state): State<AppState>,
    user: AuthUser,
    QueryParams(query): QueryParams<ListQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    // An unrecognised filter is rejected rather than ignored: silently
    // returning everything would look like the filter worked.
    let state_code = paging::optional(query.state.as_deref());
    if let Some(raw) = state_code
        && AlertState::from_code(raw).is_none()
    {
        return Err(ApiError::invalid(
            "invalid_state",
            "Unknown alert state filter.",
        ));
    }
    let severity = paging::optional(query.severity.as_deref());
    if let Some(raw) = severity
        && Severity::from_code(raw).is_none()
    {
        return Err(ApiError::invalid(
            "invalid_severity",
            "Severity must be info, warning or critical.",
        ));
    }
    let kind = paging::optional(query.kind.as_deref());
    if let Some(raw) = kind
        && AlertKind::from_code(raw).is_none()
    {
        return Err(ApiError::invalid(
            "invalid_kind",
            "Unknown alert kind filter.",
        ));
    }
    let page = Paging::parse(query.limit, query.offset)?;

    let filter = AlertFilter {
        state: state_code,
        severity,
        kind,
        pc_id: query.pc_id.map(PcId::from_uuid),
        limit: page.limit,
        offset: page.offset,
    };

    // The total is counted separately so the dashboard can say "12 of 31"
    // without paging through the rest to find out.
    let total = store::count_alerts(&state.db, &filter)
        .await
        .map_err(ApiError::Internal)?;
    let rows = store::list_alerts(&state.db, &filter)
        .await
        .map_err(ApiError::Internal)?;

    let alerts: Vec<serde_json::Value> = rows.iter().map(alert_json).collect();
    Ok(Json(json!({
        "alerts": alerts,
        "total": total,
        "limit": page.limit,
        "offset": page.offset,
    })))
}

/// One alert with the history that explains it.
///
/// The chain the roadmap asks for is returned in one response: the alert, the
/// event that justified it (with the agent's original payload), and every
/// transition with its actor and reason. A dashboard does not have to guess
/// which request to make next.
async fn alert_detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    let alert_id = AlertId::from_uuid(id);
    let alert = store::get_alert(&state.db, alert_id)
        .await
        .map_err(ApiError::Internal)?
        .ok_or(ApiError::NotFound)?;

    let transitions = store::alert_transitions(&state.db, alert_id)
        .await
        .map_err(ApiError::Internal)?;

    let evidence = match alert.event_id {
        Some(event_id) => store::event_by_id(&state.db, event_id)
            .await
            .map_err(ApiError::Internal)?,
        None => None,
    };

    let transitions: Vec<serde_json::Value> = transitions
        .iter()
        .map(|entry| {
            json!({
                "from": entry.from_state,
                "to": entry.to_state,
                "actor_kind": entry.actor_kind,
                "actor_name": entry.actor_name,
                "reason": entry.reason,
                "created_at": timestamp::format(entry.created_at),
            })
        })
        .collect();

    Ok(Json(json!({
        "alert": alert_json(&alert),
        "transitions": transitions,
        "evidence": evidence.map(|event| json!({
            "id": event.id,
            "kind": event.kind,
            "occurred_at": timestamp::format(event.occurred_at),
            "payload": event.payload,
        })),
    })))
}

/// Renders an alert row for the wire.
fn alert_json(alert: &store::AlertRecord) -> serde_json::Value {
    json!({
        "id": alert.id,
        "pc_id": alert.pc_id,
        "pc_name": alert.pc_name,
        "device_id": alert.device_id,
        "kind": alert.kind,
        "title": AlertKind::from_code(&alert.kind).map(AlertKind::title),
        "severity": alert.severity,
        "state": alert.state,
        "detail": alert.detail,
        "event_id": alert.event_id,
        "created_at": timestamp::format(alert.created_at),
        "updated_at": timestamp::format(alert.updated_at),
    })
}

#[derive(Debug, Deserialize)]
struct TransitionBody {
    /// Why the operator is making the change.
    reason: String,
}

async fn acknowledge(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    JsonBody(body): JsonBody<TransitionBody>,
) -> ApiResult<Json<serde_json::Value>> {
    transition(state, user, id, AlertState::Acknowledged, body).await
}

async fn resolve(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    JsonBody(body): JsonBody<TransitionBody>,
) -> ApiResult<Json<serde_json::Value>> {
    transition(state, user, id, AlertState::Resolved, body).await
}

async fn transition(
    state: AppState,
    user: AuthUser,
    id: Uuid,
    next: AlertState,
    body: TransitionBody,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::AcknowledgeAlerts)?;

    let reason = body.reason.trim();
    if reason.chars().count() < MIN_REASON {
        return Err(ApiError::invalid(
            "reason_required",
            "A reason of at least three characters is required.",
        ));
    }
    if reason.chars().count() > MAX_REASON {
        return Err(ApiError::invalid(
            "reason_too_long",
            format!("A reason may be at most {MAX_REASON} characters."),
        ));
    }

    let alert_id = AlertId::from_uuid(id);
    let outcome = store::transition_alert_with_reason(
        &state.db,
        alert_id,
        next,
        "user",
        Some(user.id),
        reason,
    )
    .await
    .map_err(ApiError::Internal)?;

    let from = match outcome {
        TransitionOutcome::Applied { from } => from,
        TransitionOutcome::Missing => return Err(ApiError::NotFound),
        TransitionOutcome::Illegal { from } => {
            return Err(ApiError::conflict(
                "invalid_transition",
                format!(
                    "An alert in state '{}' cannot be moved to '{}'.",
                    from.code(),
                    next.code()
                ),
            ));
        }
    };

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        &format!("alert.{}", next.code()),
        Some(AuditTarget {
            kind: "alert",
            id: &id.to_string(),
        }),
        &json!({ "from": from.code(), "to": next.code(), "reason": reason }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    crate::live::announce_updated(&state, alert_id).await;

    Ok(Json(json!({
        "status": "ok",
        "state": next.code(),
        "from": from.code(),
    })))
}

async fn list_rules(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    let rules = store::list_alert_rules(&state.db)
        .await
        .map_err(ApiError::Internal)?;

    let rules: Vec<serde_json::Value> = rules.iter().map(rule_json).collect();
    Ok(Json(json!({ "rules": rules })))
}

#[derive(Debug, Deserialize)]
struct RuleUpdate {
    severity: Option<String>,
    session_severity: Option<String>,
    verification_secs: Option<i32>,
    cooldown_secs: Option<i32>,
    enabled: Option<bool>,
}

async fn update_rule(
    State(state): State<AppState>,
    user: AuthUser,
    Path(kind): Path<String>,
    JsonBody(body): JsonBody<RuleUpdate>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageSettings)?;

    if AlertKind::from_code(&kind).is_none() {
        return Err(ApiError::NotFound);
    }
    if body.severity.is_none()
        && body.session_severity.is_none()
        && body.verification_secs.is_none()
        && body.cooldown_secs.is_none()
        && body.enabled.is_none()
    {
        return Err(ApiError::invalid(
            "nothing_to_change",
            "Send at least one of severity, session_severity, verification_secs, cooldown_secs or enabled.",
        ));
    }
    for code in [&body.severity, &body.session_severity]
        .into_iter()
        .flatten()
    {
        if Severity::from_code(code).is_none() {
            return Err(ApiError::invalid(
                "invalid_severity",
                "Severity must be info, warning or critical.",
            ));
        }
    }
    // The bounds mirror the CHECK constraints in migration 0004. Rejecting here
    // gives the operator a message instead of a constraint violation.
    if body
        .verification_secs
        .is_some_and(|secs| !(0..=3600).contains(&secs))
    {
        return Err(ApiError::invalid(
            "invalid_verification",
            "verification_secs must be between 0 and 3600.",
        ));
    }
    if body
        .cooldown_secs
        .is_some_and(|secs| !(0..=86_400).contains(&secs))
    {
        return Err(ApiError::invalid(
            "invalid_cooldown",
            "cooldown_secs must be between 0 and 86400.",
        ));
    }

    let updated = store::update_alert_rule(
        &state.db,
        &kind,
        store::AlertRuleUpdate {
            severity: body.severity.as_deref(),
            session_severity: body.session_severity.as_deref(),
            verification_secs: body.verification_secs,
            cooldown_secs: body.cooldown_secs,
            enabled: body.enabled,
            actor: Some(user.id),
        },
    )
    .await
    .map_err(ApiError::Internal)?
    .ok_or(ApiError::NotFound)?;

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "alert_rule.updated",
        Some(AuditTarget {
            kind: "alert_rule",
            id: &kind,
        }),
        &json!({
            "severity": updated.severity,
            "session_severity": updated.session_severity,
            "verification_secs": updated.verification_secs,
            "cooldown_secs": updated.cooldown_secs,
            "enabled": updated.enabled,
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    Ok(Json(rule_json(&updated)))
}

/// Renders a rule for the wire, with the built-in defaults beside the values in
/// force so an operator can see what they changed.
fn rule_json(rule: &store::AlertRuleRecord) -> serde_json::Value {
    json!({
        "kind": rule.kind,
        "title": AlertKind::from_code(&rule.kind).map(AlertKind::title),
        "severity": rule.severity,
        "session_severity": rule.session_severity,
        "default_severity": AlertKind::from_code(&rule.kind).map(|kind| kind.default_severity().code()),
        "default_session_severity": AlertKind::from_code(&rule.kind).map(|kind| kind.default_session_severity().code()),
        "verification_secs": rule.verification_secs,
        "cooldown_secs": rule.cooldown_secs,
        "enabled": rule.enabled,
        "updated_at": timestamp::format(rule.updated_at),
    })
}
