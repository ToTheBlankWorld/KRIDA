//! History reads: host health series and the audit trail.
//!
//! Two questions the dashboard asks that are older than "now": *what was this
//! machine doing* (a sampled series) and *who did what* (the audit trail). They
//! share this module because both are bounded reads over retained history, and
//! both must tell the operator how much history still exists — an empty chart
//! whose data was purged looks identical to a machine that never reported.

use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use krida_core::ids::PcId;
use krida_core::rbac::Permission;
use krida_core::timestamp;
use serde::Deserialize;
use serde_json::json;
use time::Duration as TimeDuration;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::paging::{Paging, optional};
use crate::state::AppState;
use crate::store::{self, Actor, AuditFilter};

/// Largest audit export a caller may request.
pub const MAX_EXPORT_ROWS: i64 = 20_000;

/// Ranges the health chart offers: code, seconds, bucket size in seconds.
///
/// An allow-list, not arithmetic from the caller. Each pair is chosen so the
/// series is at most 168 points: the browser never draws more, and the server
/// never aggregates a range a caller invented. `90d` is the default retention.
const HEALTH_RANGES: &[(&str, i64, i64)] = &[
    ("15m", 15 * 60, 60),
    ("1h", 60 * 60, 60),
    ("6h", 6 * 60 * 60, 5 * 60),
    ("24h", 24 * 60 * 60, 15 * 60),
    ("7d", 7 * 24 * 60 * 60, 60 * 60),
    ("30d", 30 * 24 * 60 * 60, 6 * 60 * 60),
    ("90d", 90 * 24 * 60 * 60, 24 * 60 * 60),
];

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/pcs/{id}/health", get(pc_health))
        .route("/audit", get(list_audit))
        .route("/audit/export", get(export_audit))
}

#[derive(Debug, Deserialize)]
struct HealthQuery {
    range: Option<String>,
}

async fn pc_health(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Query(query): Query<HealthQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;
    let pc_id = PcId::from_uuid(id);

    let code = query.range.as_deref().map(str::trim).unwrap_or("24h");
    let (code, span, step) = HEALTH_RANGES
        .iter()
        .copied()
        .find(|(name, _, _)| *name == code)
        .ok_or_else(|| {
            ApiError::invalid(
                "invalid_range",
                format!(
                    "range must be one of {}.",
                    HEALTH_RANGES
                        .iter()
                        .map(|(name, _, _)| *name)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        })?;

    store::get_pc(&state.db, pc_id)
        .await
        .map_err(ApiError::Internal)?
        .ok_or(ApiError::NotFound)?;

    let to = timestamp::now();
    let from = to - TimeDuration::seconds(span);
    let points = store::host_series(&state.db, pc_id, from, to, step)
        .await
        .map_err(ApiError::Internal)?;
    let (oldest, newest) = store::host_sample_range(&state.db, pc_id)
        .await
        .map_err(ApiError::Internal)?;

    let points: Vec<serde_json::Value> = points
        .into_iter()
        .map(|point| {
            json!({
                "at": timestamp::format(point.at),
                "samples": point.samples,
                "cpu_percent": point.cpu_percent,
                "memory_used_percent": point.memory_used_percent,
                "disk_free_percent": point.disk_free_percent,
            })
        })
        .collect();

    Ok(Json(json!({
        "range": code,
        "from": timestamp::format(from),
        "to": timestamp::format(to),
        "bucket_secs": step,
        "retention_days": state.config.health_retention_days,
        "oldest_sample_at": oldest.map(timestamp::format),
        "latest_sample_at": newest.map(timestamp::format),
        "points": points,
    })))
}

#[derive(Debug, Deserialize)]
struct AuditQuery {
    action: Option<String>,
    actor: Option<String>,
    target: Option<String>,
    q: Option<String>,
    since: Option<String>,
    until: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

impl AuditQuery {
    fn filter(&self, limit: i64, offset: i64) -> ApiResult<AuditFilter<'_>> {
        let since = super::events::parse_time(self.since.as_deref(), "invalid_since")?;
        let until = super::events::parse_time(self.until.as_deref(), "invalid_until")?;
        if let (Some(since), Some(until)) = (since, until)
            && since > until
        {
            return Err(ApiError::invalid(
                "invalid_range",
                "since must not be later than until.",
            ));
        }
        Ok(AuditFilter {
            action: optional(self.action.as_deref()),
            actor: optional(self.actor.as_deref()),
            target: optional(self.target.as_deref()),
            q: optional(self.q.as_deref()),
            since,
            until,
            limit,
            offset,
        })
    }
}

async fn list_audit(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<AuditQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewAudit)?;
    let page = Paging::parse(query.limit, query.offset)?;
    let filter = query.filter(page.limit, page.offset)?;

    let rows = store::list_audit(&state.db, filter)
        .await
        .map_err(ApiError::Internal)?;
    let total = store::count_audit(&state.db, filter)
        .await
        .map_err(ApiError::Internal)?;
    let (oldest, newest) = store::audit_range(&state.db)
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
                "created_at": timestamp::format(entry.created_at),
            })
        })
        .collect();

    Ok(Json(json!({
        "entries": entries,
        "total": total,
        "limit": page.limit,
        "offset": page.offset,
        // `null` days means the trail is not purged; it is evidence, and the
        // database refuses to update or delete a row (migration 0001).
        "retention": {
            "days": null,
            "oldest_created_at": oldest.map(timestamp::format),
            "newest_created_at": newest.map(timestamp::format),
        },
        // The cap travels with the page so the screen can warn before the
        // download rather than after the operator has filed an incomplete file.
        "export_limit": MAX_EXPORT_ROWS,
    })))
}

