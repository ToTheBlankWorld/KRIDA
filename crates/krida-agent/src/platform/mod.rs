//! The platform boundary.
//!
//! Everything the agent needs from the operating system is behind
//! [`DeviceSource`] and [`DeviceEvents`]. That boundary exists because the
//! Windows device tree can only be observed on Windows with hardware attached,
//! while the logic that consumes it must be testable everywhere. It also keeps
//! the `unsafe` that SetupAPI requires inside one module instead of spreading
//! it through the agent.
//!
//! The trait is deliberately small and pull-oriented: the agent asks for a
//! snapshot, and asks for the next batch of change notifications. Neither call
//! may block indefinitely, because both are driven from one loop that must also
//! service the outbox and shutdown.

use std::fmt;

use krida_core::inventory::DeviceRecord;

use crate::error::PlatformError;

pub mod dpapi;
pub mod mock;
pub mod service_host;

#[cfg(windows)]
pub mod windows;

/// What kind of change the platform reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// A device appeared.
    Arrived,
    /// A device left.
    Removed,
    /// A device changed state, for example a port disabling its power.
    Changed,
}

impl ChangeKind {
    /// Stable label used in structured logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Arrived => "arrived",
            Self::Removed => "removed",
            Self::Changed => "changed",
        }
    }
}

/// One device tree notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceChange {
    /// Normalised (lowercase) device instance identifier.
    pub instance_id: String,
    /// What happened.
    pub kind: ChangeKind,
}

impl fmt::Display for DeviceChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.kind.as_str(), self.instance_id)
    }
}

/// The complete set of devices the platform currently reports.
///
/// A snapshot is the agent's only source of truth about presence. Notifications
/// tell it when to take a new one; they never tell it what is present, because a
/// notification carries no information about the devices whose events were
/// dropped while the queue was full.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceSnapshot {
    /// Every device the platform reported, in enumeration order.
    pub devices: Vec<DeviceRecord>,
    /// How many notifications had to be discarded because the queue between
    /// the platform callback and the agent was full.
    ///
    /// Reported rather than hidden: dropped notifications mean the snapshot
    /// drives presence, and an operator diagnosing a missed arrival needs to
    /// know that the platform overloaded us instead of concluding the rule
    /// was wrong.
    pub dropped_notifications: u64,
}

/// The platform's device tree.
pub trait DeviceSource: Send + fmt::Debug {
    /// Describes the source for logs, for example `windows-setupapi`.
    fn name(&self) -> &'static str;

    /// Returns the current state of the device tree.
    ///
    /// # Errors
    ///
    /// Returns [`PlatformError`] when the platform refuses to enumerate. The
    /// caller must treat this as "unknown", never as "no devices": an empty
    /// snapshot is how the platform says the machine has no peripherals.
    fn snapshot(&mut self) -> Result<DeviceSnapshot, PlatformError>;

    /// Returns notifications queued since the previous call, without blocking.
    ///
    /// The returned vector is bounded by the queue capacity.
    fn poll_changes(&mut self, max: usize) -> Vec<DeviceChange>;
}

/// Forwards to the inner source.
///
/// [`native_source`] returns a boxed source, and the monitor is generic over the
/// source so tests can script a mock. Without this, everything that receives a
/// source from `native_source` — the probe, the service in Stage 03 — could not
/// hand it to the monitor without knowing the concrete platform type.
impl DeviceSource for Box<dyn DeviceSource> {
    fn name(&self) -> &'static str {
        self.as_ref().name()
    }

    fn snapshot(&mut self) -> Result<DeviceSnapshot, PlatformError> {
        self.as_mut().snapshot()
    }

    fn poll_changes(&mut self, max: usize) -> Vec<DeviceChange> {
        self.as_mut().poll_changes(max)
    }
}

/// Returns the platform source for the host, when one exists.
///
/// # Errors
///
/// Returns [`PlatformError::Unavailable`] on a host without a device tree
/// implementation. The agent binary treats that as fatal at start-up rather
/// than running blind and reporting an empty machine.
pub fn native_source() -> Result<Box<dyn DeviceSource>, PlatformError> {
    #[cfg(windows)]
    {
        windows::WindowsDeviceSource::open().map(|source| Box::new(source) as Box<dyn DeviceSource>)
    }
    #[cfg(not(windows))]
    {
        Err(PlatformError::Unavailable)
    }
}
