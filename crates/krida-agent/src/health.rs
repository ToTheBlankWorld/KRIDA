//! Host health sampling.
//!
//! The heartbeat protocol carries only a few fields today; the richer sample
//! exists so an operator can answer "was this PC paging, was the disk full, had
//! it just rebooted" from the machine itself rather than guessing from missing
//! events. It is also the basis for the local `outbox_full` condition: the
//! snapshot records whether the queue is over its cap and protecting security
//! events, and the transport reports that on the next successful heartbeat.
//!
//! Sampling is deliberately cheap and runs on the agent loop, not on a
//! dedicated polling thread: one `sysinfo` refresh per configured interval
//! costs milliseconds, and a gaming machine should not pay for a metrics
//! daemon.

use std::fs;
use std::path::Path;

use krida_core::protocol::HealthSample;
use serde::{Deserialize, Serialize};
use sysinfo::{Disks, System};
use time::OffsetDateTime;

use crate::config::write_atomic;
use crate::error::AgentError;

/// One disk as reported by the operating system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskHealth {
    /// Mount point or drive letter.
    pub mount: String,
    /// Total capacity in bytes.
    pub total_bytes: u64,
    /// Space available to the service account in bytes.
    pub available_bytes: u64,
}

/// A point-in-time view of the machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthSnapshot {
    /// When the sample was taken.
    #[serde(with = "krida_core::timestamp::rfc3339")]
    pub sampled_at: OffsetDateTime,
    /// Total CPU utilisation since the previous sample, in percent.
    pub cpu_percent: f32,
    /// Resident memory in use, in bytes.
    pub memory_used_bytes: u64,
    /// Installed memory in bytes.
    pub memory_total_bytes: u64,
    /// Per-disk capacity.
    pub disks: Vec<DiskHealth>,
    /// Sum of all disk capacities.
    pub disk_total_bytes: u64,
    /// Sum of all free space.
    pub disk_available_bytes: u64,
    /// Seconds since the operating system booted.
    pub uptime_secs: u64,
    /// Operating system name.
    pub os_name: String,
    /// Operating system version.
    pub os_version: String,
    /// Machine hostname.
    pub host_name: String,
    /// Agent build version.
    pub agent_version: String,
    /// Peripherals the agent currently reports.
    pub device_count: usize,
    /// Events waiting in the outbox.
    pub outbox_depth: usize,
    /// The outbox is over its cap and holding protected events.
    pub outbox_overflow: bool,
}

impl HealthSnapshot {
    /// The subset of this snapshot the heartbeat carries to the server.
    ///
    /// The local file keeps per-disk detail, hostname and outbox state for the
    /// operator standing at the machine; the wire sample is only the series the
    /// dashboard plots. Sending the rest would be history the server does not
    /// store and bytes a venue LAN does not need to carry every minute.
    #[must_use]
    pub fn to_wire_sample(&self) -> HealthSample {
        HealthSample {
            sampled_at: self.sampled_at,
            cpu_percent: self.cpu_percent,
            memory_used_bytes: self.memory_used_bytes,
            memory_total_bytes: self.memory_total_bytes,
            disk_total_bytes: self.disk_total_bytes,
            disk_available_bytes: self.disk_available_bytes,
        }
    }

    /// Percentage of disk space still free, or `None` when the machine reports
    /// no disks.
    // Precision loss and truncation are irrelevant for a percentage in a
    // health report; the value is informational and bounded by construction.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    #[must_use]
    pub fn disk_free_percent(&self) -> Option<f32> {
        if self.disk_total_bytes == 0 {
            return None;
        }
        let percent = (self.disk_available_bytes as f64 / self.disk_total_bytes as f64) * 100.0;
        Some(percent as f32)
    }
}

/// Reusable sampler. `sysinfo` computes CPU usage as a delta, so the same
/// instance must be refreshed rather than recreated for each sample.
pub struct HealthSampler {
    system: System,
    disks: Disks,
}

impl std::fmt::Debug for HealthSampler {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HealthSampler")
            .finish_non_exhaustive()
    }
}

impl HealthSampler {
    /// Creates a sampler and primes the CPU counters.
    ///
    /// The first `sysinfo` CPU reading after construction is a baseline, not a
    /// measurement; the runtime's first real sample happens one interval later.
    #[must_use]
    pub fn new() -> Self {
        let mut system = System::new();
        system.refresh_cpu_usage();
        let mut disks = Disks::new_with_refreshed_list();
        disks.refresh(true);
        Self { system, disks }
    }

    /// Takes a sample.
    #[must_use]
    pub fn sample(
        &mut self,
        now: OffsetDateTime,
        device_count: usize,
        outbox_depth: usize,
        outbox_overflow: bool,
    ) -> HealthSnapshot {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.disks.refresh(true);

        let disks: Vec<DiskHealth> = self
            .disks
            .iter()
            .map(|disk| DiskHealth {
                mount: disk.mount_point().to_string_lossy().into_owned(),
                total_bytes: disk.total_space(),
                available_bytes: disk.available_space(),
            })
            .collect();

        let disk_total_bytes = disks.iter().map(|disk| disk.total_bytes).sum();
        let disk_available_bytes = disks.iter().map(|disk| disk.available_bytes).sum();

        HealthSnapshot {
            sampled_at: now,
            cpu_percent: self.system.global_cpu_usage(),
            memory_used_bytes: self.system.used_memory(),
            memory_total_bytes: self.system.total_memory(),
            disks,
            disk_total_bytes,
            disk_available_bytes,
            uptime_secs: System::uptime(),
            os_name: System::name().unwrap_or_else(|| "unknown".to_owned()),
            os_version: System::os_version().unwrap_or_else(|| "unknown".to_owned()),
            host_name: System::host_name().unwrap_or_else(|| "unknown".to_owned()),
            agent_version: env!("CARGO_PKG_VERSION").to_owned(),
            device_count,
            outbox_depth,
            outbox_overflow,
        }
    }
}

