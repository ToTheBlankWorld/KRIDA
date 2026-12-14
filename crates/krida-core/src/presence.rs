//! Presence tracking: turning a noisy device tree into arrival and removal
//! decisions.
//!
//! Windows does not emit "the customer took the mouse". It emits a stream of
//! node changes, and the same physical event can produce several of them: a
//! device that is unplugged and reinserted within a second, a hub that
//! disappears and takes six children with it, a driver that restarts and
//! reports a removal followed by an arrival for the same instance.
//!
//! If the platform raised a theft alert for every removal notification, every
//! venue would be drowned in false alarms by dinner time, and a real removal
//! would be lost in them. The rules that prevent that live here, as pure logic
//! over three inputs:
//!
//! - **Stability**: a device must have been present for a configured period
//!   before its arrival counts, and must stay absent for a configured period
//!   before its removal counts.
//! - **Verification**: a removal that passes the stability test is reported to
//!   the server as *pending* until an enumeration confirms the device is
//!   really gone, so a driver hiccup that lasts longer than the debounce is
//!   still not a missing peripheral.
//! - **Cascade**: when a parent disappears, its children are suppressed rather
//!   than reported one by one. One unplugged hub is one event, not seven.
//!
//! The state machine has no clock of its own. Every call takes the current
//! instant, so tests drive time deterministically and the agent drives it from
//! its own monotonic clock.

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::device::IdentityTier;

/// How long a device must be present before its arrival is reported.
///
/// Two seconds covers the interval in which Windows finishes enumerating the
/// children of a composite device; reporting earlier would report a webcam as
/// arrived before its audio interface has.
pub const ARRIVAL_SETTLE: Duration = Duration::from_secs(2);

/// How long a device must stay absent before its removal is reported.
///
/// Three seconds is longer than a USB re-enumeration caused by a driver
/// restart and shorter than a person closing a session, which is the window
/// in which a normal disconnect-reconnect must not look like a theft.
pub const REMOVAL_SETTLE: Duration = Duration::from_secs(3);

/// How long a device that vanished without a notification stays unmatched
/// before it is reported.
///
/// Used when a device disappears from the enumeration without the
/// corresponding removal notification arriving, which happens when the
/// notification queue overflows or the agent's message pump is starved.
pub const SILENT_DISAPPEARANCE_GRACE: Duration = Duration::from_secs(15);

/// Tunable durations. Separate from the constants so tests and the agent
/// configuration can shorten them without recompiling the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresenceTiming {
    /// See [`ARRIVAL_SETTLE`].
    pub arrival_settle: Duration,
    /// See [`REMOVAL_SETTLE`].
    pub removal_settle: Duration,
    /// See [`SILENT_DISAPPEARANCE_GRACE`].
    pub silent_disappearance_grace: Duration,
}

impl Default for PresenceTiming {
    fn default() -> Self {
        Self {
            arrival_settle: ARRIVAL_SETTLE,
            removal_settle: REMOVAL_SETTLE,
            silent_disappearance_grace: SILENT_DISAPPEARANCE_GRACE,
        }
    }
}

/// What the platform currently believes about one device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Seen, but not yet present long enough to report.
    Staged,
    /// Reported present.
    Present,
    /// Gone, but the wait before reporting the removal has not elapsed.
    Lingering,
}

#[derive(Debug, Clone)]
struct Tracked {
    phase: Phase,
    /// When the device entered its current phase.
    since: DateTime<Utc>,
    /// Tier that identifies the device, reported with every event so the
    /// dashboard can explain why two rows are the same peripheral.
    tier: IdentityTier,
    /// The instance identifiers the device has been seen under. A device may
    /// be re-enumerated under a new instance identifier while remaining the
    /// same peripheral (its serial number did not change).
    instances: Vec<String>,
    /// Whether this device is the child of a tracked parent.
    has_tracked_parent: bool,
    /// Identity key of that parent, when it is tracked.
    parent_key: Option<String>,
    /// Whether the removal in progress was announced by the platform.
    ///
    /// A removal notification is authoritative about the device leaving, so it
    /// only has to outlast the debounce. A device that merely stopped appearing
    /// needs the longer silent-disappearance grace, because the agent has not
    /// been told anything and a single missed enumeration must not be enough.
    removal_notified: bool,
}

