//! Asset register endpoints.
//!
//! The register answers a question the fleet alone cannot: "is anything missing
//! from this venue?" An agent reports what it sees right now; the register says
//! what should be there. Comparing the two is what turns a list of peripherals
//! into an inventory.
//!
//! Reads need `view_fleet`, mutations need `manage_devices`. Nothing here raises
//! an alert: an observation is a fact for the operator, and the alert engine's
//! rules are configured separately with their own verification window. Producing
//! alerts from this screen would bypass both.

use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use krida_core::asset::AssetState;
use krida_core::device::DeviceCategory;
use krida_core::ids::{AssetId, PcId};
use krida_core::rbac::Permission;
use krida_core::timestamp;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::assets::{self, RegisterInput, UpdateInput};
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::extract::{CsvBody, JsonBody, QueryParams};
use crate::inventory_csv;
use crate::paging::{self, Paging};
use crate::routes::events::{self, csv_response, csv_row, push_truncation_marker};
use crate::state::AppState;
use crate::store::{self, Actor, AssetFilter, AssetSort};

/// Routes for this module.
///
/// Static paths (`/inventory/export`, `/inventory/import`, the template) are
/// registered alongside `/inventory/{id}`; axum resolves the static segment
/// first, and the route catalogue lists them before the parameterised entry so
/// `access_for` applies the same precedence.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/inventory", get(list_assets).post(register))
        .route("/inventory/export", get(export_assets))
        .route("/inventory/import-template", get(import_template))
        .route("/inventory/import", post(import_assets))
        .route("/inventory/{id}", get(get_asset).patch(update))
        .route("/inventory/{id}/assign", post(assign))
        .route("/inventory/{id}/unassign", post(unassign))
        .route("/inventory/{id}/retire", post(retire))
        .route("/inventory/{id}/restore", post(restore))
}

/// Inventory list query parameters.
#[derive(Debug, Deserialize)]
struct ListQuery {
    /// Substring matched against label and serial.
    q: Option<String>,
    /// Category code.
    category: Option<String>,
    /// Lifecycle state code.
    state: Option<String>,
    /// Restrict to one PC.
    pc_id: Option<Uuid>,
    /// Only the rows the register and the fleet disagree about.
    attention: Option<bool>,
    /// Sort column code.
    sort: Option<String>,
    /// `asc` or `desc`.
    dir: Option<String>,
    /// Page size.
    limit: Option<i64>,
    /// Rows to skip.
    offset: Option<i64>,
}

async fn list_assets(
    State(state): State<AppState>,
    user: AuthUser,
    QueryParams(query): QueryParams<ListQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    let page = Paging::parse(query.limit, query.offset)?;
    let parsed = InventoryQuery::parse(&query)?;
    let filter = parsed.filter(page.limit, page.offset);

    let total = store::count_assets(&state.db, &filter)
        .await
        .map_err(ApiError::Internal)?;
    let rows = store::list_assets(&state.db, &filter)
        .await
        .map_err(ApiError::Internal)?;

    let inventory: Vec<serde_json::Value> = rows.iter().map(asset_json).collect();
    Ok(Json(json!({
        "assets": inventory,
        "total": total,
        "limit": page.limit,
        "offset": page.offset,
        // Reported so the screen can say where an export will stop instead of
        // letting an operator believe a shortened file holds everything.
        "export_limit": events::MAX_EXPORT_ROWS,
    })))
}

/// The filter half of the list query, shared by the page and the export.
///
/// Parsing once is what keeps the screen and the CSV answering the same rows;
/// the export drops only `limit` and `offset`, the two parameters that describe
/// a page rather than a filter.
struct InventoryQuery {
    search: Option<String>,
    category: Option<String>,
    state: Option<String>,
    pc_id: Option<PcId>,
    attention: bool,
    sort: AssetSort,
    descending: bool,
}

