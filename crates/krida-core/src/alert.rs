//! Alerts: the conclusions the server draws from events.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ids::{AlertId, DeviceId, PcId};

/// Why an alert exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    /// A protected peripheral was removed from a PC.
    PeripheralRemoved,
    /// The same peripheral was removed repeatedly within the detection window.
    RepeatedRemovals,
    /// An unrecognised device was attached.
    UnknownDevice,
    /// The PC stopped reporting.
    PcOffline,
    /// A registered peripheral turned up on a different PC.
    PeripheralMoved,
    /// The agent reported something inconsistent with the expected inventory.
    TamperSuspected,
    /// A customer's session lost contact with its PC.
    SessionInterrupted,
    /// The interruption outlasted the policy's grace period.
    SessionDisconnected,
    /// A desk was short of the equipment the register says belongs to it.
    SessionEquipmentMissing,
}

/// How urgent an alert is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Recorded for the audit trail; no action expected.
    Info,
    /// Worth a look, not urgent.
    Warning,
    /// Requires action now.
    Critical,
}

impl Severity {
    /// Canonical wire code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    /// Parses a wire code back into a severity.
    ///
    /// A venue may set a rule's severity through the API, so the code it sends
    /// is validated here before it reaches the `CHECK` constraint.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "info" => Some(Self::Info),
            "warning" => Some(Self::Warning),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }
}

impl AlertKind {
    /// Every kind, in the order the enum declares them.
    ///
    /// Exists so a caller can ask "is this set complete?" without hard-coding a
    /// count that a new variant would silently invalidate. A variant that is not
    /// listed here is a variant the completeness checks cannot see, which is why
    /// the migration that seeds a rule and this list are changed together.
    pub const ALL: [Self; 9] = [
        Self::PeripheralRemoved,
        Self::RepeatedRemovals,
        Self::UnknownDevice,
        Self::PcOffline,
        Self::PeripheralMoved,
        Self::TamperSuspected,
        Self::SessionInterrupted,
        Self::SessionDisconnected,
        Self::SessionEquipmentMissing,
    ];

    /// The severity this kind of alert is raised at outside a customer session.
    #[must_use]
    pub const fn default_severity(self) -> Severity {
        match self {
            Self::PeripheralRemoved => Severity::Warning,
            Self::RepeatedRemovals => Severity::Warning,
            Self::UnknownDevice => Severity::Warning,
            Self::PcOffline => Severity::Warning,
            Self::PeripheralMoved => Severity::Warning,
            Self::TamperSuspected => Severity::Critical,
            Self::SessionInterrupted => Severity::Warning,
            Self::SessionDisconnected => Severity::Critical,
            Self::SessionEquipmentMissing => Severity::Warning,
        }
    }

    /// The severity this kind of alert is raised at while a customer session is
    /// live on the PC.
    ///
    /// A missing peripheral or an offline machine during a paid rental is more
    /// urgent than the same observation on an idle bench, so those kinds default
    /// higher inside a session while the outside default stays lower (D-077).
    /// The session's own alerts already happen inside one and keep their
    /// existing severity.
    #[must_use]
    pub const fn default_session_severity(self) -> Severity {
        match self {
            Self::PeripheralRemoved => Severity::Critical,
            Self::RepeatedRemovals => Severity::Critical,
            Self::UnknownDevice => Severity::Critical,
            Self::PcOffline => Severity::Critical,
            Self::PeripheralMoved => Severity::Critical,
            Self::TamperSuspected => Severity::Critical,
            Self::SessionInterrupted => Severity::Warning,
            Self::SessionDisconnected => Severity::Critical,
            Self::SessionEquipmentMissing => Severity::Warning,
        }
    }

    /// Canonical wire code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::PeripheralRemoved => "peripheral_removed",
            Self::RepeatedRemovals => "repeated_removals",
            Self::UnknownDevice => "unknown_device",
            Self::PcOffline => "pc_offline",
            Self::PeripheralMoved => "peripheral_moved",
            Self::TamperSuspected => "tamper_suspected",
            Self::SessionInterrupted => "session_interrupted",
            Self::SessionDisconnected => "session_disconnected",
            Self::SessionEquipmentMissing => "session_equipment_missing",
        }
    }

    /// Parses a wire code back into a kind.
    ///
    /// Alert kinds travel as text in the database and on the wire, so a value
    /// read from either has to be validated before it can select a rule; unknown
    /// text is not a kind.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "peripheral_removed" => Some(Self::PeripheralRemoved),
            "repeated_removals" => Some(Self::RepeatedRemovals),
            "unknown_device" => Some(Self::UnknownDevice),
            "pc_offline" => Some(Self::PcOffline),
            "peripheral_moved" => Some(Self::PeripheralMoved),
            "tamper_suspected" => Some(Self::TamperSuspected),
            "session_interrupted" => Some(Self::SessionInterrupted),
            "session_disconnected" => Some(Self::SessionDisconnected),
            "session_equipment_missing" => Some(Self::SessionEquipmentMissing),
            _ => None,
        }
    }

    /// Short title rendered in the alert list.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::PeripheralRemoved => "Peripheral removed",
            Self::RepeatedRemovals => "Repeated peripheral removals",
            Self::UnknownDevice => "Unknown device attached",
            Self::PcOffline => "PC offline",
            Self::PeripheralMoved => "Peripheral moved to another PC",
            Self::TamperSuspected => "Possible tampering",
            Self::SessionInterrupted => "Customer session interrupted",
            Self::SessionDisconnected => "Customer disconnected",
            Self::SessionEquipmentMissing => "Desk equipment missing",
        }
    }
}

