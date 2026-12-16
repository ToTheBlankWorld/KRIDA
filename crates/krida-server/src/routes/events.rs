//! Event history.
//!
//! The agent's reports are evidence, so they are never rewritten or deleted; this
//! is the read side. Pagination is keyset on `(occurred_at, id)` rather than
//! `OFFSET`: a batch routinely carries several events in the same millisecond,
//! and a time-only cursor would skip or repeat them, while an offset would shift
//! every page whenever a new event arrived.

use axum::extract::{Query, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use krida_core::event::EventKind;
use krida_core::ids::{EventId, PcId};
use krida_core::rbac::Permission;
use krida_core::timestamp;
use serde::Deserialize;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::paging::optional;
use crate::state::AppState;
use crate::store::{self, Actor, EventFilter};

/// Default page size.
pub const DEFAULT_LIMIT: i64 = 100;

/// Largest page a caller may ask for.
pub const MAX_LIMIT: i64 = 500;

/// Largest export a caller may ask for.
///
/// An export is a file an operator opens, not a backup. Twenty thousand rows is
/// a few megabytes of CSV; beyond that the answer is a narrower filter, and
/// letting the ceiling float would turn one request into an out-of-memory risk.
pub const MAX_EXPORT_ROWS: i64 = 20_000;

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/events", get(list_events))
        .route("/events/export", get(export_events))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    pc_id: Option<Uuid>,
    kind: Option<String>,
    since: Option<String>,
    until: Option<String>,
    q: Option<String>,
    cursor: Option<String>,
    limit: Option<i64>,
}

/// A validated event query, shared by the page and the export.
///
/// The export must answer with the same rows the screen shows (`stage 09`
/// functional test); parsing once is what makes that true rather than a promise
/// that two copies of the filters stay in step.
struct ParsedQuery {
    pc_id: Option<PcId>,
    kind: Option<String>,
    since: Option<OffsetDateTime>,
    until: Option<OffsetDateTime>,
    q: Option<String>,
    before: Option<(OffsetDateTime, EventId)>,
    limit: i64,
}

impl ParsedQuery {
    fn parse(query: &ListQuery) -> ApiResult<Self> {
        let kind = match query.kind.as_deref().map(str::trim) {
            Some("") | None => None,
            Some(code) => match EventKind::from_code(code) {
                Some(kind) => Some(kind.code().to_owned()),
                None => {
                    return Err(ApiError::invalid(
                        "invalid_kind",
                        "Unknown event kind filter.",
                    ));
                }
            },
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

        Ok(Self {
            pc_id: query.pc_id.map(PcId::from_uuid),
            kind,
            since,
            until,
            q: optional(query.q.as_deref()).map(str::to_owned),
            before,
            limit,
        })
    }

    fn filter(&self) -> EventFilter<'_> {
        EventFilter {
            pc_id: self.pc_id,
            kind: self.kind.as_deref(),
            since: self.since,
            until: self.until,
            q: self.q.as_deref(),
            before: self.before,
            limit: self.limit,
        }
    }
}

async fn list_events(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    user.require(Permission::ViewFleet)?;
    let parsed = ParsedQuery::parse(&query)?;

    let rows = store::list_events(&state.db, parsed.filter())
        .await
        .map_err(ApiError::Internal)?;

    // A full page may have more behind it; a short page cannot. Reporting the
    // cursor only when the page is full means the client stops asking instead of
    // polling forever for an empty page.
    let next_cursor = if i64::try_from(rows.len()).unwrap_or(0) == parsed.limit {
        rows.last()
            .map(|event| format!("{}|{}", timestamp::format(event.occurred_at), event.id))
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
                "occurred_at": timestamp::format(event.occurred_at),
                "received_at": timestamp::format(event.received_at),
                "payload": event.payload,
            })
        })
        .collect();

    let (oldest, newest) = store::event_range(&state.db)
        .await
        .map_err(ApiError::Internal)?;

    Ok(Json(json!({
        "events": events,
        "next_cursor": next_cursor,
        // Retention is reported with the page so an empty table is never read
        // as "nothing happened": it may simply be older than the window.
        "retention": {
            "days": state.config.event_retention_days,
            "oldest_occurred_at": oldest.map(timestamp::format),
            "newest_occurred_at": newest.map(timestamp::format),
        },
        // Reported rather than assumed by the dashboard: an export stops at this
        // many rows, and the screen says so instead of letting an operator
        // believe the file holds everything the filter matched.
        "export_limit": MAX_EXPORT_ROWS,
    })))
}