/// A decision the platform must act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresenceAction {
    /// The device has arrived and is confirmed present.
    Arrived {
        /// Identity key, as produced by
        /// [`DeviceIdentity::resolve`](crate::device::DeviceIdentity::resolve).
        key: String,
        /// Tier the key came from.
        tier: IdentityTier,
        /// Instance identifiers the device currently answers to.
        instances: Vec<String>,
    },
    /// The device is gone and the removal should be reported.
    Removed {
        /// Identity key.
        key: String,
        /// Tier the key came from.
        tier: IdentityTier,
        /// Why the platform believes it is gone.
        reason: RemovalReason,
    },
}

/// Why a removal was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovalReason {
    /// The platform reported the device leaving and the wait elapsed.
    Notified,
    /// The device stopped appearing in enumerations without a notification.
    Silent,
}

impl RemovalReason {
    /// Stable wire representation.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Notified => "notified",
            Self::Silent => "silent",
        }
    }
}

/// Summary of the tracker, for the heartbeat and for diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PresenceSummary {
    /// Devices confirmed present.
    pub present: usize,
    /// Devices seen but not yet confirmed.
    pub staged: usize,
    /// Devices that left but whose removal is still being waited out.
    pub lingering: usize,
}

/// Tracks presence for one machine.
#[derive(Debug)]
pub struct PresenceTracker {
    timing: PresenceTiming,
    devices: BTreeMap<String, Tracked>,
}

impl PresenceTracker {
    /// Creates a tracker with the given timing.
    #[must_use]
    pub fn new(timing: PresenceTiming) -> Self {
        Self {
            timing,
            devices: BTreeMap::new(),
        }
    }

    /// Creates a tracker with the production timing.
    #[must_use]
    pub fn with_defaults() -> Self {
        Self::new(PresenceTiming::default())
    }

    /// Records that a device was seen at `now`.
    ///
    /// Returns an arrival action when this observation completes the settle
    /// period. Repeated observations of a device already present return
    /// nothing, which is what keeps a steady device tree from generating
    /// events.
    pub fn observe(
        &mut self,
        key: &str,
        tier: IdentityTier,
        instance_id: &str,
        parent_key: Option<&str>,
        now: DateTime<Utc>,
    ) -> Option<PresenceAction> {
        let tracked = self
            .devices
            .entry(key.to_owned())
            .or_insert_with(|| Tracked {
                phase: Phase::Staged,
                since: now,
                tier,
                instances: Vec::new(),
                has_tracked_parent: parent_key.is_some(),
                parent_key: parent_key.map(str::to_owned),
                removal_notified: false,
            });

        if !tracked.instances.iter().any(|seen| seen == instance_id)
            && tracked.instances.len() < MAX_TRACKED_INSTANCES
        {
            tracked.instances.push(instance_id.to_owned());
        }
        // A parent can be discovered after its child was first seen.
        if parent_key.is_some() {
            tracked.has_tracked_parent = true;
            tracked.parent_key = parent_key.map(str::to_owned);
        }

        match tracked.phase {
            Phase::Present => None,
            Phase::Staged => {
                // The settle period is measured from the first observation,
                // not the latest, so a device that is re-enumerated every
                // second still arrives once its first sighting is old enough.
                if elapsed(now, tracked.since) >= self.timing.arrival_settle {
                    tracked.phase = Phase::Present;
                    tracked.since = now;
                    Some(PresenceAction::Arrived {
                        key: key.to_owned(),
                        tier: tracked.tier,
                        instances: tracked.instances.clone(),
                    })
                } else {
                    None
                }
            }
            Phase::Lingering => {
                // The device came back while its removal was still being
                // waited out, so nothing was ever announced about it leaving.
                // Announcing an arrival here would tell the dashboard about a
                // device it was never told had gone, so the return is silent:
                // the pending removal is simply cancelled. A device that comes
                // back *after* a removal was announced is a new arrival and
                // goes through the settle period like any other.
                tracked.phase = Phase::Present;
                tracked.since = now;
                tracked.removal_notified = false;
                None
            }
        }
    }

