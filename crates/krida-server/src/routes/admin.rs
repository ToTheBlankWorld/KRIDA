//! Administration: overview, audit, enrolment tokens and operator accounts.

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{Duration, Utc};
use krida_core::ids::UserId;
use krida_core::rbac::{Permission, Role};
use serde::Deserialize;
use serde_json::json;
use tracing::info;
use uuid::Uuid;

use crate::auth::{AuthUser, generate_secret, hash_password};
use crate::error::{ApiError, ApiResult};
use crate::extract::JsonBody;
use crate::state::AppState;
use crate::store::{self, Actor, AuditTarget};

/// Default lifetime of an enrolment token, in hours.
pub const DEFAULT_TOKEN_HOURS: i64 = 24;
/// Maximum lifetime of an enrolment token, in hours.
pub const MAX_TOKEN_HOURS: i64 = 24 * 30;
/// Minimum operator password length.
pub const MIN_PASSWORD_LENGTH: usize = 12;
/// Maximum operator password length.
pub const MAX_PASSWORD_LENGTH: usize = 256;

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/overview", get(overview))
        .route("/audit", get(audit))
        .route("/enrollment-tokens", get(list_tokens).post(create_token))
        .route("/users", get(list_users).post(create_user))
        .route("/users/{id}/deactivate", post(deactivate_user))
}

async fn overview(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;
    let summary = store::overview(&state.db)
        .await
        .map_err(ApiError::Internal)?;
    Ok(Json(json!({
        "online": summary.online,
        "offline": summary.offline,
        "devices_present": summary.devices_present,
        "open_alerts": summary.open_alerts,
        "critical_alerts": summary.critical_alerts,
        "events_24h": summary.events_24h,
    })))
}

#[derive(Debug, Deserialize)]
struct AuditQuery {
    limit: Option<i64>,
}

async fn audit(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<AuditQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewAudit)?;
    let limit = query.limit.unwrap_or(100).clamp(1, 500);

    let rows = store::list_audit(&state.db, limit)
        .await
        .map_err(ApiError::Internal)?;

    let entries: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|entry| {
            json!({
                "id": entry.id,
                "actor_kind": entry.actor_kind,
                "actor_email": entry.actor_email,
                "action": entry.action,
                "target_type": entry.target_type,
                "target_id": entry.target_id,
                "metadata": entry.metadata,
                "created_at": entry.created_at,
            })
        })
        .collect();

    Ok(Json(json!({ "entries": entries })))
}

#[derive(Debug, Deserialize)]
struct CreateTokenBody {
    label: String,
    hours: Option<i64>,
}

async fn create_token(
    State(state): State<AppState>,
    user: AuthUser,
    JsonBody(body): JsonBody<CreateTokenBody>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;

    let label = body.label.trim();
    if label.is_empty() || label.chars().count() > 80 {
        return Err(ApiError::invalid(
            "invalid_label",
            "A label of 1 to 80 characters is required.",
        ));
    }

    let hours = body.hours.unwrap_or(DEFAULT_TOKEN_HOURS);
    if !(1..=MAX_TOKEN_HOURS).contains(&hours) {
        return Err(ApiError::invalid(
            "invalid_hours",
            "The token lifetime must be between 1 and 720 hours.",
        ));
    }

    let (token, digest) = generate_secret().map_err(ApiError::Internal)?;
    let expires_at = Utc::now() + Duration::hours(hours);

    let id = store::create_enrollment_token(&state.db, label, &digest, Some(user.id), expires_at)
        .await
        .map_err(ApiError::Internal)?;

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "enrollment_token.create",
        Some(AuditTarget {
            kind: "enrollment_token",
            id: &id.to_string(),
        }),
        &json!({ "label": label, "hours": hours }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    // The plaintext token is returned exactly once and never stored. Losing it
    // costs a new token, which is the correct trade.
    Ok(Json(json!({
        "id": id,
        "label": label,
        "token": token,
        "expires_at": expires_at,
    })))
}

async fn list_tokens(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;
    let rows = store::list_enrollment_tokens(&state.db)
        .await
        .map_err(ApiError::Internal)?;

    let tokens: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(id, label, expires_at, used_at, created_at)| {
            json!({
                "id": id,
                "label": label,
                "expires_at": expires_at,
                "used_at": used_at,
                "created_at": created_at,
                "state": if used_at.is_some() { "used" } else if expires_at < Utc::now() { "expired" } else { "pending" },
            })
        })
        .collect();

    Ok(Json(json!({ "tokens": tokens })))
}

#[derive(Debug, Deserialize)]
struct CreateUserBody {
    email: String,
    display_name: String,
    password: String,
    role: Role,
}

async fn create_user(
    State(state): State<AppState>,
    user: AuthUser,
    JsonBody(body): JsonBody<CreateUserBody>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageUsers)?;

    let email = body.email.trim().to_lowercase();
    if email.is_empty()
        || email.len() > 254
        || !email.contains('@')
        || email.starts_with('@')
        || email.ends_with('@')
    {
        return Err(ApiError::invalid(
            "invalid_email",
            "A valid email address is required.",
        ));
    }

    let display_name = body.display_name.trim();
    if display_name.is_empty() || display_name.chars().count() > 80 {
        return Err(ApiError::invalid(
            "invalid_display_name",
            "A display name of 1 to 80 characters is required.",
        ));
    }

    if body.password.len() < MIN_PASSWORD_LENGTH || body.password.len() > MAX_PASSWORD_LENGTH {
        return Err(ApiError::invalid(
            "weak_password",
            format!(
                "The password must be between {MIN_PASSWORD_LENGTH} and {MAX_PASSWORD_LENGTH} characters."
            ),
        ));
    }

    let hash = hash_password(&body.password).map_err(ApiError::Internal)?;
    let created = store::create_user(&state.db, &email, display_name, &hash, body.role).await;

    let id = match created {
        Ok(id) => id,
        Err(error) => {
            // A unique violation is a user-visible conflict, not a server fault.
            if error.to_string().contains("users_email_lower_key") {
                return Err(ApiError::conflict(
                    "email_taken",
                    "An account with that email already exists.",
                ));
            }
            return Err(ApiError::Internal(error));
        }
    };

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "user.create",
        Some(AuditTarget {
            kind: "user",
            id: &id.to_string(),
        }),
        &json!({ "email": email, "role": body.role }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    info!(%id, %email, role = body.role.code(), "operator created");

    Ok(Json(json!({ "id": id, "email": email, "role": body.role })))
}

async fn list_users(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageUsers)?;
    let rows = store::list_users(&state.db)
        .await
        .map_err(ApiError::Internal)?;

    let users: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "id": row.id,
                "email": row.email,
                "display_name": row.display_name,
                "role": row.role,
                "is_active": row.is_active,
                "created_at": row.created_at,
                "last_login_at": row.last_login_at,
            })
        })
        .collect();

    Ok(Json(json!({ "users": users })))
}

async fn deactivate_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageUsers)?;

    let target = UserId::from_uuid(id);
    if target == user.id {
        return Err(ApiError::conflict(
            "self_deactivation",
            "You cannot deactivate your own account.",
        ));
    }

    let changed = store::set_user_active(&state.db, target, false)
        .await
        .map_err(ApiError::Internal)?;
    if !changed {
        return Err(ApiError::NotFound);
    }

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "user.deactivate",
        Some(AuditTarget {
            kind: "user",
            id: &id.to_string(),
        }),
        &json!({}),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    Ok(Json(json!({ "status": "ok" })))
}
