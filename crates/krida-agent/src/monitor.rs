//! The device monitoring loop, independent of Windows.
//!
//! [`Monitor`] joins the three pieces that decide what the agent reports:
//!
//! - a [`DeviceSource`] supplies enumerations and change notifications;
//! - [`inventory::assemble`](crate::inventory::assemble) collapses raw nodes
//!   into physical peripherals;
//! - [`PresenceTracker`] applies the settle windows and removal debounces that
//!   keep a driver restart from looking like a theft.
//!
//! Keeping the loop free of Win32 is what makes it testable: the whole pipeline
//! runs against [`MockDeviceSource`](crate::platform::mock::MockDeviceSource) on
//! any host. A passing test here proves the pipeline, never the driver-facing
//! behaviour — that needs the Windows source and real hardware.
//!
//! ## What drives an enumeration
//!
//! Notifications tell the agent *that* something changed, never *what* is
//! present: a notification carries one instance identifier and says nothing
//! about the devices whose notifications were dropped while the queue was full.
//! Every notification therefore triggers a fresh enumeration, and presence is
//! decided from that snapshot. A slow periodic resync catches the case where a
//! notification is lost entirely; it is measured in minutes, not milliseconds.

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use krida_core::device::{DeviceCategory, DeviceSnapshot};
use krida_core::presence::{
    PresenceAction, PresenceSummary, PresenceTiming, PresenceTracker, RemovalReason,
};
use tracing::{debug, warn};

use crate::error::PlatformError;
use crate::inventory::{Inventory, InventoryEntry, assemble};
use crate::platform::DeviceSnapshot as PlatformSnapshot;
use crate::platform::{ChangeKind, DeviceSource};

/// Default interval between blanket reconciliations.
///
/// A device change is normally reported within milliseconds by the driver
/// callback. This interval exists only for the case where that notification is
/// lost, and is deliberately long: a venue PC changes its device tree a handful
/// of times an hour, so a minute is two orders of magnitude more often than the
/// event rate and still costs one enumeration per minute when nothing happened.
pub const DEFAULT_RESYNC_INTERVAL: Duration = Duration::from_secs(60);

/// Maximum notifications consumed in one step.
///
/// Bounded so a driver burst cannot keep one iteration of the agent loop busy
/// while the timers behind it fall behind.
pub const MAX_NOTIFICATIONS_PER_STEP: usize = 128;

/// What the monitor observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorEventKind {
    /// The peripheral is confirmed present.
    Arrived,
    /// The peripheral is confirmed gone.
    Removed,
}

/// One presence decision, ready to be turned into a protocol event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorEvent {
    /// What happened.
    pub kind: MonitorEventKind,
    /// The peripheral, as the dashboard will display it.
    pub device: DeviceSnapshot,
    /// When the decision was made.
    pub at: DateTime<Utc>,
    /// Why a removal was decided, when this is a removal.
    pub reason: Option<RemovalReason>,
}

/// The result of one iteration of the monitor.
#[derive(Debug)]
pub struct MonitorStep {
    /// Presence decisions that became due in this iteration.
    pub events: Vec<MonitorEvent>,
    /// Whether an enumeration was performed.
    pub resynced: bool,
    /// Notifications the platform delivered in this iteration.
    ///
    /// A count, not the events themselves: the monitor has already acted on
    /// them, and this exists so a probe or a log line can distinguish "Windows
    /// said nothing" from "Windows said something and the snapshot disagreed".
    pub notifications: usize,
    /// The enumeration failed; the previous inventory is still in force.
    pub snapshot_error: Option<PlatformError>,
    /// Notifications the platform dropped because its queue was full.
    pub dropped_notifications: u64,
}

/// Watches the device tree for one machine.
#[derive(Debug)]
pub struct Monitor<S: DeviceSource> {
    source: S,
    tracker: PresenceTracker,
    inventory: Inventory,
    /// Last known view of each peripheral. Removals are described from here,
    /// because the entry is gone from the new inventory by the time the removal
    /// is decided.
    ///
    /// Entries are dropped when their removal is reported. A device that
    /// disappears before it ever settled keeps its view until that key is seen
    /// again, which is bounded by the number of distinct peripherals the
    /// machine has ever had and therefore tiny.
    snapshots: BTreeMap<String, DeviceSnapshot>,
    last_snapshot_at: Option<DateTime<Utc>>,
    resync_interval: Duration,
    dropped_notifications: u64,
}