async fn export_audit(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<AuditQuery>,
) -> ApiResult<axum::response::Response> {
    user.require(Permission::ViewAudit)?;
    user.require(Permission::ExportData)?;

    let filter = query.filter(MAX_EXPORT_ROWS + 1, 0)?;
    let mut rows = store::list_audit(&state.db, filter)
        .await
        .map_err(ApiError::Internal)?;
    let cap = usize::try_from(MAX_EXPORT_ROWS).unwrap_or(usize::MAX);
    let truncated = rows.len() > cap;
    rows.truncate(cap);

    let mut body =
        String::from("created_at,actor_kind,actor_email,action,target_type,target_id,metadata\n");
    for entry in &rows {
        body.push_str(&super::events::csv_row(&[
            timestamp::format(entry.created_at),
            entry.actor_kind.clone(),
            entry.actor_email.clone().unwrap_or_default(),
            entry.action.clone(),
            entry.target_type.clone().unwrap_or_default(),
            entry.target_id.clone().unwrap_or_default(),
            entry.metadata.to_string(),
        ]));
    }
    if truncated {
        super::events::push_truncation_marker(&mut body, 7, MAX_EXPORT_ROWS, "audit entry");
    }

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "audit.export",
        None,
        &json!({
            "rows": rows.len(),
            "truncated": truncated,
            "action": filter.action,
            "actor": filter.actor,
            "target": filter.target,
            "q": filter.q,
            "since": filter.since.map(timestamp::format),
            "until": filter.until.map(timestamp::format),
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    let filename = format!(
        "krida-audit-{}.csv",
        timestamp::filename_stamp(timestamp::now())
    );
    Ok(super::events::csv_response(&filename, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_range_is_a_bounded_series() {
        for (code, span, step) in HEALTH_RANGES {
            assert!(span % step == 0, "{code} must divide into whole buckets");
            let points = span / step;
            assert!(
                points > 0 && points <= 168,
                "{code} returned {points} points"
            );
        }
    }

    #[test]
    fn the_ranges_are_ordered_from_shortest_to_longest() {
        let spans: Vec<i64> = HEALTH_RANGES.iter().map(|(_, span, _)| *span).collect();
        assert!(spans.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
