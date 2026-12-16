//! Owner settings: the disconnection policy.
//!
//! Alert rules have their own endpoints (`/alert-rules`) because they already
//! existed and the dashboard links to them; this module is the venue-level
//! switchboard that sits beside them on the same screen.
//!
//! Reading is open to anyone who may see the fleet — knowing whether a venue
//! warns about disconnections is not secret. Writing needs `manage_settings`,
//! which only the owner holds, and every write names the previous values in the
//! audit trail so "who turned this off, and when" is answerable (D-010).

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use krida_core::rbac::Permission;
use krida_core::session::DisconnectionPolicy;
use krida_core::timestamp;
use serde::Deserialize;
use serde_json::json;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::extract::JsonBody;
use crate::state::AppState;
use crate::store::{self, Actor, AuditTarget};

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new().route("/settings/policy", get(get_policy).patch(update_policy))
}

fn policy_json(
    policy: DisconnectionPolicy,
    updated_at: Option<time::OffsetDateTime>,
) -> serde_json::Value {
    json!({
        "enabled": policy.enabled,
        "warning_after_secs": policy.warning_after_secs,
        "grace_secs": policy.grace_secs,
        "escalate_after_secs": policy.escalate_after_secs(),
        "warning_after_minutes": policy.warning_after_secs / 60,
        "grace_minutes": policy.grace_secs / 60,
        "updated_at": updated_at.map(timestamp::format),
    })
}

async fn get_policy(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;
    let policy = store::venue_policy(&state.db)
        .await
        .map_err(ApiError::Internal)?;
    let updated_at = store::policy_updated_at(&state.db)
        .await
        .map_err(ApiError::Internal)?;
    Ok(Json(policy_json(policy, updated_at)))
}

#[derive(Debug, Deserialize)]
struct PolicyUpdate {
    enabled: bool,
    warning_after_secs: i64,
    grace_secs: i64,
}

/// Replaces the policy.
///
/// Disabling it does not close or alter a running session: it stops the two
/// alerts. Nothing about a PC is restricted either way, which is the whole
/// point of D-010.
async fn update_policy(
    State(state): State<AppState>,
    user: AuthUser,
    JsonBody(body): JsonBody<PolicyUpdate>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageSettings)?;

    let policy = DisconnectionPolicy {
        enabled: body.enabled,
        warning_after_secs: body.warning_after_secs,
        grace_secs: body.grace_secs,
    }
    .validate()
    .map_err(|error| ApiError::invalid(error.code(), error.to_string()))?;

    let previous = store::venue_policy(&state.db)
        .await
        .map_err(ApiError::Internal)?;
    let saved = store::update_venue_policy(&state.db, policy, user.id)
        .await
        .map_err(ApiError::Internal)?;

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "settings.policy",
        Some(AuditTarget {
            kind: "settings",
            id: "disconnection_policy",
        }),
        &json!({
            "enabled": saved.enabled,
            "warning_after_secs": saved.warning_after_secs,
            "grace_secs": saved.grace_secs,
            "previous": {
                "enabled": previous.enabled,
                "warning_after_secs": previous.warning_after_secs,
                "grace_secs": previous.grace_secs,
            },
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    tracing::info!(
        enabled = saved.enabled,
        warning_after_secs = saved.warning_after_secs,
        grace_secs = saved.grace_secs,
        operator = %user.email,
        "disconnection policy changed"
    );
    crate::live::announce_fleet(&state, "settings");

    let updated_at = store::policy_updated_at(&state.db)
        .await
        .map_err(ApiError::Internal)?;
    Ok(Json(policy_json(saved, updated_at)))
}
