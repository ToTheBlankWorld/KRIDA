//! Alerts: the conclusions the server draws from events.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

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
    /// The agent reported something inconsistent with the expected inventory.
    TamperSuspected,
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

impl AlertKind {
    /// The severity this kind of alert is raised at.
    #[must_use]
    pub const fn default_severity(self) -> Severity {
        match self {
            Self::PeripheralRemoved => Severity::Critical,
            Self::RepeatedRemovals => Severity::Critical,
            Self::UnknownDevice => Severity::Warning,
            Self::PcOffline => Severity::Warning,
            Self::TamperSuspected => Severity::Critical,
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
            Self::TamperSuspected => "tamper_suspected",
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
            Self::TamperSuspected => "Possible tampering",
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
    pub created_at: DateTime<Utc>,
    /// When the alert last changed state.
    pub updated_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theft_class_alerts_are_critical() {
        assert_eq!(
            AlertKind::PeripheralRemoved.default_severity(),
            Severity::Critical
        );
        assert_eq!(
            AlertKind::UnknownDevice.default_severity(),
            Severity::Warning
        );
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
    fn alert_round_trips_through_json() {
        let alert = Alert {
            alert_id: AlertId::new(),
            pc_id: PcId::new(),
            device_id: None,
            kind: AlertKind::PcOffline,
            severity: Severity::Warning,
            state: AlertState::Open,
            detail: "No heartbeat for 90 seconds".to_owned(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let json = serde_json::to_string(&alert).expect("serialise");
        assert_eq!(serde_json::from_str::<Alert>(&json).expect("parse"), alert);
    }
}
