//! Fleet and inventory views.

use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use krida_core::ids::PcId;
use krida_core::rbac::Permission;
use serde_json::json;
use tracing::info;
use uuid::Uuid;

use crate::auth::{AuthUser, generate_secret};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::store::{self, Actor, AuditTarget};

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/pcs", get(list_pcs))
        .route("/pcs/{id}", get(get_pc))
        .route("/pcs/{id}/revoke", post(revoke_pc))
}

async fn list_pcs(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    let rows = store::list_pcs_summary(&state.db)
        .await
        .map_err(ApiError::Internal)?;

    let pcs: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "id": row.pc.id,
                "name": row.pc.name,
                "os_version": row.pc.os_version,
                "agent_version": row.pc.agent_version,
                "location": row.pc.location,
                "status": row.pc.status,
                "last_seen_at": row.pc.last_seen_at,
                "enrolled_at": row.pc.enrolled_at,
                "revoked_at": row.pc.revoked_at,
                "devices_present": row.devices_present,
                "open_alerts": row.open_alerts,
            })
        })
        .collect();

    Ok(Json(json!({ "pcs": pcs })))
}

async fn get_pc(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;
    let pc_id = PcId::from_uuid(id);

    let pc = store::get_pc(&state.db, pc_id)
        .await
        .map_err(ApiError::Internal)?
        .ok_or(ApiError::NotFound)?;

    let devices = store::list_devices(&state.db, pc_id)
        .await
        .map_err(ApiError::Internal)?;
    let events = store::recent_events(&state.db, pc_id, 50)
        .await
        .map_err(ApiError::Internal)?;

    let devices: Vec<serde_json::Value> = devices
        .into_iter()
        .map(|device| {
            json!({
                "id": device.id,
                "stable_key": device.stable_key,
                "tier": device.tier,
                "category": device.category,
                "name": device.name,
                "vendor_id": device.vendor_id,
                "product_id": device.product_id,
                "port": device.port,
                "present": device.present,
                "first_seen": device.first_seen,
                "last_seen": device.last_seen,
            })
        })
        .collect();

    let events: Vec<serde_json::Value> = events
        .into_iter()
        .map(|event| {
            json!({
                "id": event.id,
                "kind": event.kind,
                "device_name": event.device_name,
                "occurred_at": event.occurred_at,
            })
        })
        .collect();

    Ok(Json(json!({
        "pc": {
            "id": pc.id,
            "name": pc.name,
            "os_version": pc.os_version,
            "agent_version": pc.agent_version,
            "location": pc.location,
            "status": pc.status,
            "last_seen_at": pc.last_seen_at,
            "enrolled_at": pc.enrolled_at,
            "revoked_at": pc.revoked_at,
        },
        "devices": devices,
        "events": events,
    })))
}

/// Revokes a PC's agent credential.
///
/// Operators need an answer to "this machine is not ours any more" that does not
/// involve editing the database. Revocation is immediate and irreversible for
/// that enrolment: the PC keeps its history, and an operator who reinstates it
/// mints a fresh enrolment token.
async fn revoke_pc(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;
    let pc_id = PcId::from_uuid(id);

    // The replacement digest is derived from a secret that is generated and
    // dropped. Storing it means even a query that forgets the revocation
    // filter cannot match the old credential.
    let (_, replacement) = generate_secret().map_err(ApiError::Internal)?;

    let revoked = store::revoke_pc(&state.db, pc_id, &replacement)
        .await
        .map_err(ApiError::Internal)?;

    if !revoked {
        // Distinguish "no such PC" from "already revoked". Both leave the
        // credential unusable, but an operator clicking revoke twice should be
        // told the PC is there and already revoked, not that it does not exist.
        let existing = store::get_pc(&state.db, pc_id)
            .await
            .map_err(ApiError::Internal)?;
        return Err(match existing {
            Some(pc) if pc.revoked_at.is_some() => ApiError::conflict(
                "already_revoked",
                "this PC's credential has already been revoked",
            ),
            _ => ApiError::NotFound,
        });
    }

    info!(%pc_id, operator = %user.email, "PC credential revoked");

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "pc.revoke",
        Some(AuditTarget {
            kind: "pc",
            id: &pc_id.to_string(),
        }),
        &json!({}),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    Ok(Json(json!({ "revoked": true })))
}