impl<S: DeviceSource> Monitor<S> {
    /// Opens the source, takes the first enumeration and starts tracking.
    ///
    /// # Errors
    ///
    /// Returns [`PlatformError`] when the initial enumeration fails. The agent
    /// treats that as fatal at start-up rather than reporting a machine with
    /// no peripherals.
    pub fn open(
        source: S,
        timing: PresenceTiming,
        resync_interval: Duration,
        now: DateTime<Utc>,
    ) -> Result<Self, PlatformError> {
        let mut monitor = Self {
            source,
            tracker: PresenceTracker::new(timing),
            inventory: Inventory::default(),
            snapshots: BTreeMap::new(),
            last_snapshot_at: None,
            resync_interval,
            dropped_notifications: 0,
        };
        let snapshot = monitor.source.snapshot()?;
        // The first enumeration can only stage devices: the arrival settle has
        // not elapsed yet, which is the point. Its actions are discarded, not
        // dropped — nothing can be confirmed at the instant of start-up.
        let _ = monitor.apply_snapshot(&snapshot, now);
        Ok(monitor)
    }

    /// Opens with the production timing and resync interval.
    ///
    /// # Errors
    ///
    /// As [`Monitor::open`].
    pub fn with_defaults(source: S, now: DateTime<Utc>) -> Result<Self, PlatformError> {
        Self::open(
            source,
            PresenceTiming::default(),
            DEFAULT_RESYNC_INTERVAL,
            now,
        )
    }

    /// Consumes pending notifications, reconciles if needed, and returns the
    /// decisions that are due.
    ///
    /// Never blocks: a caller in an event loop can invoke it every second and
    /// rely on the tracker's clock for the settle windows.
    pub fn step(&mut self, now: DateTime<Utc>) -> MonitorStep {
        let mut resync = self
            .last_snapshot_at
            .is_none_or(|last| elapsed(now, last) >= self.resync_interval);

        let changes = self.source.poll_changes(MAX_NOTIFICATIONS_PER_STEP);
        for change in &changes {
            match change.kind {
                ChangeKind::Removed => {
                    if let Some(entry) = self.inventory.entry_for_instance(&change.instance_id) {
                        // An authoritative notification: the debounce still
                        // applies, but the longer silent grace does not.
                        self.tracker.notified_removal(&entry.key, now);
                    } else {
                        // Normal, not a defect: the interface subscription
                        // reports one departure per interface, and an interface
                        // link names a function stack (`usbstor\…`, a HID
                        // collection) that is deliberately not its own
                        // peripheral. The snapshot that follows decides.
                        debug!(
                            instance_id = %change.instance_id,
                            "removal notification for an instance no peripheral owns"
                        );
                    }
                    resync = true;
                }
                ChangeKind::Arrived | ChangeKind::Changed => resync = true,
            }
        }

        let (actions, snapshot_error) = if resync {
            match self.source.snapshot() {
                Ok(snapshot) => (self.apply_snapshot(&snapshot, now), None),
                Err(error) => {
                    // The platform refused to enumerate. That means "unknown",
                    // never "no devices": keeping the previous inventory is the
                    // only safe interpretation. The timer is not advanced, so
                    // the next step retries.
                    (self.tracker.tick(&[], now), Some(error))
                }
            }
        } else {
            (self.tracker.tick(&[], now), None)
        };

        let events = self.events_from(actions, now);
        MonitorStep {
            events,
            resynced: resync,
            notifications: changes.len(),
            snapshot_error,
            dropped_notifications: self.dropped_notifications,
        }
    }

    /// The current peripheral inventory.
    #[must_use]
    pub const fn inventory(&self) -> &Inventory {
        &self.inventory
    }

    /// Presence counts by phase, for the heartbeat.
    #[must_use]
    pub fn summary(&self) -> PresenceSummary {
        self.tracker.summary()
    }

