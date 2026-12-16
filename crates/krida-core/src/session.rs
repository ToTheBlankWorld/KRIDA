//! Customer sessions: who is at which machine, and what happens when it goes
//! quiet.
//!
//! The dashboard's own login sessions are a different thing entirely and live in
//! [`crate::ids::SessionId`]. This module is the venue's rental: a customer on a
//! PC between a start and an end, with the equipment that is supposed to be on
//! that desk.
//!
//! Two rules shape everything here:
//!
//! - **Policy is evaluated on the server, from stored facts.** The agent is told
//!   what the session is so it can display it; it is never told to restrict
//!   anything, and there is no code path in which it decides (D-010).
//! - **The policy is opt-in and transparent.** Disabled by default; when it is
//!   enabled its two thresholds are stored, returned on the wire and changed
//!   through an audited endpoint. A venue that never turns it on sees no
//!   behaviour change at all.
//!
//! The evaluation is a pure function over an instant, the policy, the session and
//! the last heartbeat, so the sweep that drives it and the tests that pin it use
//! the same code and neither needs a clock of its own.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ids::{CustomerSessionId, PcId};
use crate::timestamp;

/// Shortest customer label accepted, in characters.
pub const MIN_CUSTOMER_CHARS: usize = 1;

/// Longest customer label accepted, in characters.
///
/// A label is what the front desk types, not a profile: "Table 7 — Alex" fits,
/// and a paragraph does not, which keeps it usable in a table cell.
pub const MAX_CUSTOMER_CHARS: usize = 80;

/// Longest single extension or planned duration, in minutes.
pub const MAX_DURATION_MINUTES: i64 = 24 * 60;

/// Shortest accepted threshold, in seconds.
///
/// Below half a minute a flicker of packet loss would fire the warning, and the
/// agent's own removal debounce is already three seconds.
pub const MIN_POLICY_SECS: i64 = 30;

/// Longest accepted threshold, in seconds.
///
/// An hour of silence is far beyond any acceptable outage for a rented machine;
/// a venue that wants longer is describing "no policy" and can disable it.
pub const MAX_POLICY_SECS: i64 = 3_600;

/// Why a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionEndReason {
    /// The rental finished normally and the customer left.
    CustomerLeft,
    /// A member of staff ended it for a reason the note explains.
    OperatorEnded,
    /// The machine stopped reporting and the session was closed on that basis.
    PcOffline,
}

impl SessionEndReason {
    /// Canonical wire and database code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::CustomerLeft => "customer_left",
            Self::OperatorEnded => "operator_ended",
            Self::PcOffline => "pc_offline",
        }
    }

    /// Parses a wire code.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "customer_left" => Some(Self::CustomerLeft),
            "operator_ended" => Some(Self::OperatorEnded),
            "pc_offline" => Some(Self::PcOffline),
            _ => None,
        }
    }

    /// Human-readable label for the dashboard.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CustomerLeft => "Customer left",
            Self::OperatorEnded => "Ended by staff",
            Self::PcOffline => "PC went offline",
        }
    }
}

/// One customer's rental of one PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerSession {
    /// Identifier.
    pub id: CustomerSessionId,
    /// The PC being rented.
    pub pc_id: PcId,
    /// What the front desk called the customer.
    pub customer: String,
    /// When the session started.
    #[serde(with = "crate::timestamp::rfc3339")]
    pub started_at: OffsetDateTime,
    /// When the rental was planned to end, when the venue books time slots.
    #[serde(default, with = "crate::timestamp::option")]
    pub planned_end_at: Option<OffsetDateTime>,
    /// When it actually ended, `None` while it is running.
    #[serde(default, with = "crate::timestamp::option")]
    pub ended_at: Option<OffsetDateTime>,
    /// Why it ended.
    pub end_reason: Option<SessionEndReason>,
    /// When the disconnection policy warned, if it has.
    #[serde(default, with = "crate::timestamp::option")]
    pub warned_at: Option<OffsetDateTime>,
    /// When the policy escalated, if it has.
    #[serde(default, with = "crate::timestamp::option")]
    pub escalated_at: Option<OffsetDateTime>,
}

impl CustomerSession {
    /// Whether the rental is still running.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.ended_at.is_none()
    }

    /// Elapsed time in seconds, measured to `now` while the session is open.
    ///
    /// A clock that steps backwards would otherwise produce a negative duration
    /// and a reporting table with a session that ended before it began, so the
    /// value is floored at zero.
    #[must_use]
    pub fn duration_secs(&self, now: OffsetDateTime) -> i64 {
        let end = self.ended_at.unwrap_or(now);
        timestamp::elapsed_secs(end, self.started_at)
    }

    /// Whether the booked time has passed but the session is still open.
    ///
    /// Overrunning is information, not an error: the customer is still at the
    /// machine and the venue may want to charge for it. Nothing closes a session
    /// automatically.
    #[must_use]
    pub fn is_overdue(&self, now: OffsetDateTime) -> bool {
        self.is_active() && self.planned_end_at.is_some_and(|planned| planned <= now)
    }
}