impl InventoryQuery {
    fn parse(query: &ListQuery) -> ApiResult<Self> {
        let sort = match query.sort.as_deref().map(str::trim) {
            None | Some("") => AssetSort::Label,
            Some(code) => AssetSort::from_code(code).ok_or_else(|| {
                ApiError::invalid(
                    "invalid_sort",
                    "sort must be one of label, category, state, assigned, registered.",
                )
            })?,
        };
        let category = paging::optional(query.category.as_deref());
        if let Some(code) = category
            && DeviceCategory::from_code(code).is_none()
        {
            return Err(ApiError::invalid(
                "invalid_category",
                "Unknown peripheral category filter.",
            ));
        }
        let lifecycle = paging::optional(query.state.as_deref());
        if let Some(code) = lifecycle
            && AssetState::from_code(code).is_none()
        {
            return Err(ApiError::invalid(
                "invalid_state",
                "State must be in_stock, assigned or retired.",
            ));
        }
        Ok(Self {
            search: paging::optional(query.q.as_deref()).map(str::to_owned),
            category: category.map(str::to_owned),
            state: lifecycle.map(str::to_owned),
            pc_id: query.pc_id.map(PcId::from_uuid),
            attention: query.attention.unwrap_or(false),
            sort,
            descending: Paging::descending(query.dir.as_deref(), false)?,
        })
    }

    fn filter(&self, limit: i64, offset: i64) -> AssetFilter {
        AssetFilter {
            search: self.search.clone(),
            category: self.category.clone(),
            state: self.state.clone(),
            pc_id: self.pc_id,
            attention: self.attention,
            sort: self.sort,
            descending: self.descending,
            limit,
            offset,
        }
    }
}

