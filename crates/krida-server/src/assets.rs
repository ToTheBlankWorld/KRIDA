//! Asset register policy.
//!
//! The rules that decide whether a peripheral may be registered, assigned,
//! unassigned, retired or restored live here; the SQL lives in [`crate::store`]
//! and the HTTP translation lives in [`crate::routes::assets`]. Deciding these in
//! a handler is how a validation gets duplicated by the next endpoint; deciding
//! them here means the endpoint and a future importer cannot disagree.
//!
//! Two decisions are worth stating because they are product choices, not
//! implementation details:
//!
//! 1. **A serial is the only identity the register can match.** A device whose
//!    strongest evidence is a port path changes its key when it is moved to
//!    another port, so registering it would produce an asset that reports
//!    "missing" the moment somebody tidies the cables. Devices without a serial
//!    are therefore not registrable from the fleet; an operator registers a
//!    labelled asset instead, and it is honestly reported as unobservable.
//! 2. **Retiring is not deleting.** A retired asset keeps its row, its label and
//!    its history, and can be restored. Venues sell and replace equipment, and an
//!    audit trail that forgets a retired keyboard is not an audit trail.

use std::collections::HashMap;

use krida_core::asset::{AssetObservation, AssetState, observe};
use krida_core::device::{DeviceCategory, normalise_serial};
use krida_core::ids::{AssetId, DeviceId, PcId};
use serde_json::json;
use sqlx::PgPool;
use tracing::info;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::inventory_csv::{self, ImportDraft};
use crate::store::{self, Actor, AssetRecord, AuditTarget, NewAsset};

/// Maximum label length, matching the database constraint.
pub const MAX_LABEL_CHARS: usize = 80;

/// Maximum serial length, matching the database constraint.
pub const MAX_SERIAL_CHARS: usize = 128;

/// Maximum note length, matching the database constraint.
pub const MAX_NOTES_CHARS: usize = 500;

/// What the operator asked to register.
///
/// Every field is optional because the same endpoint serves two flows: typing a
/// new asset in, and registering a peripheral the fleet is already reporting. In
/// the second flow the device supplies the label, category and serial, and the
/// operator supplies only what the report cannot know.
#[derive(Debug, Clone, Copy, Default)]
pub struct RegisterInput<'a> {
    /// Operator-facing label.
    pub label: Option<&'a str>,
    /// Category code.
    pub category: Option<&'a str>,
    /// Serial number as typed.
    pub serial: Option<&'a str>,
    /// Free-form note.
    pub notes: Option<&'a str>,
    /// PC to assign it to immediately.
    pub pc_id: Option<PcId>,
    /// Device the operator registered from, if any.
    pub device_id: Option<DeviceId>,
}

/// What the operator asked to change.
#[derive(Debug, Clone, Copy, Default)]
pub struct UpdateInput<'a> {
    /// New label.
    pub label: Option<&'a str>,
    /// New category.
    pub category: Option<&'a str>,
    /// New serial. An empty string clears it.
    pub serial: Option<&'a str>,
    /// New note. An empty string clears it.
    pub notes: Option<&'a str>,
}

/// Trims a required label and validates its length.
pub(crate) fn check_label(raw: &str) -> ApiResult<String> {
    let label = raw.trim();
    if label.is_empty() {
        return Err(ApiError::invalid(
            "label_required",
            "A peripheral needs a label, for example \"KB-04\".",
        ));
    }
    let length = label.chars().count();
    if length > MAX_LABEL_CHARS {
        return Err(ApiError::invalid(
            "label_too_long",
            format!("A label may be at most {MAX_LABEL_CHARS} characters."),
        ));
    }
    Ok(label.to_owned())
}

/// Validates a category code and returns its canonical form.
pub(crate) fn check_category(raw: &str) -> ApiResult<&'static str> {
    let code = raw.trim().to_ascii_lowercase();
    DeviceCategory::from_code(&code)
        .map(category_code)
        .ok_or_else(|| {
            ApiError::invalid(
                "invalid_category",
                "Unknown peripheral category. Use one of the categories the fleet reports.",
            )
        })
}