/// Where an alert is in its lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertState {
    /// Raised and unaddressed.
    Open,
    /// Seen by an operator who is dealing with it.
    Acknowledged,
    /// Closed.
    Resolved,
}

impl AlertState {
    /// Canonical wire code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Acknowledged => "acknowledged",
            Self::Resolved => "resolved",
        }
    }

    /// Parses a wire code back into a state.
    ///
    /// The database stores the code, so a transition request from the API is
    /// validated here before it can be compared with the stored state.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "open" => Some(Self::Open),
            "acknowledged" => Some(Self::Acknowledged),
            "resolved" => Some(Self::Resolved),
            _ => None,
        }
    }

    /// Whether the state permits a transition to `next`.
    ///
    /// A resolved alert can be reopened, because closing an alert by mistake must
    /// not destroy evidence that the event happened.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        match (self, next) {
            (Self::Open, Self::Acknowledged | Self::Resolved) => true,
            (Self::Acknowledged, Self::Resolved | Self::Open) => true,
            (Self::Resolved, Self::Open) => true,
            (a, b) => matches!((a, b), (Self::Open, Self::Open)),
        }
    }
}

/// A raised alert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alert {
    /// Identifier.
    pub alert_id: AlertId,
    /// PC the alert concerns.
    pub pc_id: PcId,
    /// Device the alert concerns, when applicable.
    pub device_id: Option<DeviceId>,
    /// What happened.
    pub kind: AlertKind,
    /// Urgency.
    pub severity: Severity,
    /// Lifecycle position.
    pub state: AlertState,
    /// Human-readable explanation, safe to show to the owner.
    pub detail: String,
    /// When the alert was raised.
    #[serde(with = "crate::timestamp::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the alert last changed state.
    #[serde(with = "crate::timestamp::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theft_class_alerts_are_critical_in_session_and_lower_outside() {
        assert_eq!(
            AlertKind::PeripheralRemoved.default_severity(),
            Severity::Warning
        );
        assert_eq!(
            AlertKind::PeripheralRemoved.default_session_severity(),
            Severity::Critical
        );
        assert_eq!(
            AlertKind::UnknownDevice.default_severity(),
            Severity::Warning
        );
        assert_eq!(
            AlertKind::UnknownDevice.default_session_severity(),
            Severity::Critical
        );
        // Losing a customer's machine is an interruption first and a
        // disconnection only once the grace period has passed.
        assert_eq!(
            AlertKind::SessionInterrupted.default_severity(),
            Severity::Warning
        );
        assert_eq!(
            AlertKind::SessionInterrupted.default_session_severity(),
            Severity::Warning
        );
        assert_eq!(
            AlertKind::SessionDisconnected.default_severity(),
            Severity::Critical
        );
    }

    #[test]
    fn every_kind_has_an_in_session_default() {
        for kind in AlertKind::ALL {
            // Both values must be valid severity codes, so the settings screen
            // can always show a default beside the live value.
            assert!(Severity::from_code(kind.default_severity().code()).is_some());
            assert!(Severity::from_code(kind.default_session_severity().code()).is_some());
        }
    }

    #[test]
    fn severity_orders_by_urgency() {
        assert!(Severity::Info < Severity::Warning);
        assert!(Severity::Warning < Severity::Critical);
    }

    #[test]
    fn alert_lifecycle_allows_expected_transitions() {
        assert!(AlertState::Open.can_transition_to(AlertState::Acknowledged));
        assert!(AlertState::Open.can_transition_to(AlertState::Resolved));
        assert!(AlertState::Acknowledged.can_transition_to(AlertState::Resolved));
        assert!(AlertState::Resolved.can_transition_to(AlertState::Open));
    }

    #[test]
    fn resolving_twice_is_not_a_transition() {
        assert!(!AlertState::Resolved.can_transition_to(AlertState::Resolved));
        assert!(!AlertState::Acknowledged.can_transition_to(AlertState::Acknowledged));
    }

    #[test]
    fn every_kind_and_state_round_trips_through_its_code() {
        for kind in [
            AlertKind::PeripheralRemoved,
            AlertKind::RepeatedRemovals,
            AlertKind::UnknownDevice,
            AlertKind::PcOffline,
            AlertKind::PeripheralMoved,
            AlertKind::TamperSuspected,
            AlertKind::SessionInterrupted,
            AlertKind::SessionDisconnected,
            AlertKind::SessionEquipmentMissing,
        ] {
            assert_eq!(AlertKind::from_code(kind.code()), Some(kind));
        }
        for state in [
            AlertState::Open,
            AlertState::Acknowledged,
            AlertState::Resolved,
        ] {
            assert_eq!(AlertState::from_code(state.code()), Some(state));
        }
        for severity in [Severity::Info, Severity::Warning, Severity::Critical] {
            assert_eq!(Severity::from_code(severity.code()), Some(severity));
        }
        assert_eq!(AlertKind::from_code("not_a_kind"), None);
        assert_eq!(AlertState::from_code("pending"), None);
        assert_eq!(Severity::from_code("urgent"), None);
    }

    #[test]
    fn alert_round_trips_through_json() {
        let alert = Alert {
            alert_id: AlertId::new(),
            pc_id: PcId::new(),
            device_id: None,
            kind: AlertKind::PcOffline,
            severity: Severity::Warning,
            state: AlertState::Open,
            detail: "No heartbeat for 90 seconds".to_owned(),
            created_at: crate::timestamp::now(),
            updated_at: crate::timestamp::now(),
        };
        let json = serde_json::to_string(&alert).expect("serialise");
        assert_eq!(serde_json::from_str::<Alert>(&json).expect("parse"), alert);
    }
}