async fn export_events(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListQuery>,
) -> ApiResult<Response> {
    user.require(Permission::ViewFleet)?;
    user.require(Permission::ExportData)?;

    let parsed = ParsedQuery {
        before: None,
        // Ask for one row past the cap so the file can say when it was cut,
        // rather than guessing from a full page.
        limit: MAX_EXPORT_ROWS + 1,
        ..ParsedQuery::parse(&query)?
    };

    let mut rows = store::list_events(&state.db, parsed.filter())
        .await
        .map_err(ApiError::Internal)?;
    let cap = usize::try_from(MAX_EXPORT_ROWS).unwrap_or(usize::MAX);
    let truncated = rows.len() > cap;
    rows.truncate(cap);

    let mut body = String::from("occurred_at,received_at,pc,kind,device_id,payload\n");
    for event in &rows {
        body.push_str(&csv_row(&[
            timestamp::format(event.occurred_at),
            timestamp::format(event.received_at),
            event.pc_name.clone(),
            event.kind.clone(),
            event.device_id.map(|id| id.to_string()).unwrap_or_default(),
            event.payload.to_string(),
        ]));
    }
    if truncated {
        push_truncation_marker(&mut body, 6, MAX_EXPORT_ROWS, "event");
    }

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "events.export",
        None,
        &json!({
            "rows": rows.len(),
            "truncated": truncated,
            "pc_id": parsed.pc_id.map(|id| id.to_string()),
            "kind": parsed.kind,
            "since": parsed.since.map(timestamp::format),
            "until": parsed.until.map(timestamp::format),
            "q": parsed.q,
        }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    let filename = format!(
        "krida-events-{}.csv",
        timestamp::filename_stamp(timestamp::now())
    );
    Ok(csv_response(&filename, body))
}

/// Appends a visible marker row when an export hit its row cap.
///
/// The marker occupies the first cell of a row with the same column count as the
/// header, so a spreadsheet shows it as an obvious final row and a CSV reader
/// can detect it without confusing it with a data row. It is added only after
/// the bounded query returned one row beyond the cap.
pub(crate) fn push_truncation_marker(body: &mut String, columns: usize, cap: i64, noun: &str) {
    let mut fields = vec![String::new(); columns];
    if let Some(first) = fields.first_mut() {
        *first = "# TRUNCATED".to_owned();
    }
    if let Some(second) = fields.get_mut(1) {
        *second = format!(
            "export stopped at {cap} rows; at least one matching {noun} was omitted; narrow the filter"
        );
    }
    body.push_str(&csv_row(&fields));
}

/// Escapes one CSV field per RFC 4180.
///
/// A payload is arbitrary agent JSON and routinely contains commas, quotes and
/// newlines. Writing it raw would shift every later column and make the export
/// lie about which PC an event belongs to.
///
/// A leading `=`, `+`, `-`, `@`, tab or carriage return is also prefixed with a
/// single quote. Those characters make Excel and LibreOffice treat the cell as a
/// formula, so a PC named `=HYPERLINK(...)` or a device name reported by an
/// enrolled machine could execute on the workstation of the operator who opens
/// the export. The cell is still the value that was stored; the quote only stops
/// the spreadsheet from interpreting it.
fn csv_field(value: &str) -> String {
    let escaped = match value.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{value}"),
        _ => value.to_owned(),
    };
    if escaped.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", escaped.replace('"', "\"\""))
    } else {
        escaped
    }
}