/// Validates the label the front desk typed.
///
/// # Errors
///
/// Returns the message to show the operator: an empty label, or one longer than
/// [`MAX_CUSTOMER_CHARS`].
pub fn validate_customer(raw: &str) -> Result<String, String> {
    let customer = raw.trim();
    let length = customer.chars().count();
    if length < MIN_CUSTOMER_CHARS {
        return Err("A customer name or label is required.".to_owned());
    }
    if length > MAX_CUSTOMER_CHARS {
        return Err(format!(
            "A customer label may be at most {MAX_CUSTOMER_CHARS} characters."
        ));
    }
    Ok(customer.to_owned())
}

/// Validates a planned duration or an extension, in minutes.
///
/// # Errors
///
/// Returns the message to show the operator when the value is not between one
/// minute and [`MAX_DURATION_MINUTES`].
pub fn validate_minutes(minutes: i64) -> Result<i64, String> {
    if !(1..=MAX_DURATION_MINUTES).contains(&minutes) {
        return Err(format!(
            "A duration must be between 1 and {MAX_DURATION_MINUTES} minutes."
        ));
    }
    Ok(minutes)
}

/// The venue's disconnection policy.
///
/// Disabled by default (D-010). When enabled, a customer session whose PC has
/// been silent for `warning_after_secs` raises an interruption alert, and one
/// silent for a further `grace_secs` escalates to a critical alert naming the
/// customer. Nothing is done to the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisconnectionPolicy {
    /// Whether the policy runs at all.
    pub enabled: bool,
    /// Silence after which an active session is reported as interrupted.
    pub warning_after_secs: i64,
    /// Further silence after which the interruption escalates.
    pub grace_secs: i64,
}

impl Default for DisconnectionPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            warning_after_secs: Self::DEFAULT_WARNING_SECS,
            grace_secs: Self::DEFAULT_GRACE_SECS,
        }
    }
}

impl DisconnectionPolicy {
    /// Default silence before a warning: two minutes.
    ///
    /// The heartbeat is 15 s and a PC is marked offline after 45 s, so this is
    /// four missed heartbeats past the point the venue already considers the
    /// machine gone.
    pub const DEFAULT_WARNING_SECS: i64 = 120;

    /// Default further silence before escalation: five minutes.
    pub const DEFAULT_GRACE_SECS: i64 = 300;

    /// Total silence before escalation.
    #[must_use]
    pub const fn escalate_after_secs(self) -> i64 {
        self.warning_after_secs + self.grace_secs
    }

    /// Validates both thresholds.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError`] naming the field that is out of range. The
    /// database carries the same `CHECK` constraints, but a request is rejected
    /// with a sentence rather than a constraint violation.
    pub fn validate(self) -> Result<Self, PolicyError> {
        if !(MIN_POLICY_SECS..=MAX_POLICY_SECS).contains(&self.warning_after_secs) {
            return Err(PolicyError::WarningOutOfRange);
        }
        if !(MIN_POLICY_SECS..=MAX_POLICY_SECS).contains(&self.grace_secs) {
            return Err(PolicyError::GraceOutOfRange);
        }
        Ok(self)
    }
}

/// Why a policy value was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyError {
    /// The warning threshold is outside the accepted range.
    WarningOutOfRange,
    /// The grace period is outside the accepted range.
    GraceOutOfRange,
}

impl PolicyError {
    /// Stable error code for the API response.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::WarningOutOfRange => "invalid_warning_after",
            Self::GraceOutOfRange => "invalid_grace",
        }
    }

    /// The field name, for the message.
    #[must_use]
    pub const fn field(self) -> &'static str {
        match self {
            Self::WarningOutOfRange => "warning_after_secs",
            Self::GraceOutOfRange => "grace_secs",
        }
    }
}

impl std::fmt::Display for PolicyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} must be between {MIN_POLICY_SECS} and {MAX_POLICY_SECS} seconds.",
            self.field()
        )
    }
}

/// What the policy decided for one session on this pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyAction {
    /// Report the interruption to the operators.
    Warn,
    /// Escalate the interruption.
    Escalate,
}

