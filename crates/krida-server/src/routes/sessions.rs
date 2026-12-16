//! Customer session endpoints.
//!
//! Reads need `view_fleet` — a technician's job already includes seeing who is
//! sitting where. Mutations need `manage_sessions`, which the owner, managers
//! and technicians hold because the front desk starts and ends rentals all day.
//! A viewer may watch the board and may change nothing on it.
//!
//! There is no customer-facing route anywhere in this file. A session is a label
//! the front desk typed, not an account, so the "customer cannot end their own
//! session" property is structural rather than a check that could be forgotten
//! (D-050).

use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use krida_core::ids::{CustomerSessionId, PcId};
use krida_core::rbac::Permission;
use krida_core::session::{SessionEndReason, SessionEquipmentState};
use krida_core::timestamp;
use serde::Deserialize;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::extract::{JsonBody, QueryParams};
use crate::paging::{self, Paging};
use crate::sessions;
use crate::state::AppState;
use crate::store::{self, SessionFilter};

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sessions", get(list).post(start))
        .route("/sessions/{id}", get(detail))
        .route("/sessions/{id}/extend", post(extend))
        .route("/sessions/{id}/end", post(end))
}

/// Session list query parameters.
#[derive(Debug, Deserialize)]
struct ListQuery {
    /// `active` or `ended`.
    state: Option<String>,
    /// Restrict to one PC.
    pc_id: Option<Uuid>,
    /// Substring matched against the customer label.
    q: Option<String>,
    /// Page size.
    limit: Option<i64>,
    /// Rows to skip.
    offset: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    QueryParams(query): QueryParams<ListQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    let lifecycle = match query.state.as_deref().map(str::trim) {
        None | Some("") => None,
        Some("active") => Some("active"),
        Some("ended") => Some("ended"),
        Some(_) => {
            return Err(ApiError::invalid(
                "invalid_state",
                "state must be active or ended.",
            ));
        }
    };
    let page = Paging::parse(query.limit, query.offset)?;
    let filter = SessionFilter {
        state: lifecycle,
        pc_id: query.pc_id.map(PcId::from_uuid),
        customer: paging::optional(query.q.as_deref()),
        limit: page.limit,
        offset: page.offset,
    };

    let rows = store::list_customer_sessions(&state.db, &filter)
        .await
        .map_err(ApiError::Internal)?;
    let summary = store::customer_session_summary(&state.db, &filter)
        .await
        .map_err(ApiError::Internal)?;

    let sessions: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| session_json(row, timestamp::now()))
        .collect();
    Ok(Json(json!({
        "sessions": sessions,
        "total": summary.total,
        "active": summary.active,
        "average_secs": summary.average_secs,
        "limit": page.limit,
        "offset": page.offset,
    })))
}

async fn detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    let id = CustomerSessionId::from_uuid(id);
    let session = sessions::load(&state, id).await?;
    let equipment = store::session_equipment(&state.db, id)
        .await
        .map_err(ApiError::Internal)?;
    let alerts = store::alerts_for_session(&state.db, id, sessions::SESSION_ALERTS_LIMIT)
        .await
        .map_err(ApiError::Internal)?;

    let equipment: Vec<serde_json::Value> = equipment
        .iter()
        .map(|item| {
            json!({
                "asset_id": item.asset_id,
                "label": item.label,
                "state": item.state,
                "state_label": SessionEquipmentState::from_code(&item.state)
                    .map(SessionEquipmentState::label),
                "checked_at": timestamp::format(item.checked_at),
            })
        })
        .collect();

    let alerts: Vec<serde_json::Value> = alerts
        .iter()
        .map(|alert| {
            json!({
                "id": alert.id,
                "kind": alert.kind,
                "severity": alert.severity,
                "state": alert.state,
                "detail": alert.detail,
                "created_at": timestamp::format(alert.created_at),
            })
        })
        .collect();

    let mut body = session_json(&session, timestamp::now());
    let object = body
        .as_object_mut()
        .ok_or(ApiError::Internal(anyhow::anyhow!(
            "session_json must produce an object"
        )))?;
    object.insert("equipment".to_owned(), json!(equipment));
    object.insert("alerts".to_owned(), json!(alerts));
    Ok(Json(body))
}

/// What the front desk sent to open a rental.
#[derive(Debug, Deserialize)]
struct StartBody {
    pc_id: Uuid,
    customer: String,
    /// Booked length in minutes; omitted means open-ended.
    minutes: Option<i64>,
}

async fn start(
    State(state): State<AppState>,
    user: AuthUser,
    JsonBody(body): JsonBody<StartBody>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageSessions)?;
    let session = sessions::start(
        &state,
        &user,
        PcId::from_uuid(body.pc_id),
        &body.customer,
        body.minutes,
    )
    .await?;
    Ok(Json(session_json(&session, timestamp::now())))
}

#[derive(Debug, Deserialize)]
struct ExtendBody {
    minutes: i64,
}

async fn extend(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    JsonBody(body): JsonBody<ExtendBody>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageSessions)?;
    let session = sessions::extend(
        &state,
        &user,
        CustomerSessionId::from_uuid(id),
        body.minutes,
    )
    .await?;
    Ok(Json(session_json(&session, timestamp::now())))
}

#[derive(Debug, Deserialize)]
struct EndBody {
    reason: String,
    note: Option<String>,
}

async fn end(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    JsonBody(body): JsonBody<EndBody>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageSessions)?;
    let session = sessions::end(
        &state,
        &user,
        CustomerSessionId::from_uuid(id),
        &body.reason,
        body.note.as_deref(),
    )
    .await?;
    Ok(Json(session_json(&session, timestamp::now())))
}

/// Renders a session for the wire.
///
/// `duration_secs` and `overdue` are computed against `now` so the dashboard and
/// the duration report cannot disagree about how long a rental has run, and a
/// clock that steps backwards cannot produce a negative duration.
fn session_json(session: &store::CustomerSessionRecord, now: OffsetDateTime) -> serde_json::Value {
    let ended = session.ended_at;
    let duration_secs = timestamp::elapsed_secs(ended.unwrap_or(now), session.started_at);
    let overdue = ended.is_none() && session.planned_end_at.is_some_and(|planned| planned <= now);

    json!({
        "id": session.id,
        "pc_id": session.pc_id,
        "pc_name": session.pc_name,
        "customer": session.customer,
        "started_at": timestamp::format(session.started_at),
        "planned_end_at": session.planned_end_at.map(timestamp::format),
        "ended_at": ended.map(timestamp::format),
        "end_reason": session.end_reason,
        "end_reason_label": session
            .end_reason
            .as_deref()
            .and_then(SessionEndReason::from_code)
            .map(SessionEndReason::label),
        "end_note": session.end_note,
        "warned_at": session.warned_at.map(timestamp::format),
        "escalated_at": session.escalated_at.map(timestamp::format),
        "active": ended.is_none(),
        "overdue": overdue,
        "duration_secs": duration_secs,
    })
}