/// The wire code of a category.
///
/// `DeviceCategory` has no `code()` because the agent has never needed one; this
/// keeps the conversion in one place rather than scattering serde calls, and the
/// database `CHECK` lists exactly these twelve strings.
fn category_code(category: DeviceCategory) -> &'static str {
    match category {
        DeviceCategory::Mouse => "mouse",
        DeviceCategory::Keyboard => "keyboard",
        DeviceCategory::Headset => "headset",
        DeviceCategory::Controller => "controller",
        DeviceCategory::Webcam => "webcam",
        DeviceCategory::Storage => "storage",
        DeviceCategory::Printer => "printer",
        DeviceCategory::NetworkAdapter => "network_adapter",
        DeviceCategory::Audio => "audio",
        DeviceCategory::Hub => "hub",
        DeviceCategory::Receiver => "receiver",
        DeviceCategory::Other => "other",
    }
}

/// Normalises an optional serial, rejecting placeholder values.
///
/// A blank field means "no serial"; text that normalises to nothing means the
/// operator typed `N/A` or a string of zeroes, and pretending that is a serial
/// would make the register claim an identity it cannot match.
pub(crate) fn check_serial(raw: Option<&str>) -> ApiResult<Option<String>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let serial = normalise_serial(raw).ok_or_else(|| {
        ApiError::invalid(
            "invalid_serial",
            "That is not a serial number: blank, placeholder and repeated-character values cannot identify a unit.",
        )
    })?;
    if serial.chars().count() > MAX_SERIAL_CHARS {
        return Err(ApiError::invalid(
            "serial_too_long",
            format!("A serial may be at most {MAX_SERIAL_CHARS} characters."),
        ));
    }
    Ok(Some(serial))
}

/// Validates an optional note.
pub(crate) fn check_notes(raw: Option<&str>) -> ApiResult<Option<String>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let notes = raw.trim();
    if notes.is_empty() {
        return Ok(None);
    }
    if notes.chars().count() > MAX_NOTES_CHARS {
        return Err(ApiError::invalid(
            "notes_too_long",
            format!("A note may be at most {MAX_NOTES_CHARS} characters."),
        ));
    }
    Ok(Some(notes.to_owned()))
}

/// Compares an asset against the fleet.
///
/// The database returns the facts; the rule is [`krida_core::asset::observe`],
/// which is unit-tested without a database because it is the part that can be
/// wrong in a way that matters.
#[must_use]
pub fn observation(asset: &AssetRecord) -> AssetObservation {
    let state = AssetState::from_code(&asset.state).unwrap_or(AssetState::InStock);
    observe(
        state,
        asset.serial.as_deref(),
        asset.pc_id,
        asset.seen_pc_id,
    )
}

/// Registers a peripheral.
///
/// # Errors
///
/// Returns `400` for a malformed field, `404` for an unknown PC or device, and
/// `409` when the serial is already registered to a live asset.
pub async fn register(
    pool: &PgPool,
    user: &AuthUser,
    input: RegisterInput<'_>,
) -> ApiResult<AssetRecord> {
    let serial = check_serial(input.serial)?;
    let notes = check_notes(input.notes)?;

    if let Some(device_id) = input.device_id {
        let (owner, device) = store::get_device(pool, device_id)
            .await
            .map_err(ApiError::Internal)?
            .ok_or(ApiError::NotFound)?;

        // A port-derived identity is not a unit identity: the key changes when
        // the cable moves, so the asset could never be recognised again.
        let Some(stable_serial) = device.stable_key.strip_prefix("serial:") else {
            return Err(ApiError::invalid(
                "device_has_no_serial",
                "That peripheral has no serial number, so the register could not recognise it again. Register it with a label instead.",
            ));
        };
        if let Some(requested) = input.pc_id
            && requested != owner
        {
            return Err(ApiError::invalid(
                "device_not_on_pc",
                "That peripheral belongs to a different PC.",
            ));
        }
        if let Some(typed) = serial.as_deref()
            && !typed.eq_ignore_ascii_case(stable_serial)
        {
            return Err(ApiError::invalid(
                "serial_conflict",
                "That serial does not match the peripheral's reported serial number.",
            ));
        }

        let label = match input.label {
            Some(raw) => check_label(raw)?,
            None => check_label(&device.name)?,
        };
        // Only fill the category from the device when the operator did not choose
        // one: the classification is theirs to correct (limitation 10).
        let category = match input.category {
            Some(raw) => check_category(raw)?,
            None => category_code(
                DeviceCategory::from_code(&device.category).unwrap_or(DeviceCategory::Other),
            ),
        };

        return finish(
            pool,
            user,
            RegisterDraft {
                label,
                category,
                serial: Some(stable_serial.to_owned()),
                notes,
                pc_id: Some(owner),
                device_id: Some(device.id),
            },
        )
        .await;
    }

    let label = check_label(input.label.unwrap_or_default())?;
    let Some(category) = input.category else {
        return Err(ApiError::invalid(
            "category_required",
            "Choose a category for the peripheral.",
        ));
    };
    let category = check_category(category)?;

    finish(
        pool,
        user,
        RegisterDraft {
            label,
            category,
            serial,
            notes,
            pc_id: input.pc_id,
            device_id: None,
        },
    )
    .await
}

