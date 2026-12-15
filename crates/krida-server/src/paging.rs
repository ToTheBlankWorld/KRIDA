//! Paging and ordering parameters shared by the list endpoints.
//!
//! Every list in the dashboard — fleet, alerts, inventory — takes the same
//! three knobs: how many rows, from where, and in which direction. Parsing them
//! in one place means a new endpoint cannot invent a different ceiling, and a
//! malformed `limit` produces the same `invalid_query` shape wherever it is sent.
//!
//! The ceiling is not decoration. `LIMIT` is taken from the caller, so without a
//! bound an authenticated viewer could ask for a million rows and make the
//! database build an answer nobody will read. `MAX_LIMIT` is the largest number
//! the dashboard itself can render in one page.

use crate::error::{ApiError, ApiResult};

/// Rows returned when the caller does not ask for a page.
pub const DEFAULT_LIMIT: i64 = 50;

/// Largest page a caller may request.
pub const MAX_LIMIT: i64 = 200;

/// A validated page request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paging {
    /// Rows to return.
    pub limit: i64,
    /// Rows to skip.
    pub offset: i64,
}

impl Default for Paging {
    fn default() -> Self {
        Self {
            limit: DEFAULT_LIMIT,
            offset: 0,
        }
    }
}

impl Paging {
    /// Validates a page request.
    ///
    /// # Errors
    ///
    /// Returns `400 invalid_query` when the limit is not between 1 and
    /// [`MAX_LIMIT`], or the offset is negative. The maximum is rejected rather
    /// than clamped: a caller asking for 1 000 rows has a bug, and answering a
    /// different question silently is how that bug survives.
    pub fn parse(limit: Option<i64>, offset: Option<i64>) -> ApiResult<Self> {
        let limit = limit.unwrap_or(DEFAULT_LIMIT);
        if !(1..=MAX_LIMIT).contains(&limit) {
            return Err(ApiError::invalid(
                "invalid_limit",
                format!("limit must be between 1 and {MAX_LIMIT}."),
            ));
        }
        let offset = offset.unwrap_or(0);
        if offset < 0 {
            return Err(ApiError::invalid(
                "invalid_offset",
                "offset must not be negative.",
            ));
        }
        Ok(Self { limit, offset })
    }

    /// Interprets a `dir` parameter.
    ///
    /// `None` keeps the endpoint's own default, so a caller that does not care
    /// about direction gets the order a human expects for that list. An
    /// unrecognised value is rejected: silently sorting ascending when the
    /// caller asked for `descending` looks like the sort control is broken.
    pub fn descending(dir: Option<&str>, default: bool) -> ApiResult<bool> {
        match dir.map(str::trim) {
            None | Some("") => Ok(default),
            Some("asc") => Ok(false),
            Some("desc") => Ok(true),
            Some(_) => Err(ApiError::invalid(
                "invalid_direction",
                "dir must be 'asc' or 'desc'.",
            )),
        }
    }
}

/// Turns an empty or blank query value into `None`.
///
/// The dashboard omits empty filters, but a hand-written request may send
/// `?q=`, and treating that as a search for the empty string would match
/// everything while looking like a filter was applied.
#[must_use]
pub fn optional(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_page_is_the_documented_one() {
        let paging = Paging::parse(None, None).expect("default");
        assert_eq!(paging.limit, DEFAULT_LIMIT);
        assert_eq!(paging.offset, 0);
    }

    #[test]
    fn the_limits_are_inclusive_and_bounded() {
        assert_eq!(Paging::parse(Some(1), Some(0)).expect("one").limit, 1);
        assert_eq!(
            Paging::parse(Some(MAX_LIMIT), Some(0)).expect("max").limit,
            MAX_LIMIT
        );
        for bad in [0, -1, MAX_LIMIT + 1, i64::MAX] {
            let error = Paging::parse(Some(bad), None).expect_err("rejected");
            assert!(
                format!("{error:?}").contains("invalid_limit"),
                "limit {bad} must be rejected"
            );
        }
        assert!(
            format!("{:?}", Paging::parse(None, Some(-1)).expect_err("neg"))
                .contains("invalid_offset")
        );
    }

    #[test]
    fn direction_is_explicit_or_defaulted() {
        assert!(!Paging::descending(None, false).expect("none"));
        assert!(!Paging::descending(Some(""), false).expect("blank"));
        assert!(!Paging::descending(Some("asc"), true).expect("asc"));
        assert!(Paging::descending(Some("desc"), false).expect("desc"));
        assert!(Paging::descending(Some("descending"), false).is_err());
        assert!(Paging::descending(Some("DESC"), false).is_err());
    }

    #[test]
    fn blank_filters_are_absent_filters() {
        assert_eq!(optional(None), None);
        assert_eq!(optional(Some("")), None);
        assert_eq!(optional(Some("   ")), None);
        assert_eq!(optional(Some(" kb ")), Some("kb"));
    }
}