    /// Timing in force.
    #[must_use]
    pub const fn timing(&self) -> PresenceTiming {
        self.tracker.timing()
    }

    /// Applies new presence timings without disturbing tracked state.
    ///
    /// Called by a live configuration reload: phases keep their timestamps, so
    /// a shorter settle window can make an already-staged device arrive and a
    /// longer one delays the decision. Neither restarts a window.
    pub fn set_timing(&mut self, timing: PresenceTiming) {
        self.tracker.set_timing(timing);
    }

    /// The underlying source, for diagnostics and for tests that script it.
    #[must_use]
    pub const fn source(&self) -> &S {
        &self.source
    }

    /// Mutable access to the source, so a test can plug and unplug devices.
    pub const fn source_mut(&mut self) -> &mut S {
        &mut self.source
    }

    /// Replaces the inventory from an enumeration and returns the decisions the
    /// tracker considers due.
    fn apply_snapshot(
        &mut self,
        snapshot: &PlatformSnapshot,
        now: DateTime<Utc>,
    ) -> Vec<PresenceAction> {
        let previous = std::mem::take(&mut self.inventory);
        let inventory = assemble(&snapshot.devices);
        let mut actions = Vec::new();

        for entry in &inventory.entries {
            if let Some(action) = self.tracker.observe(
                &entry.key,
                entry.tier,
                entry.instances.first().map_or("", String::as_str),
                entry.parent.as_deref(),
                now,
            ) {
                actions.push(action);
            }
            self.snapshots.insert(entry.key.clone(), view_of(entry));
        }

        // A device is only absent when the previous enumeration had it and this
        // one does not. Deriving absence from the inventory rather than from
        // the tracker keeps a failed enumeration from looking like an empty
        // machine.
        let absent: Vec<String> = previous
            .keys()
            .into_iter()
            .filter(|key| inventory.get(key).is_none())
            .collect();

        self.inventory = inventory;
        self.last_snapshot_at = Some(now);
        self.dropped_notifications = snapshot.dropped_notifications;

        actions.extend(self.tracker.tick(&absent, now));
        actions
    }

    fn events_from(
        &mut self,
        actions: Vec<PresenceAction>,
        now: DateTime<Utc>,
    ) -> Vec<MonitorEvent> {
        actions
            .into_iter()
            .filter_map(|action| match action {
                PresenceAction::Arrived { key, .. } => {
                    self.snapshots
                        .get(&key)
                        .cloned()
                        .map(|device| MonitorEvent {
                            kind: MonitorEventKind::Arrived,
                            device,
                            at: now,
                            reason: None,
                        })
                }
                PresenceAction::Removed { key, tier, reason } => {
                    let device = self.snapshots.remove(&key).unwrap_or_else(|| {
                        // Should be unreachable: a removal is only decided for
                        // a device that was observed. Report it with the little
                        // that is known rather than dropping the security event.
                        warn!(key = %key, "removal for a peripheral without a snapshot");
                        DeviceSnapshot {
                            key: key.clone(),
                            tier,
                            category: DeviceCategory::Other,
                            name: "Unidentified device".to_owned(),
                            vendor_id: 0,
                            product_id: 0,
                            port: None,
                        }
                    });
                    Some(MonitorEvent {
                        kind: MonitorEventKind::Removed,
                        device,
                        at: now,
                        reason: Some(reason),
                    })
                }
            })
            .collect()
    }
}

/// Builds the dashboard-facing snapshot for an inventory entry.
fn view_of(entry: &InventoryEntry) -> DeviceSnapshot {
    DeviceSnapshot {
        key: entry.key.clone(),
        tier: entry.tier,
        category: entry.category,
        name: entry.name.clone(),
        vendor_id: entry.vendor_id.unwrap_or_default(),
        product_id: entry.product_id.unwrap_or_default(),
        port: entry.port.clone(),
    }
}

