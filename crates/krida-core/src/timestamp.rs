//! UTC timestamp representation, wire format and arithmetic helpers.
//!
//! Every KRIDA timestamp is an instant in UTC, stored as
//! [`time::OffsetDateTime`]. The wire and persistence formats remain RFC 3339 in
//! UTC with a trailing `Z`, so existing agents, dashboards and database rows keep
//! reading the same text. The formatter deliberately reproduces the precision
//! policy KRIDA's earlier `chrono` serde encoding used: no fractional part when
//! the nanosecond is zero, otherwise three, six or nine digits depending on the
//! granularity, and the value is normalised to UTC before formatting so two
//! equal instants always render identically.
//!
//! Parsing accepts RFC 3339 with any explicit offset and normalises to UTC, so a
//! caller that sends `+02:00` produces the same instant as the equivalent `Z`
//! timestamp.

use std::time::Duration as StdDuration;

use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

/// The current instant in UTC.
#[must_use]
pub fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

/// Parses an RFC 3339 timestamp and normalises it to UTC.
///
/// # Errors
///
/// Returns the parser's error when the input is not an RFC 3339 date-time.
pub fn parse(raw: &str) -> Result<OffsetDateTime, time::error::Parse> {
    OffsetDateTime::parse(raw, &Rfc3339).map(|at| at.to_offset(UtcOffset::UTC))
}

/// Formats an instant as RFC 3339 in UTC.
///
/// Fractional seconds follow the historical KRIDA encoding: omitted for a whole
/// second, otherwise 3, 6 or 9 digits (whichever is the shortest exact
/// representation at millisecond, microsecond or nanosecond precision).
#[must_use]
pub fn format(at: OffsetDateTime) -> String {
    let at = at.to_offset(UtcOffset::UTC);
    let mut out = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    );
    let nano = at.nanosecond();
    if nano != 0 {
        if nano.is_multiple_of(1_000_000) {
            out.push_str(&format!(".{:03}", nano / 1_000_000));
        } else if nano.is_multiple_of(1_000) {
            out.push_str(&format!(".{:06}", nano / 1_000));
        } else {
            out.push_str(&format!(".{nano:09}"));
        }
    }
    out.push('Z');
    out
}