impl Default for HealthSampler {
    fn default() -> Self {
        Self::new()
    }
}

/// Writes a snapshot atomically so a reader never sees half a document.
///
/// # Errors
///
/// Returns [`AgentError::Encoding`] when the snapshot cannot be serialised and
/// [`AgentError::Io`] when the file cannot be written.
pub fn write_snapshot(path: &Path, snapshot: &HealthSnapshot) -> Result<(), AgentError> {
    let bytes = serde_json::to_vec_pretty(snapshot)?;
    write_atomic(path, &bytes)?;
    Ok(())
}

/// Reads the last snapshot, when one exists.
///
/// # Errors
///
/// Returns [`AgentError::Io`] when the file exists but cannot be read and
/// [`AgentError::Encoding`] when it is not a valid snapshot.
pub fn read_snapshot(path: &Path) -> Result<Option<HealthSnapshot>, AgentError> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(path)?;
    Ok(Some(serde_json::from_slice(&bytes)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use krida_core::timestamp;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_file(name: &str) -> PathBuf {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!("krida-health-{}-{id}", std::process::id()))
            .join(name)
    }

    #[test]
    fn the_wire_sample_carries_the_series_and_nothing_else() {
        let sample = HealthSnapshot {
            sampled_at: timestamp::now(),
            cpu_percent: 12.5,
            memory_used_bytes: 4 * 1024 * 1024 * 1024,
            memory_total_bytes: 16 * 1024 * 1024 * 1024,
            disks: Vec::new(),
            disk_total_bytes: 1_000,
            disk_available_bytes: 250,
            uptime_secs: 90,
            os_name: "Windows 11".to_owned(),
            os_version: "24H2".to_owned(),
            host_name: "PC-01".to_owned(),
            agent_version: "0.1.0".to_owned(),
            device_count: 5,
            outbox_depth: 2,
            outbox_overflow: false,
        };
        let wire = sample.to_wire_sample();
        assert_eq!(wire.cpu_percent, 12.5);
        assert_eq!(wire.memory_used_bytes, sample.memory_used_bytes);
        assert_eq!(wire.disk_available_bytes, 250);
        // The host-only detail is not on the wire: only the plotted series is.
        assert_eq!(
            serde_json::to_value(&wire).expect("serialise")["host_name"],
            serde_json::Value::Null
        );
    }

    #[test]
    fn a_sample_reports_plausible_values() {
        let mut sampler = HealthSampler::new();
        // sysinfo needs a moment before the delta is meaningful; the value is
        // not asserted, only its domain.
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let sample = sampler.sample(timestamp::now(), 4, 7, false);
        assert!(
            (0.0..=100.0).contains(&sample.cpu_percent),
            "cpu: {}",
            sample.cpu_percent
        );
        assert!(sample.memory_total_bytes > 0);
        assert!(sample.memory_used_bytes <= sample.memory_total_bytes);
        assert!(!sample.agent_version.is_empty());
        assert_eq!(sample.device_count, 4);
        assert_eq!(sample.outbox_depth, 7);
        assert!(!sample.outbox_overflow);
        if let Some(free) = sample.disk_free_percent() {
            assert!((0.0..=100.0).contains(&free), "free: {free}");
        }
    }

    #[test]
    fn the_snapshot_survives_a_round_trip_and_an_atomic_write() {
        let mut sampler = HealthSampler::new();
        let sample = sampler.sample(timestamp::now(), 2, 3, true);
        let path = temp_file("health.json");
        fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
        write_snapshot(&path, &sample).expect("write");
        let read = read_snapshot(&path).expect("read").expect("present");
        assert_eq!(read, sample);
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn a_missing_snapshot_is_not_an_error() {
        let path = temp_file("absent.json");
        assert!(read_snapshot(&path).expect("read").is_none());
    }

    #[test]
    fn an_empty_machine_reports_no_free_percentage_rather_than_dividing_by_zero() {
        let sample = HealthSnapshot {
            sampled_at: timestamp::now(),
            cpu_percent: 0.0,
            memory_used_bytes: 0,
            memory_total_bytes: 0,
            disks: Vec::new(),
            disk_total_bytes: 0,
            disk_available_bytes: 0,
            uptime_secs: 0,
            os_name: "test".to_owned(),
            os_version: "test".to_owned(),
            host_name: "test".to_owned(),
            agent_version: "test".to_owned(),
            device_count: 0,
            outbox_depth: 0,
            outbox_overflow: false,
        };
        assert!(sample.disk_free_percent().is_none());
    }
}