async fn export_assets(
    State(state): State<AppState>,
    user: AuthUser,
    QueryParams(query): QueryParams<ListQuery>,
) -> ApiResult<Response> {
    user.require(Permission::ViewFleet)?;
    user.require(Permission::ExportData)?;

    let parsed = InventoryQuery::parse(&query)?;
    // Ask for one row past the cap so the file can say when it was cut rather
    // than guessing from a full page.
    let filter = parsed.filter(events::MAX_EXPORT_ROWS + 1, 0);
    let mut rows = store::list_assets(&state.db, &filter)
        .await
        .map_err(ApiError::Internal)?;
    let cap = usize::try_from(events::MAX_EXPORT_ROWS).unwrap_or(usize::MAX);
    let truncated = rows.len() > cap;
    rows.truncate(cap);

    let mut body = String::from("label,category,serial,notes,state,pc,observation,registered_at\n");
    for asset in &rows {
        body.push_str(&csv_row(&[
            asset.label.clone(),
            asset.category.clone(),
            asset.serial.clone().unwrap_or_default(),
            asset.notes.clone().unwrap_or_default(),
            asset.state.clone(),
            asset.pc_name.clone().unwrap_or_default(),
            assets::observation(asset).code().to_owned(),
            timestamp::format(asset.created_at),
        ]));
    }
    if truncated {
        push_truncation_marker(&mut body, 8, events::MAX_EXPORT_ROWS, "asset");
    }

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "assets.export",
        None,
        &json!({
            "rows": rows.len(),
            "truncated": truncated,
            "q": parsed.search.as_deref(),
            "category": parsed.category.as_deref(),
            "state": parsed.state.as_deref(),
            "pc_id": parsed.pc_id.map(|id| id.to_string()),
            "attention": parsed.attention,
            "sort": parsed.sort.code(),
            "dir": if parsed.descending { "desc" } else { "asc" },
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    let filename = format!(
        "krida-inventory-{}.csv",
        timestamp::filename_stamp(timestamp::now())
    );
    Ok(csv_response(&filename, body))
}

async fn import_template(user: AuthUser) -> ApiResult<Response> {
    user.require(Permission::ManageDevices)?;
    Ok(csv_response(
        "krida-inventory-import-template.csv",
        inventory_csv::IMPORT_TEMPLATE.to_owned(),
    ))
}

async fn import_assets(
    State(state): State<AppState>,
    user: AuthUser,
    CsvBody(body): CsvBody,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;
    let drafts = inventory_csv::parse_import(&body)?;
    let summary = assets::import(&state.db, &user, &drafts).await?;
    crate::live::announce_fleet(&state, "assets");
    Ok(Json(json!({
        "imported": summary.imported,
        "assigned": summary.assigned,
        "with_serial": summary.with_serial,
    })))
}

async fn get_asset(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;
    let asset = assets::load(&state.db, AssetId::from_uuid(id)).await?;
    Ok(Json(asset_json(&asset)))
}

/// What the operator sent to register a peripheral.
///
/// Every field is optional: a registration either describes a new unit or names
/// a device the fleet is already reporting and lets the report fill the rest.
#[derive(Debug, Deserialize)]
struct RegisterBody {
    label: Option<String>,
    category: Option<String>,
    serial: Option<String>,
    notes: Option<String>,
    pc_id: Option<Uuid>,
    device_id: Option<Uuid>,
}

async fn register(
    State(state): State<AppState>,
    user: AuthUser,
    JsonBody(body): JsonBody<RegisterBody>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;

    let asset = assets::register(
        &state.db,
        &user,
        RegisterInput {
            label: body.label.as_deref(),
            category: body.category.as_deref(),
            serial: body.serial.as_deref(),
            notes: body.notes.as_deref(),
            pc_id: body.pc_id.map(PcId::from_uuid),
            device_id: body.device_id.map(krida_core::ids::DeviceId::from_uuid),
        },
    )
    .await?;

    crate::live::announce_fleet(&state, "assets");
    Ok(Json(asset_json(&asset)))
}

/// What the operator changed.
///
/// An omitted field keeps its value; an empty `serial` or `notes` clears it. The
/// distinction is the difference between editing a label and wiping a serial.
#[derive(Debug, Deserialize)]
struct UpdateBody {
    label: Option<String>,
    category: Option<String>,
    serial: Option<String>,
    notes: Option<String>,
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    JsonBody(body): JsonBody<UpdateBody>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;

    if body.label.is_none()
        && body.category.is_none()
        && body.serial.is_none()
        && body.notes.is_none()
    {
        return Err(ApiError::invalid(
            "nothing_to_change",
            "Send at least one of label, category, serial or notes.",
        ));
    }

    let asset = assets::update(
        &state.db,
        &user,
        AssetId::from_uuid(id),
        UpdateInput {
            label: body.label.as_deref(),
            category: body.category.as_deref(),
            serial: body.serial.as_deref(),
            notes: body.notes.as_deref(),
        },
    )
    .await?;

    crate::live::announce_fleet(&state, "assets");
    Ok(Json(asset_json(&asset)))
}

#[derive(Debug, Deserialize)]
struct AssignBody {
    pc_id: Uuid,
}

async fn assign(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    JsonBody(body): JsonBody<AssignBody>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;
    let asset = assets::assign(
        &state.db,
        &user,
        AssetId::from_uuid(id),
        PcId::from_uuid(body.pc_id),
    )
    .await?;
    crate::live::announce_fleet(&state, "assets");
    Ok(Json(asset_json(&asset)))
}

async fn unassign(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;
    let asset = assets::unassign(&state.db, &user, AssetId::from_uuid(id)).await?;
    crate::live::announce_fleet(&state, "assets");
    Ok(Json(asset_json(&asset)))
}

async fn retire(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;
    let asset = assets::retire(&state.db, &user, AssetId::from_uuid(id)).await?;
    crate::live::announce_fleet(&state, "assets");
    Ok(Json(asset_json(&asset)))
}

async fn restore(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ManageDevices)?;
    let asset = assets::restore(&state.db, &user, AssetId::from_uuid(id)).await?;
    crate::live::announce_fleet(&state, "assets");
    Ok(Json(asset_json(&asset)))
}

/// Renders an asset for the wire.
///
/// `observation` is derived rather than stored, so it is always consistent with
/// the register and the fleet at the moment it is read.
fn asset_json(asset: &store::AssetRecord) -> serde_json::Value {
    let observation = assets::observation(asset);
    json!({
        "id": asset.id,
        "label": asset.label,
        "category": asset.category,
        "serial": asset.serial,
        "notes": asset.notes,
        "state": asset.state,
        "state_label": AssetState::from_code(&asset.state).map(AssetState::label),
        "observation": observation.code(),
        "needs_attention": observation.needs_attention(),
        "pc_id": asset.pc_id,
        "pc_name": asset.pc_name,
        "assigned_at": asset.assigned_at.map(timestamp::format),
        "seen_pc_id": asset.seen_pc_id,
        "seen_pc_name": asset.seen_pc_name,
        "seen_pc_count": asset.seen_pc_count,
        "created_at": timestamp::format(asset.created_at),
        "updated_at": timestamp::format(asset.updated_at),
        "retired_at": asset.retired_at.map(timestamp::format),
    })
}