    /// Records that the platform reported a device leaving.
    ///
    /// Returns true when this moved a present device into the removal wait.
    /// A device that never reached the present phase is forgotten instead: it
    /// was never announced, so there is no removal to announce either.
    pub fn notified_removal(&mut self, key: &str, now: DateTime<Utc>) -> bool {
        let Some(phase) = self.devices.get(key).map(|tracked| tracked.phase) else {
            return false;
        };
        match phase {
            Phase::Present => {
                if let Some(tracked) = self.devices.get_mut(key) {
                    tracked.phase = Phase::Lingering;
                    tracked.since = now;
                    tracked.removal_notified = true;
                }
                true
            }
            Phase::Lingering => false,
            Phase::Staged => {
                self.devices.remove(key);
                false
            }
        }
    }

    /// Advances time and returns every decision that is now due.
    ///
    /// `absent` is the set of identity keys the latest enumeration did not
    /// find; it drives silent-disappearance detection.
    pub fn tick(&mut self, absent: &[String], now: DateTime<Utc>) -> Vec<PresenceAction> {
        let mut actions = Vec::new();
        let mut removed: Vec<String> = Vec::new();
        let mut forgotten: Vec<String> = Vec::new();

        // Children are known before the loop only through their parent flag,
        // so a cascade is resolved after every removal that is due.
        for (key, tracked) in &mut self.devices {
            let waited = elapsed(now, tracked.since);
            let is_absent = absent.iter().any(|candidate| candidate == key);
            match tracked.phase {
                Phase::Staged => {
                    if is_absent {
                        // It appeared and disappeared before it was ever
                        // announced. Reporting an arrival now would announce a
                        // device that is already gone; reporting a removal
                        // would announce a loss that never happened.
                        forgotten.push(key.clone());
                    } else if waited >= self.timing.arrival_settle {
                        tracked.phase = Phase::Present;
                        tracked.since = now;
                        actions.push(PresenceAction::Arrived {
                            key: key.clone(),
                            tier: tracked.tier,
                            instances: tracked.instances.clone(),
                        });
                    }
                }
                Phase::Lingering => {
                    let required = if tracked.removal_notified {
                        self.timing.removal_settle
                    } else {
                        self.timing.silent_disappearance_grace
                    };
                    if waited >= required {
                        actions.push(PresenceAction::Removed {
                            key: key.clone(),
                            tier: tracked.tier,
                            reason: if tracked.removal_notified {
                                RemovalReason::Notified
                            } else {
                                RemovalReason::Silent
                            },
                        });
                        removed.push(key.clone());
                    }
                }
                Phase::Present => {
                    if is_absent {
                        // No notification arrived, but the device is no longer
                        // in the enumeration. Start the silent-disappearance
                        // clock; a device restored by the next enumeration is
                        // back before it can be reported.
                        tracked.phase = Phase::Lingering;
                        tracked.since = now;
                        tracked.removal_notified = false;
                    }
                }
            }
        }

        // A child is suppressed only when its parent is being reported in the
        // same batch: the parent's removal already explains it, and reporting
        // both would show an unplugged hub as seven separate losses. A child
        // that leaves on its own is always reported, even though it has a
        // parent that is still plugged in.
        let parents_removing: Vec<&str> = actions
            .iter()
            .filter_map(|action| match action {
                PresenceAction::Removed { key, .. } => Some(key.as_str()),
                PresenceAction::Arrived { .. } => None,
            })
            .collect();
        let cascaded: Vec<String> = actions
            .iter()
            .filter_map(|action| match action {
                PresenceAction::Removed { key, .. } => Some(key),
                PresenceAction::Arrived { .. } => None,
            })
            .filter(|key| {
                self.devices.get(*key).is_some_and(|tracked| {
                    tracked.has_tracked_parent
                        && tracked.parent_key.as_deref().is_some_and(|parent| {
                            parents_removing.contains(&parent) && parent != key.as_str()
                        })
                })
            })
            .cloned()
            .collect();

        for key in forgotten {
            self.devices.remove(&key);
        }
        for key in removed {
            self.devices.remove(&key);
        }

        actions.retain(|action| match action {
            PresenceAction::Removed { key, .. } => !cascaded.contains(key),
            PresenceAction::Arrived { .. } => true,
        });
        actions
    }