/// Decides whether the policy has anything to say about one session.
///
/// `last_seen` is the PC's last heartbeat; `None` means the machine has never
/// reported, in which case the silence is measured from the session start rather
/// than from the beginning of time. The same applies to a session started after
/// the machine went quiet: a customer who sits down at a PC that is already
/// offline should not be warned about a silence that predates them.
///
/// Each threshold fires once. A warned session is not warned again, and an
/// escalated one is not escalated again, so a long outage is two alerts rather
/// than an alert every fifteen seconds.
#[must_use]
pub fn evaluate(
    now: OffsetDateTime,
    policy: DisconnectionPolicy,
    session: &CustomerSession,
    last_seen: Option<OffsetDateTime>,
) -> Option<PolicyAction> {
    if !policy.enabled || !session.is_active() {
        return None;
    }

    let silence_from = last_seen.map_or(session.started_at, |seen| seen.max(session.started_at));
    let silence = timestamp::elapsed_secs(now, silence_from);

    if silence < policy.warning_after_secs {
        return None;
    }
    // The warning comes first even if a single sweep crosses both thresholds:
    // the record then shows the interruption and its escalation in the order a
    // person would have seen them.
    if session.warned_at.is_none() {
        return Some(PolicyAction::Warn);
    }
    if silence >= policy.escalate_after_secs() && session.escalated_at.is_none() {
        return Some(PolicyAction::Escalate);
    }
    None
}

/// What the fleet said about one registered asset at a session boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionEquipmentState {
    /// The register expects it here and the agent reports it here.
    Verified,
    /// The register expects it here and the fleet does not report it here.
    Missing,
    /// The register holds it, but without a serial there is nothing to match on.
    ///
    /// Recorded rather than hidden: an operator looking at the checklist should
    /// see that the product could not check this item, not a silent gap that
    /// reads as "nothing to check".
    Unverified,
}

