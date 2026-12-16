//! Device and agent events.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::device::DeviceSnapshot;
use crate::error::{KridaError, Result};
use crate::ids::{EventId, PcId};

/// Maximum number of events accepted in one batch.
///
/// Bounded on purpose: the server must never allocate an arbitrary amount of
/// memory because a client asked it to.
pub const MAX_BATCH_EVENTS: usize = 200;

/// Maximum length of a free-text event note.
pub const MAX_NOTE_LENGTH: usize = 500;

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// A monitored peripheral was attached.
    DeviceConnected,
    /// A monitored peripheral was detached.
    DeviceDisconnected,
    /// A device the venue has not registered was attached.
    UnknownDevice,
    /// The agent started.
    AgentStarted,
    /// The agent stopped in an orderly fashion.
    AgentStopped,
    /// The agent reconciled its inventory with the operating system.
    AgentResync,
}

impl EventKind {
    /// Canonical wire code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::DeviceConnected => "device_connected",
            Self::DeviceDisconnected => "device_disconnected",
            Self::UnknownDevice => "unknown_device",
            Self::AgentStarted => "agent_started",
            Self::AgentStopped => "agent_stopped",
            Self::AgentResync => "agent_resync",
        }
    }

    /// Whether this event describes a physical peripheral.
    #[must_use]
    pub const fn is_device_event(self) -> bool {
        matches!(
            self,
            Self::DeviceConnected | Self::DeviceDisconnected | Self::UnknownDevice
        )
    }

    /// Parses a wire code back into an event kind.
    ///
    /// The event history filters by kind, so a value from a query string must be
    /// validated rather than compared as raw text: an unknown code would silently
    /// return an empty page, which reads as "nothing happened".
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "device_connected" => Some(Self::DeviceConnected),
            "device_disconnected" => Some(Self::DeviceDisconnected),
            "unknown_device" => Some(Self::UnknownDevice),
            "agent_started" => Some(Self::AgentStarted),
            "agent_stopped" => Some(Self::AgentStopped),
            "agent_resync" => Some(Self::AgentResync),
            _ => None,
        }
    }
}

/// One immutable observation reported by an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceEvent {
    /// Client-generated identifier; the idempotency key for ingestion.
    pub event_id: EventId,
    /// The PC the event was observed on.
    pub pc_id: PcId,
    /// When the observation happened, according to the agent's clock.
    #[serde(with = "crate::timestamp::rfc3339")]
    pub occurred_at: OffsetDateTime,
    /// What happened.
    pub kind: EventKind,
    /// The device, when the event concerns one.
    pub device: Option<DeviceSnapshot>,
}

impl DeviceEvent {
    /// Validates that the event is internally consistent.
    ///
    /// # Errors
    ///
    /// Returns [`KridaError::MalformedPayload`] when a device event carries no
    /// device, or a non-device event carries one.
    pub fn validate(&self) -> Result<()> {
        match (self.kind.is_device_event(), self.device.is_some()) {
            (true, false) => Err(KridaError::MalformedPayload(format!(
                "event {} of kind {:?} requires a device",
                self.event_id, self.kind
            ))),
            (false, true) => Err(KridaError::MalformedPayload(format!(
                "event {} of kind {:?} must not carry a device",
                self.event_id, self.kind
            ))),
            _ => Ok(()),
        }
    }
}

/// Validates a batch before it is accepted.
///
/// # Errors
///
/// Returns [`KridaError::BatchTooLarge`] when the batch exceeds
/// [`MAX_BATCH_EVENTS`], or the first validation error found in an event.
pub fn validate_batch(events: &[DeviceEvent]) -> Result<()> {
    if events.len() > MAX_BATCH_EVENTS {
        return Err(KridaError::BatchTooLarge {
            size: events.len(),
            max: MAX_BATCH_EVENTS,
        });
    }
    for event in events {
        event.validate()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{DeviceCategory, DeviceSnapshot, IdentityTier};

    fn snapshot() -> DeviceSnapshot {
        DeviceSnapshot {
            key: "serial:1".to_owned(),
            tier: IdentityTier::Serial,
            category: DeviceCategory::Mouse,
            name: "Mouse".to_owned(),
            vendor_id: 1,
            product_id: 2,
            port: None,
        }
    }

    fn event(kind: EventKind, device: Option<DeviceSnapshot>) -> DeviceEvent {
        DeviceEvent {
            event_id: EventId::new(),
            pc_id: PcId::new(),
            occurred_at: crate::timestamp::now(),
            kind,
            device,
        }
    }

    #[test]
    fn device_events_require_a_device() {
        assert!(
            event(EventKind::DeviceDisconnected, None)
                .validate()
                .is_err()
        );
        assert!(
            event(EventKind::DeviceDisconnected, Some(snapshot()))
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn system_events_must_not_carry_a_device() {
        assert!(
            event(EventKind::AgentStarted, Some(snapshot()))
                .validate()
                .is_err()
        );
        assert!(event(EventKind::AgentStarted, None).validate().is_ok());
    }

    #[test]
    fn oversized_batches_are_rejected_before_processing() {
        let events: Vec<DeviceEvent> = (0..=MAX_BATCH_EVENTS)
            .map(|_| event(EventKind::AgentStarted, None))
            .collect();
        let error = validate_batch(&events).expect_err("must reject");
        assert_eq!(error.code(), "batch_too_large");
    }

    #[test]
    fn events_round_trip_through_json() {
        let original = event(EventKind::DeviceConnected, Some(snapshot()));
        let json = serde_json::to_string(&original).expect("serialise");
        let back: DeviceEvent = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(original, back);
    }

    #[test]
    fn every_event_kind_round_trips_through_its_code() {
        for kind in [
            EventKind::DeviceConnected,
            EventKind::DeviceDisconnected,
            EventKind::UnknownDevice,
            EventKind::AgentStarted,
            EventKind::AgentStopped,
            EventKind::AgentResync,
        ] {
            assert_eq!(EventKind::from_code(kind.code()), Some(kind));
        }
        // An invented kind is refused, so a history filter cannot look valid and
        // return an empty page.
        assert_eq!(EventKind::from_code("device_stolen"), None);
    }

    #[test]
    fn unknown_fields_are_tolerated_for_forward_compatibility() {
        let json = r#"{
            "event_id": "018f0000-0000-7000-8000-000000000000",
            "pc_id": "018f0000-0000-7000-8000-000000000001",
            "occurred_at": "2026-01-01T00:00:00Z",
            "kind": "agent_started",
            "device": null,
            "future_field": 42
        }"#;
        assert!(serde_json::from_str::<DeviceEvent>(json).is_ok());
    }
}
