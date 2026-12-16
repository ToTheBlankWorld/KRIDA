//! Fleet views.
//!
//! The fleet list is the screen an operator leaves open all day, so it is built
//! to be asked questions rather than scrolled: search, status filter, a chosen
//! sort and a page. The inventory routes live beside it in [`crate::routes::assets`]
//! because they answer questions about the same machines.

use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use krida_core::ids::PcId;
use krida_core::rbac::Permission;
use krida_core::timestamp;
use serde::Deserialize;
use serde_json::json;
use tracing::info;
use uuid::Uuid;

use crate::auth::{AuthUser, generate_secret};
use crate::error::{ApiError, ApiResult};
use crate::extract::QueryParams;
use crate::paging::{self, Paging};
use crate::state::AppState;
use crate::store::{self, Actor, AuditTarget, PcFilter, PcSort};

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/pcs", get(list_pcs))
        .route("/pcs/{id}", get(get_pc))
        .route("/pcs/{id}/revoke", post(revoke_pc))
}

/// Fleet list query parameters.
#[derive(Debug, Deserialize)]
struct FleetQuery {
    /// Substring matched against name and location.
    q: Option<String>,
    /// `online`, `offline` or `revoked`.
    status: Option<String>,
    /// Sort column code.
    sort: Option<String>,
    /// `asc` or `desc`.
    dir: Option<String>,
    /// Page size.
    limit: Option<i64>,
    /// Rows to skip.
    offset: Option<i64>,
}

async fn list_pcs(
    State(state): State<AppState>,
    user: AuthUser,
    QueryParams(query): QueryParams<FleetQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    let page = Paging::parse(query.limit, query.offset)?;
    let sort = match query.sort.as_deref().map(str::trim) {
        None | Some("") => PcSort::Name,
        Some(code) => PcSort::from_code(code).ok_or_else(|| {
            ApiError::invalid(
                "invalid_sort",
                "sort must be one of name, status, last_seen, devices, alerts, enrolled.",
            )
        })?,
    };
    let status = paging::optional(query.status.as_deref());
    if let Some(status) = status
        && !matches!(status, "online" | "offline" | "revoked")
    {
        return Err(ApiError::invalid(
            "invalid_status",
            "status must be online, offline or revoked.",
        ));
    }
    let filter = PcFilter {
        search: paging::optional(query.q.as_deref()).map(str::to_owned),
        status: status.map(str::to_owned),
        sort,
        descending: Paging::descending(query.dir.as_deref(), false)?,
        limit: page.limit,
        offset: page.offset,
    };

    let total = store::count_pcs(&state.db, &filter)
        .await
        .map_err(ApiError::Internal)?;
    let rows = store::list_pcs_page(&state.db, &filter)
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
                "last_seen_at": row.pc.last_seen_at.map(timestamp::format),
                "enrolled_at": timestamp::format(row.pc.enrolled_at),
                "revoked_at": row.pc.revoked_at.map(timestamp::format),
                "devices_present": row.devices_present,
                "open_alerts": row.open_alerts,
            })
        })
        .collect();

    Ok(Json(json!({
        "pcs": pcs,
        "total": total,
        "limit": page.limit,
        "offset": page.offset,
    })))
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
    let assets = store::list_assets_for_pc(&state.db, pc_id)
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
                "first_seen": timestamp::format(device.first_seen),
                "last_seen": timestamp::format(device.last_seen),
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
                "occurred_at": timestamp::format(event.occurred_at),
            })
        })
        .collect();

    // The register, as it applies to this machine: what the venue expects to be
    // plugged in here, and whether the fleet agrees.
    let assets: Vec<serde_json::Value> = assets
        .iter()
        .map(|asset| {
            json!({
                "id": asset.id,
                "label": asset.label,
                "category": asset.category,
                "serial": asset.serial,
                "state": asset.state,
                "observation": crate::assets::observation(asset).code(),
                "assigned_at": asset.assigned_at.map(timestamp::format),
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
            "last_seen_at": pc.last_seen_at.map(timestamp::format),
            "enrolled_at": timestamp::format(pc.enrolled_at),
            "revoked_at": pc.revoked_at.map(timestamp::format),
        },
        "devices": devices,
        "assets": assets,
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

    crate::live::announce_fleet(&state, "pcs");

    Ok(Json(json!({ "revoked": true })))
}