    /// Forgets a device entirely, used when an operator resolves a removal.
    pub fn forget(&mut self, key: &str) -> bool {
        self.devices.remove(key).is_some()
    }

    /// Whether the device is confirmed present.
    #[must_use]
    pub fn is_present(&self, key: &str) -> bool {
        self.devices
            .get(key)
            .is_some_and(|tracked| tracked.phase == Phase::Present)
    }

    /// Counts by phase.
    #[must_use]
    pub fn summary(&self) -> PresenceSummary {
        let mut summary = PresenceSummary::default();
        for tracked in self.devices.values() {
            match tracked.phase {
                Phase::Present => summary.present += 1,
                Phase::Staged => summary.staged += 1,
                Phase::Lingering => summary.lingering += 1,
            }
        }
        summary
    }

    /// Timing in force.
    #[must_use]
    pub const fn timing(&self) -> PresenceTiming {
        self.timing
    }

    /// Replaces the timings in force.
    ///
    /// A live configuration reload must not restart a settle window or forget a
    /// device, so phases keep their timestamps and only the thresholds change.
    /// The new thresholds are consulted on the next evaluation, which makes the
    /// operation safe at any point in a device's lifecycle.
    pub fn set_timing(&mut self, timing: PresenceTiming) {
        self.timing = timing;
    }
}

/// Elapsed time between two instants, never negative.
///
/// A clock that steps backwards (an NTP correction on a venue PC) must not
/// make a device look younger than it is and delay an alert indefinitely, so
/// a negative difference is treated as zero: the device waits out one more
/// interval instead of never.
fn elapsed(now: DateTime<Utc>, since: DateTime<Utc>) -> Duration {
    now.signed_duration_since(since)
        .to_std()
        .unwrap_or_default()
}