/// Formats an instant as the compact UTC stamp used in export filenames.
#[must_use]
pub fn filename_stamp(at: OffsetDateTime) -> String {
    let at = at.to_offset(UtcOffset::UTC);
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

/// Whole seconds elapsed from `since` to `now`, floored at zero.
///
/// A clock that steps backwards must never yield a negative age; callers use
/// this for elapsed durations and silence checks.
#[must_use]
pub fn elapsed_secs(now: OffsetDateTime, since: OffsetDateTime) -> i64 {
    (now - since).whole_seconds().max(0)
}

/// Elapsed time from `since` to `now`, floored at zero.
///
/// The negative case is treated as zero for the same reason as
/// [`elapsed_secs`].
#[must_use]
pub fn elapsed(now: OffsetDateTime, since: OffsetDateTime) -> StdDuration {
    let difference = now - since;
    if difference.is_negative() {
        StdDuration::ZERO
    } else {
        difference.unsigned_abs()
    }
}

/// Serde support for a required timestamp field as an RFC 3339 UTC string.
pub mod rfc3339 {
    use serde::{Deserialize as _, Deserializer, Serializer};
    use time::OffsetDateTime;

    use super::{format, parse};

    /// Serialises the timestamp as an RFC 3339 UTC string.
    ///
    /// # Errors
    ///
    /// Propagates any serializer error.
    pub fn serialize<S: Serializer>(at: &OffsetDateTime, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format(*at))
    }

    /// Deserialises a timestamp from an RFC 3339 string, normalising to UTC.
    ///
    /// # Errors
    ///
    /// Returns a deserialisation error when the value is not a string or not
    /// RFC 3339.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<OffsetDateTime, D::Error> {
        let raw = String::deserialize(deserializer)?;
        parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Serde support for an optional timestamp field as an RFC 3339 UTC string.
pub mod option {
    use serde::{Deserialize as _, Deserializer, Serializer};
    use time::OffsetDateTime;

    use super::{format, parse};

    /// Serialises `Some` as an RFC 3339 UTC string and `None` as `null`.
    ///
    /// # Errors
    ///
    /// Propagates any serializer error.
    pub fn serialize<S: Serializer>(
        at: &Option<OffsetDateTime>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match at {
            Some(at) => serializer.serialize_some(&format(*at)),
            None => serializer.serialize_none(),
        }
    }

    /// Deserialises an optional RFC 3339 string, normalising to UTC.
    ///
    /// # Errors
    ///
    /// Returns a deserialisation error when the value is neither `null` nor a
    /// valid RFC 3339 string.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<OffsetDateTime>, D::Error> {
        let raw = Option::<String>::deserialize(deserializer)?;
        raw.map(|raw| parse(&raw).map_err(serde::de::Error::custom))
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    use time::UtcOffset;

    #[test]
    fn a_whole_second_formats_like_the_previous_wire_format() {
        let at = parse("2026-01-01T00:00:00Z").expect("valid");
        assert_eq!(format(at), "2026-01-01T00:00:00Z");
    }

    #[test]
    fn fractional_seconds_use_auto_si_precision() {
        let millis = parse("2026-12-15T08:00:00.100Z").expect("valid");
        assert_eq!(millis.nanosecond(), 100_000_000);
        assert_eq!(format(millis), "2026-12-15T08:00:00.100Z");

        let micros = parse("2026-12-15T08:00:00.100200Z").expect("valid");
        assert_eq!(format(micros), "2026-12-15T08:00:00.100200Z");

        let nanos = parse("2026-12-15T08:00:00.100200300Z").expect("valid");
        assert_eq!(format(nanos), "2026-12-15T08:00:00.100200300Z");
    }

    #[test]
    fn parsing_normalises_non_utc_offsets_to_z() {
        let at = parse("2026-01-01T02:00:00+02:00").expect("valid");
        assert_eq!(at.offset(), UtcOffset::UTC);
        assert_eq!(format(at), "2026-01-01T00:00:00Z");
        assert_eq!(at, parse("2026-01-01T00:00:00Z").expect("valid"));
    }

    #[test]
    fn formatting_normalises_to_utc() {
        let at = parse("2026-01-01T02:00:00+02:00")
            .expect("valid")
            .to_offset(UtcOffset::from_hms(2, 0, 0).expect("offset"));
        assert_eq!(format(at), "2026-01-01T00:00:00Z");
    }

    #[test]
    fn invalid_timestamps_are_rejected() {
        assert!(parse("yesterday").is_err());
        assert!(parse("2026-01-01").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn filename_stamps_are_compact_utc() {
        let at = parse("2026-12-15T08:09:10.500Z").expect("valid");
        assert_eq!(filename_stamp(at), "20261215T080910Z");
        let shifted = parse("2026-12-15T10:09:10+02:00").expect("valid");
        assert_eq!(filename_stamp(shifted), "20261215T080910Z");
    }

    #[test]
    fn elapsed_helpers_floor_backwards_clocks_at_zero() {
        let start = parse("2026-01-01T00:00:00Z").expect("valid");
        let later = parse("2026-01-01T00:00:05.500Z").expect("valid");
        assert_eq!(elapsed_secs(later, start), 5);
        assert_eq!(elapsed(later, start), StdDuration::from_millis(5_500));
        assert_eq!(elapsed_secs(start, later), 0);
        assert_eq!(elapsed(start, later), StdDuration::ZERO);
    }

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Required {
        #[serde(with = "crate::timestamp::rfc3339")]
        at: OffsetDateTime,
    }

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Optional {
        #[serde(default, with = "crate::timestamp::option")]
        at: Option<OffsetDateTime>,
    }

    #[test]
    fn serde_round_trips_required_and_optional_fields() {
        let at = parse("2026-12-15T08:00:00.250Z").expect("valid");
        let required = Required { at };
        let json = serde_json::to_string(&required).expect("serialise");
        assert_eq!(json, r#"{"at":"2026-12-15T08:00:00.250Z"}"#);
        assert_eq!(
            serde_json::from_str::<Required>(&json).expect("parse"),
            required
        );

        let optional = Optional { at: Some(at) };
        let json = serde_json::to_string(&optional).expect("serialise");
        assert_eq!(json, r#"{"at":"2026-12-15T08:00:00.250Z"}"#);
        assert_eq!(
            serde_json::from_str::<Optional>(&json).expect("parse"),
            optional
        );
        let empty: Optional = serde_json::from_str(r#"{}"#).expect("parse missing option");
        assert_eq!(empty.at, None);
        let null: Optional = serde_json::from_str(r#"{"at":null}"#).expect("parse null");
        assert_eq!(null.at, None);
    }

    #[test]
    fn serde_normalises_offsets_and_rejects_garbage() {
        let parsed: Required =
            serde_json::from_str(r#"{"at":"2026-01-01T02:00:00+02:00"}"#).expect("parse offset");
        assert_eq!(parsed.at, parse("2026-01-01T00:00:00Z").expect("valid"));
        assert_eq!(
            serde_json::to_string(&parsed).expect("serialise"),
            r#"{"at":"2026-01-01T00:00:00Z"}"#
        );
        assert!(serde_json::from_str::<Required>(r#"{"at":"not a time"}"#).is_err());
        assert!(serde_json::from_str::<Required>(r#"{"at":123}"#).is_err());
        assert!(serde_json::from_str::<Optional>(r#"{"at":"not a time"}"#).is_err());
    }
}
