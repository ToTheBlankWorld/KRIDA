//! A scripted device source for tests and for the demo mode of a server.
//!
//! The mock exists so the agent's pipeline — classification, identity
//! resolution, presence tracking, outbox enqueue — can be exercised on every
//! host and without hardware. It is emphatically **not** evidence about
//! Windows: it reproduces the shape of SetupAPI output, not its behaviour.
//! Mock records therefore carry the same fields and the same normalisation as
//! real ones, and a test that passes here still has to be confirmed on a
//! machine with the hardware attached.

use std::collections::VecDeque;
use std::fmt;

use krida_core::inventory::DeviceRecord;

use super::{ChangeKind, DeviceChange, DeviceSnapshot, DeviceSource};
use crate::error::PlatformError;

/// Maximum notifications a mock source will hold before dropping.
pub const MOCK_QUEUE_CAPACITY: usize = 256;

/// A device source whose contents the test controls.
#[derive(Debug, Default)]
pub struct MockDeviceSource {
    devices: Vec<DeviceRecord>,
    queue: VecDeque<DeviceChange>,
    dropped: u64,
    fail_next_snapshot: bool,
}

impl MockDeviceSource {
    /// Creates an empty source.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a source already holding the given devices.
    #[must_use]
    pub fn with_devices(devices: Vec<DeviceRecord>) -> Self {
        Self {
            devices,
            ..Self::default()
        }
    }

    /// Adds a device and queues its arrival.
    pub fn plug(&mut self, record: DeviceRecord) {
        self.queue.push_back(DeviceChange {
            instance_id: record.instance_id.to_ascii_lowercase(),
            kind: ChangeKind::Arrived,
        });
        self.devices.push(record);
        self.trim_queue();
    }

    /// Removes every device whose instance identifier matches, and queues the
    /// removal.
    pub fn unplug(&mut self, instance_id: &str) {
        let needle = instance_id.to_ascii_lowercase();
        self.devices
            .retain(|device| !device.instance_id.eq_ignore_ascii_case(&needle));
        self.queue.push_back(DeviceChange {
            instance_id: needle,
            kind: ChangeKind::Removed,
        });
        self.trim_queue();
    }

    /// Changes a device without adding or removing it.
    pub fn change(&mut self, instance_id: &str) {
        self.queue.push_back(DeviceChange {
            instance_id: instance_id.to_ascii_lowercase(),
            kind: ChangeKind::Changed,
        });
        self.trim_queue();
    }

    /// Removes a device from the enumeration without queueing a notification,
    /// reproducing a lost driver event.
    pub fn vanish_silently(&mut self, instance_id: &str) {
        let needle = instance_id.to_ascii_lowercase();
        self.devices
            .retain(|device| !device.instance_id.eq_ignore_ascii_case(&needle));
    }

    /// Makes the next snapshot fail, to exercise error handling.
    pub const fn fail_next_snapshot(&mut self) {
        self.fail_next_snapshot = true;
    }

    /// Number of notifications dropped because the queue was full.
    #[must_use]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }

    fn trim_queue(&mut self) {
        while self.queue.len() > MOCK_QUEUE_CAPACITY {
            self.queue.pop_front();
            self.dropped += 1;
        }
    }
}

impl DeviceSource for MockDeviceSource {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn snapshot(&mut self) -> Result<DeviceSnapshot, PlatformError> {
        if std::mem::take(&mut self.fail_next_snapshot) {
            return Err(PlatformError::Enumerate {
                message: "scripted failure".to_owned(),
                code: 0,
            });
        }
        Ok(DeviceSnapshot {
            devices: self.devices.clone(),
            dropped_notifications: self.dropped,
        })
    }

    fn poll_changes(&mut self, max: usize) -> Vec<DeviceChange> {
        let take = max.min(self.queue.len());
        self.queue.drain(..take).collect()
    }
}

impl fmt::Display for MockDeviceSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "mock({} devices)", self.devices.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str) -> DeviceRecord {
        DeviceRecord::with_class(id, "Mouse", "USB", true)
    }

    #[test]
    fn plugging_a_device_queues_its_arrival() {
        let mut source = MockDeviceSource::new();
        source.plug(device("USB\\VID_1&PID_2\\A"));
        let changes = source.poll_changes(10);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].kind, ChangeKind::Arrived);
        assert_eq!(changes[0].instance_id, "usb\\vid_1&pid_2\\a");
    }

    #[test]
    fn the_queue_is_bounded_and_reports_what_it_dropped() {
        let mut source = MockDeviceSource::new();
        for index in 0..MOCK_QUEUE_CAPACITY + 10 {
            source.change(&format!("USB\\{index}"));
        }
        assert_eq!(source.dropped(), 10);
        assert_eq!(source.poll_changes(10_000).len(), MOCK_QUEUE_CAPACITY);
    }

    #[test]
    fn polling_respects_the_maximum() {
        let mut source = MockDeviceSource::new();
        for index in 0..5 {
            source.change(&format!("USB\\{index}"));
        }
        assert_eq!(source.poll_changes(2).len(), 2);
        assert_eq!(source.poll_changes(10).len(), 3);
    }

    #[test]
    fn a_silent_disappearance_leaves_the_enumeration_without_a_notification() {
        let mut source = MockDeviceSource::with_devices(vec![device("USB\\A")]);
        source.vanish_silently("USB\\A");
        assert!(source.poll_changes(10).is_empty());
        assert!(source.snapshot().expect("snapshot").devices.is_empty());
    }

    #[test]
    fn a_scripted_failure_is_reported_once() {
        let mut source = MockDeviceSource::new();
        source.fail_next_snapshot();
        assert!(source.snapshot().is_err());
        assert!(source.snapshot().is_ok());
    }
}