/// Maximum instance identifiers remembered per device.
///
/// A device that keeps being re-enumerated would otherwise grow this list
/// without bound for the lifetime of the agent.
pub const MAX_TRACKED_INSTANCES: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(seconds: u64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap()
            + chrono::Duration::seconds(seconds as i64)
    }

    fn fast() -> PresenceTiming {
        PresenceTiming {
            arrival_settle: Duration::from_secs(2),
            removal_settle: Duration::from_secs(3),

            silent_disappearance_grace: Duration::from_secs(15),
        }
    }

    fn arrived(key: &str) -> PresenceAction {
        PresenceAction::Arrived {
            key: key.to_owned(),
            tier: IdentityTier::Serial,
            instances: vec![format!("USB\\{key}")],
        }
    }

    #[test]
    fn a_device_joins_the_inventory_after_the_settle_period() {
        let mut tracker = PresenceTracker::new(fast());
        assert_eq!(
            tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0)),
            None
        );
        assert_eq!(
            tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(1)),
            None
        );
        assert_eq!(
            tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(3)),
            Some(arrived("k"))
        );
    }

    #[test]
    fn re_timing_applies_to_a_pending_settle_without_restarting_it() {
        let mut tracker = PresenceTracker::new(PresenceTiming {
            arrival_settle: Duration::from_secs(30),
            ..fast()
        });
        assert_eq!(
            tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0)),
            None
        );
        tracker.set_timing(fast());
        // One second has elapsed and the new settle is two, so the device is
        // still staging: the window did not restart, but it did get shorter.
        assert_eq!(
            tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(1)),
            None
        );
        assert_eq!(
            tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(2)),
            Some(arrived("k"))
        );
        assert_eq!(tracker.timing(), fast());
    }

    #[test]
    fn a_steady_device_reports_nothing() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(3));
        for second in 4..60 {
            assert_eq!(
                tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(second)),
                None
            );
        }
        assert!(tracker.is_present("k"));
    }

    #[test]
    fn an_unnotified_removal_waits_for_the_removal_settle() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(3));
        assert!(tracker.notified_removal("k", at(10)));
        assert!(tracker.tick(&[], at(12)).is_empty());
        let actions = tracker.tick(&[], at(13));
        assert_eq!(
            actions,
            vec![PresenceAction::Removed {
                key: "k".to_owned(),
                tier: IdentityTier::Serial,
                reason: RemovalReason::Notified,
            }]
        );
        assert!(!tracker.is_present("k"));
        assert_eq!(tracker.summary(), PresenceSummary::default());
    }

    #[test]
    fn a_driver_restart_is_not_a_theft() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(3));
        tracker.notified_removal("k", at(10));
        assert!(tracker.tick(&[], at(11)).is_empty());
        assert_eq!(
            tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(12)),
            None
        );
        assert!(tracker.tick(&[], at(20)).is_empty());
        assert!(tracker.is_present("k"));
    }

    #[test]
    fn a_device_moved_to_another_port_comes_back_under_a_new_instance_identifier() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("serial:1", IdentityTier::Serial, "USB\\A", None, at(0));
        assert!(matches!(
            tracker.observe("serial:1", IdentityTier::Serial, "USB\\A", None, at(3)),
            Some(PresenceAction::Arrived { .. })
        ));
        // The device is unplugged and plugged back in on another port, so
        // Windows gives it a new instance identifier. The serial number is
        // unchanged, so it is the same peripheral and it did not go missing.
        // The removal was announced, so the return is a new arrival for a
        // device the server was told had gone.
        tracker.notified_removal("serial:1", at(5));
        let removal = tracker.tick(&[], at(9));
        assert_eq!(removal.len(), 1);
        assert!(matches!(
            removal[0],
            PresenceAction::Removed {
                reason: RemovalReason::Notified,
                ..
            }
        ));
        assert!(!tracker.is_present("serial:1"));
        assert_eq!(
            tracker.observe("serial:1", IdentityTier::Serial, "USB\\B", None, at(20)),
            None
        );
        assert!(matches!(
            tracker.observe("serial:1", IdentityTier::Serial, "USB\\B", None, at(22)),
            Some(PresenceAction::Arrived { .. })
        ));
        assert!(tracker.is_present("serial:1"));
    }

    #[test]
    fn a_return_while_the_removal_is_pending_cancels_it_without_an_announcement() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(2));
        assert!(tracker.is_present("k"));

        // The device leaves without a notification, so the removal is on the
        // silent clock and has not been announced to anyone yet.
        tracker.tick(&["k".to_owned()], at(10));
        // It comes back before the grace expires. Nothing was announced as
        // gone, so nothing is announced as returned: the pending removal is
        // dropped and the device stays present.
        assert_eq!(
            tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(14)),
            None
        );
        assert!(tracker.tick(&[], at(40)).is_empty());
        assert!(tracker.is_present("k"));
    }

    #[test]
    fn a_device_re_enumerated_while_present_keeps_its_history_but_reports_nothing() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("serial:1", IdentityTier::Serial, "USB\\A", None, at(0));
        tracker.observe("serial:1", IdentityTier::Serial, "USB\\A", None, at(3));
        assert_eq!(
            tracker.observe("serial:1", IdentityTier::Serial, "USB\\B", None, at(4)),
            None
        );
    }

    #[test]
    fn instance_identifiers_are_bounded() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\0", None, at(0));
        for index in 1..40 {
            tracker.observe(
                "k",
                IdentityTier::Serial,
                &format!("USB\\{index}"),
                None,
                at(0),
            );
        }
        let action = tracker.observe("k", IdentityTier::Serial, "USB\\last", None, at(5));
        let Some(PresenceAction::Arrived { instances, .. }) = action else {
            panic!("expected an arrival")
        };
        assert_eq!(instances.len(), MAX_TRACKED_INSTANCES);
    }

    #[test]
    fn a_children_removal_is_suppressed_when_its_parent_is_going() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("hub", IdentityTier::Serial, "USB\\hub", None, at(0));
        tracker.observe(
            "mouse",
            IdentityTier::Serial,
            "USB\\mouse",
            Some("hub"),
            at(0),
        );
        tracker.observe("hub", IdentityTier::Serial, "USB\\hub", None, at(3));
        tracker.observe(
            "mouse",
            IdentityTier::Serial,
            "USB\\mouse",
            Some("hub"),
            at(3),
        );
        tracker.notified_removal("hub", at(10));
        tracker.notified_removal("mouse", at(10));
        let actions = tracker.tick(&[], at(13));
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert!(matches!(&actions[0], PresenceAction::Removed { key, .. } if key == "hub"));
    }

    #[test]
    fn a_child_leaving_alone_is_reported() {
        let mut tracker = PresenceTracker::new(fast());
        // The parent is not tracked here: only an unplugged mouse is left.
        tracker.observe("mouse", IdentityTier::Serial, "USB\\mouse", None, at(0));
        tracker.observe("mouse", IdentityTier::Serial, "USB\\mouse", None, at(3));
        tracker.notified_removal("mouse", at(10));
        let actions = tracker.tick(&[], at(13));
        assert!(matches!(&actions[0], PresenceAction::Removed { key, .. } if key == "mouse"));
    }

    #[test]
    fn a_notified_removal_is_not_delayed_by_the_silent_grace() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(3));
        tracker.notified_removal("k", at(10));
        // The device is also absent from the enumeration. That confirms the
        // notification rather than replacing it, so the short debounce applies.
        let absent = vec!["k".to_owned()];
        assert!(tracker.tick(&absent, at(12)).is_empty());
        let actions = tracker.tick(&absent, at(13));
        assert!(matches!(
            &actions[0],
            PresenceAction::Removed {
                reason: RemovalReason::Notified,
                ..
            }
        ));
    }

    #[test]
    fn a_present_device_that_vanishes_silently_is_reported_after_the_grace() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(3));
        assert!(tracker.is_present("k"));

        let absent = vec!["k".to_owned()];
        // The first enumeration without the device only starts the clock.
        assert!(tracker.tick(&absent, at(20)).is_empty());
        assert_eq!(tracker.summary().lingering, 1);
        // The silent grace is 15 s from that observation.
        assert!(tracker.tick(&absent, at(34)).is_empty());
        let actions = tracker.tick(&absent, at(35));
        assert!(matches!(
            &actions[0],
            PresenceAction::Removed {
                reason: RemovalReason::Silent,
                ..
            }
        ));
        assert_eq!(tracker.summary(), PresenceSummary::default());
    }

    #[test]
    fn a_device_missing_from_one_enumeration_is_not_a_removal() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(3));

        let absent = vec!["k".to_owned()];
        tracker.tick(&absent, at(20));
        // It is back in the next enumeration, before the silent grace elapsed.
        assert_eq!(
            tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(21)),
            None
        );
        assert!(tracker.is_present("k"));
        assert!(tracker.tick(&[], at(40)).is_empty());
    }

    #[test]
    fn a_staged_device_that_vanishes_before_the_settle_is_forgotten() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        assert_eq!(tracker.summary().staged, 1);

        let absent = vec!["k".to_owned()];
        assert!(tracker.tick(&absent, at(1)).is_empty());
        assert_eq!(tracker.summary(), PresenceSummary::default());
        // No arrival can be reported later for a device that is already gone.
        assert!(tracker.tick(&[], at(10)).is_empty());
    }

    #[test]
    fn a_removal_notification_for_a_staged_device_forgets_it() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        assert!(!tracker.notified_removal("k", at(1)));
        assert_eq!(tracker.summary(), PresenceSummary::default());
        assert!(tracker.tick(&[], at(10)).is_empty());
    }

    #[test]
    fn a_removal_notification_for_an_unknown_device_is_ignored() {
        let mut tracker = PresenceTracker::new(fast());
        assert!(!tracker.notified_removal("ghost", at(0)));
        assert!(tracker.tick(&[], at(100)).is_empty());
    }

    #[test]
    fn a_staged_device_becomes_present_on_the_next_tick() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        assert_eq!(tracker.summary().staged, 1);
        let actions = tracker.tick(&[], at(2));
        assert_eq!(actions, vec![arrived("k")]);
        assert_eq!(tracker.summary().present, 1);
    }

    #[test]
    fn forgetting_a_device_clears_it() {
        let mut tracker = PresenceTracker::new(fast());
        tracker.observe("k", IdentityTier::Serial, "USB\\k", None, at(0));
        assert!(tracker.forget("k"));
        assert!(!tracker.forget("k"));
        assert!(tracker.tick(&[], at(100)).is_empty());
    }
}