/// A validated registration, ready to be written.
struct RegisterDraft {
    label: String,
    category: &'static str,
    serial: Option<String>,
    notes: Option<String>,
    pc_id: Option<PcId>,
    device_id: Option<DeviceId>,
}

/// Writes a validated registration and records it.
///
/// Registration and initial assignment are one `INSERT`: a second statement would
/// leave a window in which an asset exists without the assignment the operator
/// asked for, and no way to roll it back that does not lose the registration.
async fn finish(pool: &PgPool, user: &AuthUser, draft: RegisterDraft) -> ApiResult<AssetRecord> {
    if let Some(pc_id) = draft.pc_id {
        store::get_pc(pool, pc_id)
            .await
            .map_err(ApiError::Internal)?
            .ok_or(ApiError::NotFound)?;
    }

    if let Some(serial) = draft.serial.as_deref()
        && store::serial_in_use(pool, serial, None)
            .await
            .map_err(ApiError::Internal)?
    {
        return Err(serial_taken());
    }

    let id = store::insert_asset(
        pool,
        &NewAsset {
            label: &draft.label,
            category: draft.category,
            serial: draft.serial.as_deref(),
            notes: draft.notes.as_deref(),
            pc_id: draft.pc_id,
            created_by: Some(user.id),
        },
    )
    .await
    .map_err(ApiError::Internal)?;

    let asset = load(pool, id).await?;
    info!(asset_id = %id, operator = %user.email, "peripheral registered");

    store::record_audit(
        pool,
        Actor::User(user.id),
        "asset.register",
        Some(AuditTarget {
            kind: "asset",
            id: &id.to_string(),
        }),
        &json!({
            "label": &asset.label,
            "category": &asset.category,
            "serial": &asset.serial,
            "pc_id": asset.pc_id,
            "device_id": draft.device_id,
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    Ok(asset)
}

fn serial_taken() -> ApiError {
    ApiError::conflict(
        "serial_taken",
        "A live peripheral is already registered with that serial.",
    )
}

/// Reads an asset or reports that it does not exist.
pub async fn load(pool: &PgPool, id: AssetId) -> ApiResult<AssetRecord> {
    store::get_asset(pool, id)
        .await
        .map_err(ApiError::Internal)?
        .ok_or(ApiError::NotFound)
}

/// Updates the operator-editable fields.
///
/// Omitted fields keep their value; an empty serial or note clears it.
pub async fn update(
    pool: &PgPool,
    user: &AuthUser,
    id: AssetId,
    input: UpdateInput<'_>,
) -> ApiResult<AssetRecord> {
    let existing = load(pool, id).await?;

    let label = match input.label {
        Some(raw) => check_label(raw)?,
        None => existing.label.clone(),
    };
    let category = match input.category {
        Some(raw) => check_category(raw)?,
        None => DeviceCategory::from_code(&existing.category)
            .map(category_code)
            .unwrap_or("other"),
    };
    let serial = match input.serial {
        Some(raw) => check_serial(Some(raw))?,
        None => existing.serial.clone(),
    };
    let notes = match input.notes {
        Some(raw) => check_notes(Some(raw))?,
        None => existing.notes.clone(),
    };

    if let Some(serial) = serial.as_deref()
        && store::serial_in_use(pool, serial, Some(id))
            .await
            .map_err(ApiError::Internal)?
    {
        return Err(serial_taken());
    }

    let updated = store::update_asset(
        pool,
        id,
        &label,
        category,
        serial.as_deref(),
        notes.as_deref(),
    )
    .await
    .map_err(ApiError::Internal)?;
    if !updated {
        return Err(ApiError::NotFound);
    }

    let asset = load(pool, id).await?;

    store::record_audit(
        pool,
        Actor::User(user.id),
        "asset.update",
        Some(AuditTarget {
            kind: "asset",
            id: &id.to_string(),
        }),
        &json!({
            "label": &asset.label,
            "category": &asset.category,
            "serial": &asset.serial,
            "previous_label": &existing.label,
            "previous_serial": &existing.serial,
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    Ok(asset)
}

/// Assigns an asset to a PC.
///
/// # Errors
///
/// `404` when the asset or the PC does not exist; `409` when the asset is
/// retired.
pub async fn assign(
    pool: &PgPool,
    user: &AuthUser,
    id: AssetId,
    pc_id: PcId,
) -> ApiResult<AssetRecord> {
    store::get_pc(pool, pc_id)
        .await
        .map_err(ApiError::Internal)?
        .ok_or(ApiError::NotFound)?;

    let outcome = store::assign_asset(pool, id, pc_id)
        .await
        .map_err(ApiError::Internal)?;

    let previous = match outcome {
        store::AssignOutcome::Assigned { previous } => previous,
        store::AssignOutcome::Missing => return Err(ApiError::NotFound),
        store::AssignOutcome::Retired => {
            return Err(ApiError::conflict(
                "asset_retired",
                "This peripheral is retired. Restore it before assigning it to a PC.",
            ));
        }
    };

    let asset = load(pool, id).await?;
    info!(asset_id = %id, pc_id = %pc_id, operator = %user.email, "peripheral assigned");

    store::record_audit(
        pool,
        Actor::User(user.id),
        "asset.assign",
        Some(AuditTarget {
            kind: "asset",
            id: &id.to_string(),
        }),
        &json!({
            "pc_id": pc_id,
            "previous_pc_id": previous,
            "label": &asset.label,
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    Ok(asset)
}

/// Returns an asset to stock.
pub async fn unassign(pool: &PgPool, user: &AuthUser, id: AssetId) -> ApiResult<AssetRecord> {
    let done = store::unassign_asset(pool, id)
        .await
        .map_err(ApiError::Internal)?;
    if !done {
        let existing = load(pool, id).await?;
        return Err(ApiError::conflict(
            "not_assigned",
            format!(
                "This peripheral is {} and is not assigned to a PC.",
                state_label(&existing.state)
            ),
        ));
    }

    let asset = load(pool, id).await?;
    store::record_audit(
        pool,
        Actor::User(user.id),
        "asset.unassign",
        Some(AuditTarget {
            kind: "asset",
            id: &id.to_string(),
        }),
        &json!({ "label": &asset.label }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;
    Ok(asset)
}

/// Retires an asset.
pub async fn retire(pool: &PgPool, user: &AuthUser, id: AssetId) -> ApiResult<AssetRecord> {
    let done = store::retire_asset(pool, id)
        .await
        .map_err(ApiError::Internal)?;
    if !done {
        let existing = load(pool, id).await?;
        return Err(match AssetState::from_code(&existing.state) {
            Some(AssetState::Assigned) => ApiError::conflict(
                "asset_assigned",
                "Unassign this peripheral first: a retired one cannot stay assigned to a PC.",
            ),
            Some(AssetState::Retired) => {
                ApiError::conflict("already_retired", "This peripheral is already retired.")
            }
            _ => ApiError::NotFound,
        });
    }

    let asset = load(pool, id).await?;
    store::record_audit(
        pool,
        Actor::User(user.id),
        "asset.retire",
        Some(AuditTarget {
            kind: "asset",
            id: &id.to_string(),
        }),
        &json!({ "label": &asset.label, "serial": &asset.serial }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;
    Ok(asset)
}

/// Restores a retired asset to stock.
pub async fn restore(pool: &PgPool, user: &AuthUser, id: AssetId) -> ApiResult<AssetRecord> {
    let done = store::restore_asset(pool, id)
        .await
        .map_err(ApiError::Internal)?;
    if !done {
        let existing = load(pool, id).await?;
        return Err(ApiError::conflict(
            "not_retired",
            format!(
                "This peripheral is {} and cannot be restored.",
                state_label(&existing.state)
            ),
        ));
    }

    let asset = load(pool, id).await?;
    store::record_audit(
        pool,
        Actor::User(user.id),
        "asset.restore",
        Some(AuditTarget {
            kind: "asset",
            id: &id.to_string(),
        }),
        &json!({ "label": &asset.label }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;
    Ok(asset)
}

/// What an import wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportSummary {
    /// Number of peripherals created.
    pub imported: usize,
    /// How many were assigned to a PC on creation.
    pub assigned: usize,
    /// How many carry a serial number.
    pub with_serial: usize,
}

/// A file-supplied value made safe for an error message.
///
/// Row errors quote the offending PC name or serial so the operator can find
/// it, but a cell can contain quotes, line breaks or a long hostile string.
/// Truncating and Debug-escaping keeps the message one bounded line.
fn display_value(raw: &str) -> String {
    let mut shown: String = raw.chars().take(80).collect();
    if raw.chars().count() > 80 {
        shown.push('…');
    }
    format!("{shown:?}")
}

fn serial_taken_violation(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<sqlx::Error>()
        .and_then(sqlx::Error::as_database_error)
        .is_some_and(|database| {
            database.code().as_deref() == Some("23505")
                && database.constraint() == Some("assets_serial_live_key")
        })
}

/// Imports validated rows atomically.
///
/// Every row is checked and inserted in one transaction; a single row that
/// names an unknown or ambiguous PC, collides with a live serial, or fails a
/// database constraint leaves the register exactly as it was. The audit entry
/// is written in the same transaction, so an import can never be applied
/// without a record of who ran it.
///
/// # Errors
///
/// Returns `400 invalid_import` with row-numbered problems for unknown or
/// ambiguous PC names and serials already held by a live asset. A concurrent
/// insert that wins the race on the live-serial unique index is reported as
/// `409 serial_taken` after the rollback.
pub async fn import(
    pool: &PgPool,
    user: &AuthUser,
    drafts: &[ImportDraft],
) -> ApiResult<ImportSummary> {
    let pcs = store::list_pcs(pool).await.map_err(ApiError::Internal)?;
    let mut by_name: HashMap<String, Vec<PcId>> = HashMap::new();
    for pc in &pcs {
        by_name
            .entry(pc.name.trim().to_lowercase())
            .or_default()
            .push(pc.id);
    }

    let mut problems = Vec::new();
    let mut resolved: Vec<Option<PcId>> = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let Some(name) = draft.pc_name.as_deref() else {
            resolved.push(None);
            continue;
        };
        match by_name.get(&name.to_lowercase()) {
            None => {
                problems.push(format!(
                    "row {}: no PC named {} exists.",
                    draft.row,
                    display_value(name)
                ));
                resolved.push(None);
            }
            Some(ids) if ids.len() > 1 => {
                problems.push(format!(
                    "row {}: PC name {} matches {} PCs; leave the pc column blank and assign after import.",
                    draft.row,
                    display_value(name),
                    ids.len()
                ));
                resolved.push(None);
            }
            Some(ids) => resolved.push(ids.first().copied()),
        }
    }
    if !problems.is_empty() {
        return Err(inventory_csv::invalid_rows(problems));
    }

    let mut tx = pool.begin().await.map_err(ApiError::from)?;
    for draft in drafts {
        let Some(serial) = draft.serial.as_deref() else {
            continue;
        };
        match store::serial_in_use_tx(&mut tx, serial, None).await {
            Ok(true) => problems.push(format!(
                "row {}: serial {} is already registered to a live peripheral.",
                draft.row,
                display_value(serial)
            )),
            Ok(false) => {}
            Err(error) => {
                tx.rollback().await.map_err(ApiError::from)?;
                return Err(ApiError::from(error));
            }
        }
    }
    if !problems.is_empty() {
        tx.rollback().await.map_err(ApiError::from)?;
        return Err(inventory_csv::invalid_rows(problems));
    }

    let mut summary = ImportSummary {
        imported: drafts.len(),
        assigned: 0,
        with_serial: 0,
    };
    for (draft, pc_id) in drafts.iter().zip(resolved) {
        if pc_id.is_some() {
            summary.assigned += 1;
        }
        if draft.serial.is_some() {
            summary.with_serial += 1;
        }
        let result = store::insert_asset_tx(
            &mut tx,
            &NewAsset {
                label: &draft.label,
                category: draft.category,
                serial: draft.serial.as_deref(),
                notes: draft.notes.as_deref(),
                pc_id,
                created_by: Some(user.id),
            },
        )
        .await;
        if let Err(error) = result {
            let rollback = tx.rollback().await;
            if serial_taken_violation(&error) {
                rollback.map_err(ApiError::from)?;
                return Err(serial_taken());
            }
            rollback.map_err(ApiError::from)?;
            return Err(ApiError::from(error));
        }
    }

    if let Err(error) = store::record_audit_tx(
        &mut tx,
        Actor::User(user.id),
        "assets.import",
        None,
        &json!({
            "imported": summary.imported,
            "assigned": summary.assigned,
            "with_serial": summary.with_serial,
        }),
        None,
    )
    .await
    {
        tx.rollback().await.map_err(ApiError::from)?;
        return Err(ApiError::from(error));
    }
    tx.commit().await.map_err(ApiError::from)?;

    info!(
        imported = summary.imported,
        assigned = summary.assigned,
        operator = %user.email,
        "peripherals imported"
    );
    Ok(summary)
}

/// A state code as an operator-facing word.
fn state_label(code: &str) -> &'static str {
    match AssetState::from_code(code) {
        Some(AssetState::InStock) => "in stock",
        Some(AssetState::Assigned) => "assigned",
        Some(AssetState::Retired) => "retired",
        None => "in an unknown state",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invalid_code(error: ApiError) -> &'static str {
        match error {
            ApiError::Invalid { code, .. } => code,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn labels_are_trimmed_and_bounded() {
        assert_eq!(check_label("  KB-04  ").expect("label"), "KB-04");
        assert_eq!(
            check_label(&"x".repeat(MAX_LABEL_CHARS)).expect("label"),
            "x".repeat(MAX_LABEL_CHARS)
        );
        assert_eq!(
            invalid_code(check_label(&"x".repeat(MAX_LABEL_CHARS + 1)).expect_err("too long")),
            "label_too_long"
        );
        assert_eq!(
            invalid_code(check_label("   ").expect_err("blank")),
            "label_required"
        );
    }

    #[test]
    fn categories_are_the_twelve_the_fleet_reports() {
        for category in [
            "mouse",
            "keyboard",
            "headset",
            "controller",
            "webcam",
            "storage",
            "printer",
            "network_adapter",
            "audio",
            "hub",
            "receiver",
            "other",
        ] {
            assert_eq!(check_category(category).expect(category), category);
            assert_eq!(
                check_category(&category.to_ascii_uppercase()).expect(category),
                category
            );
        }
        assert_eq!(
            invalid_code(check_category("teapot").expect_err("unknown")),
            "invalid_category"
        );
        assert_eq!(
            invalid_code(check_category("").expect_err("blank")),
            "invalid_category"
        );
    }

    #[test]
    fn serials_are_normalised_and_placeholders_refused() {
        assert_eq!(
            check_serial(Some(" kb 12 ")).expect("serial"),
            Some("KB12".to_owned())
        );
        assert_eq!(check_serial(Some("  ")).expect("blank"), None);
        assert_eq!(check_serial(None).expect("absent"), None);
        assert_eq!(
            invalid_code(check_serial(Some("N/A")).expect_err("placeholder")),
            "invalid_serial"
        );
        assert_eq!(
            invalid_code(check_serial(Some("0000000000")).expect_err("placeholder")),
            "invalid_serial"
        );
        assert_eq!(
            invalid_code(
                // Alternating characters, because a repeated one is rejected as a
                // placeholder before the length is ever measured.
                check_serial(Some(&"AB".repeat(MAX_SERIAL_CHARS + 1))).expect_err("too long")
            ),
            "serial_too_long"
        );
    }

    #[test]
    fn notes_are_optional_and_trimmed() {
        assert_eq!(
            check_notes(Some("  desk 4  ")).expect("notes"),
            Some("desk 4".to_owned())
        );
        assert_eq!(check_notes(Some("   ")).expect("blank"), None);
        assert_eq!(check_notes(None).expect("absent"), None);
        assert_eq!(
            invalid_code(
                check_notes(Some(&"n".repeat(MAX_NOTES_CHARS + 1))).expect_err("too long")
            ),
            "notes_too_long"
        );
    }

    #[test]
    fn every_category_maps_to_a_code_the_database_accepts() {
        // The migration's CHECK lists these strings; a category whose code is
        // missing from it would be a 500 on the first registration.
        let codes = [
            DeviceCategory::Mouse,
            DeviceCategory::Keyboard,
            DeviceCategory::Headset,
            DeviceCategory::Controller,
            DeviceCategory::Webcam,
            DeviceCategory::Storage,
            DeviceCategory::Printer,
            DeviceCategory::NetworkAdapter,
            DeviceCategory::Audio,
            DeviceCategory::Hub,
            DeviceCategory::Receiver,
            DeviceCategory::Other,
        ]
        .map(category_code);
        for code in codes {
            assert_eq!(
                DeviceCategory::from_code(code).map(category_code),
                Some(code)
            );
        }
    }
}
