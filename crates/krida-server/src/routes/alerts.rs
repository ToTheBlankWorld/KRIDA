//! Alert queue and its transitions.

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use krida_core::ids::AlertId;
use krida_core::rbac::Permission;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::store::{self, Actor, AuditTarget};

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/alerts", get(list_alerts))
        .route("/alerts/{id}/acknowledge", post(acknowledge))
        .route("/alerts/{id}/resolve", post(resolve))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    state: Option<String>,
}

async fn list_alerts(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    // An unrecognised filter is rejected rather than ignored: silently
    // returning everything would look like the filter worked.
    if let Some(raw) = &query.state {
        let allowed = ["open", "acknowledged", "resolved"];
        if !allowed.contains(&raw.as_str()) {
            return Err(ApiError::invalid(
                "invalid_state",
                "Unknown alert state filter.",
            ));
        }
    }

    let rows = store::list_alerts(&state.db, query.state.as_deref(), 200)
        .await
        .map_err(ApiError::Internal)?;

    let alerts: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|alert| {
            json!({
                "id": alert.id,
                "pc_id": alert.pc_id,
                "pc_name": alert.pc_name,
                "device_id": alert.device_id,
                "kind": alert.kind,
                "severity": alert.severity,
                "state": alert.state,
                "detail": alert.detail,
                "created_at": alert.created_at,
                "updated_at": alert.updated_at,
            })
        })
        .collect();

    Ok(Json(json!({ "alerts": alerts })))
}

async fn acknowledge(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    transition(state, user, id, "acknowledged").await
}

async fn resolve(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    transition(state, user, id, "resolved").await
}

async fn transition(
    state: AppState,
    user: AuthUser,
    id: Uuid,
    target_code: &'static str,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::AcknowledgeAlerts)?;

    let alert_id = AlertId::from_uuid(id);
    let changed = store::transition_alert(&state.db, alert_id, target_code, user.id)
        .await
        .map_err(ApiError::Internal)?;

    if !changed {
        return Err(ApiError::conflict(
            "no_transition",
            "The alert does not exist or is already in that state.",
        ));
    }

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        &format!("alert.{target_code}"),
        Some(AuditTarget {
            kind: "alert",
            id: &id.to_string(),
        }),
        &json!({ "target_state": target_code }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    Ok(Json(json!({ "status": "ok", "state": target_code })))
}