/// Elapsed time, never negative.
fn elapsed(now: DateTime<Utc>, since: DateTime<Utc>) -> Duration {
    now.signed_duration_since(since)
        .to_std()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use krida_core::inventory::{
        DeviceProperties, DeviceRecord, PROP_BUS_DESC, PROP_FRIENDLY_NAME, PROP_HARDWARE_IDS,
        PROP_LOCATION_PATHS, PROP_MANUFACTURER, PROP_PARENT,
    };

    use crate::platform::mock::MockDeviceSource;

    fn at(seconds: u64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0)
            .single()
            .expect("valid instant")
            + chrono::Duration::seconds(i64::try_from(seconds).unwrap_or(i64::MAX))
    }

    fn timing() -> PresenceTiming {
        PresenceTiming {
            arrival_settle: Duration::from_secs(2),
            removal_settle: Duration::from_secs(3),

            silent_disappearance_grace: Duration::from_secs(15),
        }
    }

    fn with_props(mut record: DeviceRecord, props: &[(&str, &[&str])]) -> DeviceRecord {
        let mut properties = DeviceProperties::default();
        for (name, values) in props {
            properties.insert(name, values.iter().copied());
        }
        record.properties = properties;
        record
    }

    const MOUSE_INSTANCE: &str = "USB\\VID_046D&PID_C077\\5&2A1B4C3D&0&1";
    const HUB_INSTANCE: &str = "USB\\VID_2109&PID_2813\\5&6C4D2E1F&0&2";
    const HUB_CHILD_INSTANCE: &str = "USB\\VID_046D&PID_C077\\6&3F2E1D0C&0&1";

    fn mouse() -> DeviceRecord {
        with_props(
            DeviceRecord::with_class(MOUSE_INSTANCE, "Mouse", "USB", true),
            &[
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(4)"]),
                (PROP_BUS_DESC, &["G Pro X Superlight"]),
            ],
        )
    }

    fn hub() -> DeviceRecord {
        with_props(
            DeviceRecord::with_class(HUB_INSTANCE, "USB", "USB", true),
            &[
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(2)"]),
                (PROP_BUS_DESC, &["USB2.0 Hub"]),
            ],
        )
    }

    fn mouse_on_hub() -> DeviceRecord {
        with_props(
            DeviceRecord::with_class(HUB_CHILD_INSTANCE, "Mouse", "USB", true),
            &[
                (PROP_LOCATION_PATHS, &["PCIROOT(0)#USB(2)#USB(1)"]),
                (PROP_PARENT, &[HUB_INSTANCE]),
            ],
        )
    }

    fn monitor_with(source: MockDeviceSource, resync: Duration) -> Monitor<MockDeviceSource> {
        Monitor::open(source, timing(), resync, at(0)).expect("initial enumeration")
    }

    #[test]
    fn an_arrival_is_reported_after_the_settle() {
        let mut monitor = monitor_with(
            MockDeviceSource::with_devices(vec![mouse()]),
            Duration::from_secs(3600),
        );
        assert!(monitor.step(at(1)).events.is_empty());
        let step = monitor.step(at(2));
        assert_eq!(step.events.len(), 1);
        assert_eq!(step.events[0].kind, MonitorEventKind::Arrived);
        assert_eq!(step.events[0].device.category, DeviceCategory::Mouse);
        assert_eq!(monitor.summary().present, 1);
        // A steady device produces nothing on later steps.
        assert!(monitor.step(at(50)).events.is_empty());
    }

    #[test]
    fn a_notified_removal_is_reported_after_the_debounce() {
        let mut monitor = monitor_with(
            MockDeviceSource::with_devices(vec![mouse()]),
            Duration::from_secs(3600),
        );
        assert_eq!(monitor.step(at(2)).events.len(), 1);

        monitor.source_mut().unplug(MOUSE_INSTANCE);
        assert!(monitor.step(at(10)).events.is_empty());
        assert!(monitor.step(at(12)).events.is_empty());
        let step = monitor.step(at(13));
        assert_eq!(step.events.len(), 1);
        assert_eq!(step.events[0].kind, MonitorEventKind::Removed);
        assert_eq!(step.events[0].reason, Some(RemovalReason::Notified));
        assert_eq!(step.events[0].device.category, DeviceCategory::Mouse);
        assert_eq!(monitor.summary().present, 0);
    }

    #[test]
    fn a_replug_within_the_debounce_is_not_an_event() {
        let mut monitor = monitor_with(
            MockDeviceSource::with_devices(vec![mouse()]),
            Duration::from_secs(3600),
        );
        monitor.step(at(2));
        monitor.source_mut().unplug(MOUSE_INSTANCE);
        monitor.step(at(10));
        monitor.source_mut().plug(mouse());
        assert!(monitor.step(at(11)).events.is_empty());
        assert!(monitor.step(at(40)).events.is_empty());
        assert_eq!(monitor.summary().present, 1);
    }

    #[test]
    fn a_silent_disappearance_is_reported_after_the_longer_grace() {
        let mut monitor = monitor_with(
            MockDeviceSource::with_devices(vec![mouse()]),
            Duration::from_secs(1),
        );
        monitor.step(at(2));
        // The device leaves the enumeration without a notification.
        monitor.source_mut().vanish_silently(MOUSE_INSTANCE);

        assert!(monitor.step(at(20)).events.is_empty());
        assert_eq!(monitor.summary().lingering, 1);
        assert!(monitor.step(at(34)).events.is_empty());
        let step = monitor.step(at(35));
        assert_eq!(step.events.len(), 1);
        assert_eq!(step.events[0].reason, Some(RemovalReason::Silent));
    }

    #[test]
    fn an_enumeration_failure_does_not_empty_the_inventory() {
        let mut monitor = monitor_with(
            MockDeviceSource::with_devices(vec![mouse()]),
            Duration::from_secs(1),
        );
        monitor.step(at(2));
        monitor.source_mut().fail_next_snapshot();

        let step = monitor.step(at(3));
        assert!(step.snapshot_error.is_some());
        assert!(step.events.is_empty());
        assert_eq!(monitor.inventory().entries.len(), 1);
        assert_eq!(monitor.summary().present, 1);

        // The retry succeeds and nothing was lost in between.
        let step = monitor.step(at(4));
        assert!(step.snapshot_error.is_none());
        assert!(step.events.is_empty());
    }

    #[test]
    fn unplugging_a_hub_reports_the_hub_not_its_child() {
        let mut monitor = monitor_with(
            MockDeviceSource::with_devices(vec![hub(), mouse_on_hub()]),
            Duration::from_secs(3600),
        );
        assert_eq!(monitor.step(at(2)).events.len(), 2);
        let hub_key = monitor
            .inventory()
            .entries
            .iter()
            .find(|entry| entry.category == DeviceCategory::Hub)
            .expect("hub is tracked")
            .key
            .clone();

        monitor.source_mut().unplug(HUB_INSTANCE);
        monitor.source_mut().unplug(HUB_CHILD_INSTANCE);
        assert!(monitor.step(at(10)).events.is_empty());
        let step = monitor.step(at(13));
        assert_eq!(step.events.len(), 1, "{:?}", step.events);
        assert_eq!(step.events[0].device.key, hub_key);
    }

    #[test]
    fn a_receiver_and_its_collection_produce_one_asset() {
        let receiver = with_props(
            DeviceRecord::with_class("USB\\VID_046D&PID_C52B\\5&2A1B4C3D&0&2", "USB", "USB", true),
            &[
                (PROP_FRIENDLY_NAME, &["Logitech USB Receiver"]),
                (PROP_MANUFACTURER, &["Logitech"]),
            ],
        );
        let collection = with_props(
            DeviceRecord::with_class(
                "USB\\VID_046D&PID_C52B&MI_01\\7&1A2B3C4D&0&0001",
                "HIDClass",
                "USB",
                true,
            ),
            &[
                (PROP_HARDWARE_IDS, &["HID_DEVICE_SYSTEM_MOUSE"]),
                (PROP_PARENT, &["USB\\VID_046D&PID_C52B\\5&2A1B4C3D&0&2"]),
            ],
        );
        let mut monitor = monitor_with(
            MockDeviceSource::with_devices(vec![receiver, collection]),
            Duration::from_secs(3600),
        );
        let step = monitor.step(at(2));
        assert_eq!(step.events.len(), 1, "{:?}", step.events);
        assert_eq!(step.events[0].device.category, DeviceCategory::Receiver);
        assert_eq!(monitor.inventory().suppressed_receiver_children, 1);
    }
}