impl SessionEquipmentState {
    /// Canonical wire and database code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Missing => "missing",
            Self::Unverified => "unverified",
        }
    }

    /// Parses a wire code.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "verified" => Some(Self::Verified),
            "missing" => Some(Self::Missing),
            "unverified" => Some(Self::Unverified),
            _ => None,
        }
    }

    /// Human-readable label for the dashboard.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Verified => "Verified",
            Self::Missing => "Missing",
            Self::Unverified => "No serial — not checked",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> OffsetDateTime {
        timestamp::parse("2026-12-15T18:00:00Z").expect("base time")
            + time::Duration::seconds(seconds)
    }

    fn session(started: i64, planned: Option<i64>) -> CustomerSession {
        CustomerSession {
            id: CustomerSessionId::new(),
            pc_id: PcId::new(),
            customer: "Table 7 — Alex".to_owned(),
            started_at: at(started),
            planned_end_at: planned.map(at),
            ended_at: None,
            end_reason: None,
            warned_at: None,
            escalated_at: None,
        }
    }

    fn policy() -> DisconnectionPolicy {
        DisconnectionPolicy {
            enabled: true,
            warning_after_secs: 120,
            grace_secs: 300,
        }
    }

    #[test]
    fn a_disabled_policy_never_decides_anything() {
        let session = session(0, None);
        let mut disabled = policy();
        disabled.enabled = false;
        assert_eq!(evaluate(at(10_000), disabled, &session, Some(at(0))), None);
    }

    #[test]
    fn a_running_machine_is_not_an_interruption() {
        let session = session(0, None);
        assert_eq!(
            evaluate(at(119), policy(), &session, Some(at(100))),
            None,
            "one second short of the warning"
        );
        assert_eq!(
            evaluate(at(120), policy(), &session, Some(at(0))),
            Some(PolicyAction::Warn)
        );
    }

    #[test]
    fn the_warning_is_raised_once_and_then_escalated() {
        let mut session = session(0, None);
        assert_eq!(
            evaluate(at(120), policy(), &session, Some(at(0))),
            Some(PolicyAction::Warn)
        );

        session.warned_at = Some(at(120));
        assert_eq!(
            evaluate(at(200), policy(), &session, Some(at(0))),
            None,
            "a warned session is not warned again"
        );
        assert_eq!(
            evaluate(at(419), policy(), &session, Some(at(0))),
            None,
            "one second short of the escalation"
        );
        assert_eq!(
            evaluate(at(420), policy(), &session, Some(at(0))),
            Some(PolicyAction::Escalate)
        );

        session.escalated_at = Some(at(420));
        assert_eq!(evaluate(at(900), policy(), &session, Some(at(0))), None);
    }

    #[test]
    fn silence_is_measured_from_the_later_of_the_start_and_the_heartbeat() {
        // The PC went quiet before the customer sat down; the customer must not
        // be blamed for the silence that predates them.
        let late = session(600, None);
        assert_eq!(
            evaluate(at(700), policy(), &late, Some(at(0))),
            None,
            "100 seconds on the session, not 700 on the machine"
        );
        assert_eq!(
            evaluate(at(720), policy(), &late, Some(at(0))),
            Some(PolicyAction::Warn)
        );

        // A machine that has never reported is measured from the session start
        // for the same reason.
        assert_eq!(evaluate(at(719), policy(), &late, None), None);
    }

    #[test]
    fn a_finished_session_is_never_evaluated() {
        let mut ended = session(0, None);
        ended.ended_at = Some(at(60));
        ended.end_reason = Some(SessionEndReason::CustomerLeft);
        assert_eq!(evaluate(at(10_000), policy(), &ended, Some(at(0))), None);
    }

    #[test]
    fn a_heartbeat_from_the_future_reads_as_no_silence() {
        // A clock correction can stamp a heartbeat ahead of the sweep. The age is
        // then negative, and it is clamped to zero rather than allowed to run
        // backwards: the machine did report, so it is not silent, and a venue
        // must not be woken by an alert about a PC that was heard from. The cost
        // is that the skew also delays the next warning by the same amount, which
        // is the smaller of the two errors.
        let session = session(0, None);
        assert_eq!(evaluate(at(0), policy(), &session, Some(at(600))), None);
        // Once real time passes the stamped heartbeat, silence is measured again.
        assert_eq!(
            evaluate(at(721), policy(), &session, Some(at(600))),
            Some(PolicyAction::Warn)
        );
    }

    #[test]
    fn durations_never_run_backwards() {
        let mut session = session(1_000, Some(1_000 + 3_600));
        assert_eq!(session.duration_secs(at(1_600)), 600);
        assert!(!session.is_overdue(at(1_600)));
        assert!(session.is_overdue(at(4_600)));

        session.ended_at = Some(at(1_000));
        session.end_reason = Some(SessionEndReason::OperatorEnded);
        assert_eq!(
            session.duration_secs(at(9_999)),
            0,
            "an end before the start is clamped, not reported as negative"
        );
    }

    #[test]
    fn a_planned_end_is_optional_and_an_ended_session_is_never_overdue() {
        let open = session(0, None);
        assert!(!open.is_overdue(at(1_000_000)));

        let mut ended = session(0, Some(60));
        ended.ended_at = Some(at(30));
        ended.end_reason = Some(SessionEndReason::CustomerLeft);
        assert!(!ended.is_overdue(at(1_000_000)));
    }

    #[test]
    fn customer_labels_are_trimmed_and_bounded() {
        assert_eq!(validate_customer("  Alex ").expect("valid"), "Alex");
        assert!(validate_customer("   ").is_err());
        assert!(validate_customer(&"a".repeat(MAX_CUSTOMER_CHARS)).is_ok());
        assert!(validate_customer(&"a".repeat(MAX_CUSTOMER_CHARS + 1)).is_err());
    }

    #[test]
    fn durations_are_bounded_at_both_ends() {
        assert_eq!(validate_minutes(1).expect("one"), 1);
        assert_eq!(
            validate_minutes(MAX_DURATION_MINUTES).expect("a day"),
            MAX_DURATION_MINUTES
        );
        assert!(validate_minutes(0).is_err());
        assert!(validate_minutes(-5).is_err());
        assert!(validate_minutes(MAX_DURATION_MINUTES + 1).is_err());
    }

    #[test]
    fn the_policy_is_disabled_by_default_and_its_bounds_are_enforced() {
        let default = DisconnectionPolicy::default();
        assert!(!default.enabled, "the default must not change behaviour");
        assert_eq!(default.escalate_after_secs(), 420);

        for bad in [MIN_POLICY_SECS - 1, MAX_POLICY_SECS + 1] {
            let error = DisconnectionPolicy {
                enabled: true,
                warning_after_secs: bad,
                grace_secs: 300,
            }
            .validate()
            .expect_err("rejected");
            assert_eq!(error.code(), "invalid_warning_after");
            assert_eq!(error.field(), "warning_after_secs");

            let error = DisconnectionPolicy {
                enabled: true,
                warning_after_secs: 120,
                grace_secs: bad,
            }
            .validate()
            .expect_err("rejected");
            assert_eq!(error.code(), "invalid_grace");
        }

        assert_eq!(
            policy().validate().expect("valid"),
            policy(),
            "a valid policy is returned unchanged"
        );
    }

    #[test]
    fn end_reasons_and_equipment_states_round_trip_through_their_codes() {
        for reason in [
            SessionEndReason::CustomerLeft,
            SessionEndReason::OperatorEnded,
            SessionEndReason::PcOffline,
        ] {
            assert_eq!(SessionEndReason::from_code(reason.code()), Some(reason));
        }
        for state in [
            SessionEquipmentState::Verified,
            SessionEquipmentState::Missing,
            SessionEquipmentState::Unverified,
        ] {
            assert_eq!(SessionEquipmentState::from_code(state.code()), Some(state));
        }
        assert_eq!(SessionEndReason::from_code("Cancelled"), None);
        assert_eq!(SessionEquipmentState::from_code("gone"), None);
    }
}