pub(crate) fn csv_row(fields: &[String]) -> String {
    let mut row = fields
        .iter()
        .map(|field| csv_field(field))
        .collect::<Vec<_>>()
        .join(",");
    row.push('\n');
    row
}

/// Builds a downloadable CSV response.
pub(crate) fn csv_response(filename: &str, body: String) -> Response {
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/csv; charset=utf-8"),
            ),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        body,
    )
        .into_response()
}

/// Parses an RFC 3339 timestamp supplied by a caller.
pub(crate) fn parse_time(
    raw: Option<&str>,
    code: &'static str,
) -> ApiResult<Option<OffsetDateTime>> {
    match optional(raw) {
        None => Ok(None),
        Some(text) => timestamp::parse(text).map(Some).map_err(|_| {
            ApiError::invalid(
                code,
                "Timestamps must be RFC 3339, for example 2026-01-01T00:00:00Z.",
            )
        }),
    }
}

/// Parses `<occurred_at>|<event id>` produced by a previous page.
fn parse_cursor(raw: &str) -> ApiResult<(OffsetDateTime, EventId)> {
    let invalid = || {
        ApiError::invalid(
            "invalid_cursor",
            "The cursor is not one this server issued.",
        )
    };
    let (at, id) = raw.split_once('|').ok_or_else(invalid)?;
    let at = timestamp::parse(at).map_err(|_| invalid())?;
    let id: EventId = id.parse().map_err(|_| invalid())?;
    Ok((at, id))
}

#[cfg(test)]
mod tests {
    use super::{csv_field, csv_row, push_truncation_marker};

    /// A spreadsheet must not execute a cell that an enrolled machine chose.
    #[test]
    fn csv_field_defuses_a_leading_formula_character() {
        for hostile in [
            "=HYPERLINK(\"http://attacker/\",\"click\")",
            "+1+1",
            "-2+3",
            "@SUM(A1)",
            "\tcmd",
            "\rcmd",
        ] {
            let field = csv_field(hostile);
            let body = field.trim_start_matches('"');
            assert!(
                body.starts_with('\''),
                "{hostile:?} was exported as {field:?}"
            );
        }
    }

    #[test]
    fn csv_field_keeps_an_ordinary_value_unchanged() {
        assert_eq!(csv_field("PC-PERF-001"), "PC-PERF-001");
        assert_eq!(csv_field("2026-12-15T08:00:00Z"), "2026-12-15T08:00:00Z");
        assert_eq!(csv_field(""), "");
    }

    #[test]
    fn csv_field_quotes_commas_quotes_and_newlines() {
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("line\nbreak"), "\"line\nbreak\"");
    }

    /// The quote prefix must not stop the payload's own quotes being doubled.
    #[test]
    fn csv_row_escapes_each_field_and_terminates_the_line() {
        let row = csv_row(&["=cmd".to_owned(), "plain".to_owned()]);
        assert_eq!(row, "'=cmd,plain\n");
        let row = csv_row(&["a,b".to_owned(), "\"q\"".to_owned()]);
        assert_eq!(row, "\"a,b\",\"\"\"q\"\"\"\n");
    }

    #[test]
    fn truncation_marker_has_the_same_columns_as_the_header() {
        for (columns, noun) in [(6, "event"), (7, "audit entry")] {
            let mut body = String::new();
            push_truncation_marker(&mut body, columns, 20_000, noun);
            assert!(body.ends_with('\n'));
            let fields: Vec<&str> = body.trim_end().split(',').collect();
            assert_eq!(fields.len(), columns);
            assert_eq!(fields[0], "# TRUNCATED");
            assert!(fields[1].contains("20000 rows"));
            assert!(fields[1].contains(noun));
        }
    }
}
