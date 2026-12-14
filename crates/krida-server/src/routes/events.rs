//! Event history.
//!
//! The agent's reports are evidence, so they are never rewritten or deleted; this
//! is the read side. Pagination is keyset on `(occurred_at, id)` rather than
//! `OFFSET`: a batch routinely carries several events in the same millisecond,
//! and a time-only cursor would skip or repeat them, while an offset would shift
//! every page whenever a new event arrived.

use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use krida_core::event::EventKind;
use krida_core::ids::{EventId, PcId};
use krida_core::rbac::Permission;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::store::{self, EventFilter};

/// Default page size.
pub const DEFAULT_LIMIT: i64 = 100;

/// Largest page a caller may ask for.
pub const MAX_LIMIT: i64 = 500;

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new().route("/events", get(list_events))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    pc_id: Option<Uuid>,
    kind: Option<String>,
    since: Option<String>,
    until: Option<String>,
    cursor: Option<String>,
    limit: Option<i64>,
}

async fn list_events(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;

    let kind = match &query.kind {
        Some(code) => match EventKind::from_code(code) {
            Some(kind) => Some(kind.code()),
            None => {
                return Err(ApiError::invalid(
                    "invalid_kind",
                    "Unknown event kind filter.",
                ));
            }
        },
        None => None,
    };

    let since = parse_time(query.since.as_deref(), "invalid_since")?;
    let until = parse_time(query.until.as_deref(), "invalid_until")?;
    if let (Some(since), Some(until)) = (since, until)
        && since > until
    {
        return Err(ApiError::invalid(
            "invalid_range",
            "since must not be later than until.",
        ));
    }

    let before = match query.cursor.as_deref() {
        Some(cursor) => Some(parse_cursor(cursor)?),
        None => None,
    };

    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::invalid(
            "invalid_limit",
            format!("limit must be between 1 and {MAX_LIMIT}."),
        ));
    }

    let rows = store::list_events(
        &state.db,
        EventFilter {
            pc_id: query.pc_id.map(PcId::from_uuid),
            kind,
            since,
            until,
            before,
            limit,
        },
    )
    .await
    .map_err(ApiError::Internal)?;

    // A full page may have more behind it; a short page cannot. Reporting the
    // cursor only when the page is full means the client stops asking instead of
    // polling forever for an empty page.
    let next_cursor = if i64::try_from(rows.len()).unwrap_or(0) == limit {
        rows.last()
            .map(|event| format!("{}|{}", event.occurred_at.to_rfc3339(), event.id))
    } else {
        None
    };

    let events: Vec<serde_json::Value> = rows
        .iter()
        .map(|event| {
            json!({
                "id": event.id,
                "pc_id": event.pc_id,
                "pc_name": event.pc_name,
                "device_id": event.device_id,
                "kind": event.kind,
                "occurred_at": event.occurred_at,
                "received_at": event.received_at,
                "payload": event.payload,
            })
        })
        .collect();

    Ok(Json(
        json!({ "events": events, "next_cursor": next_cursor }),
    ))
}

/// Parses an RFC 3339 timestamp supplied by a caller.
fn parse_time(raw: Option<&str>, code: &'static str) -> ApiResult<Option<DateTime<Utc>>> {
    match raw {
        None => Ok(None),
        Some(text) => DateTime::parse_from_rfc3339(text)
            .map(|at| Some(at.with_timezone(&Utc)))
            .map_err(|_| {
                ApiError::invalid(
                    code,
                    "Timestamps must be RFC 3339, for example 2026-01-01T00:00:00Z.",
                )
            }),
    }
}

/// Parses `<occurred_at>|<event id>` produced by a previous page.
fn parse_cursor(raw: &str) -> ApiResult<(DateTime<Utc>, EventId)> {
    let invalid = || {
        ApiError::invalid(
            "invalid_cursor",
            "The cursor is not one this server issued.",
        )
    };
    let (at, id) = raw.split_once('|').ok_or_else(invalid)?;
    let at = DateTime::parse_from_rfc3339(at)
        .map_err(|_| invalid())?
        .with_timezone(&Utc);
    let id: EventId = id.parse().map_err(|_| invalid())?;
    Ok((at, id))
}
