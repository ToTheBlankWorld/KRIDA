//! Durable, bounded event outbox.
//!
//! Every event the agent decides to report is written here before anything
//! tries to deliver it. The store is a single redb file under the configured
//! data directory, committed with `fsync` semantics, so an abrupt process kill
//! loses at most the event currently being written — never the queue.
//!
//! ## Why redb rather than SQLite
//!
//! The architecture originally named SQLite. At the time (D-023), the Rust
//! SQLite bindings available to the dependency graph were pinned to a
//! `libsqlite3-sys` release with an open CVE (RUSTSEC-2026-0459), and an
//! attempt to move past it would have forced a `sqlx` major upgrade of the
//! server inside a device-agent stage. That advisory was later cleared by the
//! sqlx 0.9.1 upgrade (D-079), but `redb` remains the chosen store: it is an
//! ACID, pure-Rust embedded store with no C dependency and no link conflict
//! with the server. See DECISIONS D-023.
//!
//! ## Eviction
//!
//! The queue is capped by count and age. Eviction removes the oldest
//! *low-value* telemetry first. Security events — a peripheral removal or an
//! unknown device — are never silently dropped: if the cap is reached with
//! nothing but security events queued, the outbox reports an overflow and keeps
//! them, so the condition reaches the operator through the health snapshot and,
//! later, the heartbeat.
//!
//! ## Compaction
//!
//! `redb` grows its file in geometric steps and keeps freed pages for reuse,
//! so a queue that filled once keeps its high-water file size until compacted.
//! The runtime asks the outbox to compact when the file is at least 4 MiB and
//! `redb` reports more than twice the stored payload plus 512 KiB of fragmented
//! or free space. The floor and slack absorb `redb`'s fixed file metadata and
//! geometric growth, so a queue near its cap is not rewritten repeatedly.
//! Compaction moves pages down and truncates free tail space; it needs
//! exclusive database access, so the runtime calls it between transport polls.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use krida_core::device::DeviceSnapshot;
use krida_core::event::{DeviceEvent, EventKind};
use krida_core::ids::EventId;
use krida_core::timestamp;
use redb::{Database, ReadableTable, ReadableTableMetadata, TableDefinition};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::error::AgentError;

/// Monotonic sequence → encoded event.
const EVENTS: TableDefinition<'_, u64, &'static [u8]> = TableDefinition::new("events");

/// Smallest file the runtime considers worth compacting. A freshly created
/// outbox is already about 1.5 MiB because of `redb`'s metadata.
const COMPACT_MIN_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// Allowance for `redb` page fragmentation and metadata.
const COMPACT_SLACK_BYTES: u64 = 512 * 1024;

/// One event waiting for delivery.
///
/// Deliberately not [`DeviceEvent`]: the PC identity is assigned by the server
/// during enrolment, which happens after the device engine has already been
/// running. Storing a fabricated PC id and rewriting it later would make the
/// queue a second source of identity. The transport composes a [`DeviceEvent`]
/// from this record once the PC id is known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedEvent {
    /// Stable idempotency key, generated when the decision was made.
    pub event_id: EventId,
    /// When the decision was made, according to the agent clock.
    #[serde(with = "krida_core::timestamp::rfc3339")]
    pub occurred_at: OffsetDateTime,
    /// When the record entered the queue.
    #[serde(with = "krida_core::timestamp::rfc3339")]
    pub enqueued_at: OffsetDateTime,
    /// What happened.
    pub kind: EventKind,
    /// The device, when the event concerns one.
    pub device: Option<DeviceSnapshot>,
}

impl QueuedEvent {
    /// Creates an event with a fresh identifier and the current timestamps.
    #[must_use]
    pub fn now(kind: EventKind, device: Option<DeviceSnapshot>, at: OffsetDateTime) -> Self {
        Self {
            event_id: EventId::new(),
            occurred_at: at,
            enqueued_at: timestamp::now(),
            kind,
            device,
        }
    }

    /// Composes the protocol event once the PC identity is known.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Runtime`] when the event is not internally
    /// consistent; the queue should never contain such a record.
    pub fn to_device_event(&self, pc_id: krida_core::ids::PcId) -> Result<DeviceEvent, AgentError> {
        let event = DeviceEvent {
            event_id: self.event_id,
            pc_id,
            occurred_at: self.occurred_at,
            kind: self.kind,
            device: self.device.clone(),
        };
        event
            .validate()
            .map_err(|error| AgentError::Runtime(error.to_string()))?;
        Ok(event)
    }
}

/// A queued event with its sequence number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredEvent {
    /// Position in the queue. Acknowledgements are by sequence.
    pub seq: u64,
    /// The event itself.
    pub event: QueuedEvent,
}

/// Bounds applied by [`Outbox::enforce_limits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutboxLimits {
    /// Maximum number of records kept.
    pub max_events: usize,
    /// Maximum age of a low-value record.
    pub max_age: Duration,
}

impl OutboxLimits {
    /// Creates limits.
    #[must_use]
    pub const fn new(max_events: usize, max_age: Duration) -> Self {
        Self {
            max_events,
            max_age,
        }
    }
}

impl Default for OutboxLimits {
    fn default() -> Self {
        Self::new(50_000, Duration::from_secs(30 * 86_400))
    }
}

/// What an eviction pass did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EvictionReport {
    /// Low-value events removed for age or capacity.
    pub evicted: usize,
    /// Records removed because they could not be decoded.
    pub corrupt: usize,
    /// Security events that were over-age or over-cap and were kept anyway.
    pub protected: usize,
    /// The queue is over its cap and holds only protected events.
    pub overflowed: bool,
}

impl EvictionReport {
    /// Whether anything was deleted.
    #[must_use]
    pub const fn changed(self) -> bool {
        self.evicted > 0 || self.corrupt > 0
    }
}

/// What a compaction did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactionReport {
    /// File size before compaction.
    pub before_bytes: u64,
    /// File size after compaction.
    pub after_bytes: u64,
    /// Whether `redb` performed a compaction pass.
    pub compacted: bool,
}

/// The durable queue.
pub struct Outbox {
    db: Database,
    limits: OutboxLimits,
    path: PathBuf,
}

impl fmt::Debug for Outbox {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Outbox")
            .field("path", &self.path)
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

/// Whether losing an event of this kind could hide a security-relevant fact.
///
/// Removals and unknown devices are the observations an investigation may need
/// months later; lifecycle and resync events are reconstructible. The rule is
/// deliberately conservative: only events that a person would ask about are
/// protected, so a busy machine cannot fill the queue with untouchable rows.
#[must_use]
pub const fn is_security_event(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::DeviceDisconnected | EventKind::UnknownDevice
    )
}

impl Outbox {
    /// Opens (or creates) the outbox file.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Storage`] when the file cannot be opened and
    /// [`AgentError::Io`] when its directory cannot be created.
    pub fn open(path: &Path, limits: OutboxLimits) -> Result<Self, AgentError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let db = Database::create(path)
            .map_err(|error| AgentError::Storage(format!("cannot open outbox: {error}")))?;
        // Create the table eagerly so a fresh file is a valid outbox even
        // before the first event.
        let transaction = db
            .begin_write()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        {
            transaction
                .open_table(EVENTS)
                .map_err(|error| AgentError::Storage(error.to_string()))?;
        }
        transaction
            .commit()
            .map_err(|error| AgentError::Storage(error.to_string()))?;

        Ok(Self {
            db,
            limits,
            path: path.to_path_buf(),
        })
    }

    /// Current bounds.
    #[must_use]
    pub const fn limits(&self) -> OutboxLimits {
        self.limits
    }

    /// Replaces the bounds; the next eviction pass applies them.
    pub fn set_limits(&mut self, limits: OutboxLimits) {
        self.limits = limits;
    }

    /// Number of queued records.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Storage`] when the table cannot be read.
    pub fn len(&self) -> Result<usize, AgentError> {
        let read = self
            .db
            .begin_read()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        let table = read
            .open_table(EVENTS)
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        table
            .len()
            .map(|len| usize::try_from(len).unwrap_or(usize::MAX))
            .map_err(|error| AgentError::Storage(error.to_string()))
    }

    /// Whether the queue holds nothing.
    ///
    /// # Errors
    ///
    /// Propagates [`Outbox::len`] failures.
    pub fn is_empty(&self) -> Result<bool, AgentError> {
        self.len().map(|len| len == 0)
    }

    /// Appends an event and commits it before returning.
    ///
    /// The returned sequence is the record's position; it is stable for the
    /// lifetime of the record.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Encoding`] when the event cannot be serialised and
    /// [`AgentError::Storage`] when the transaction fails.
    pub fn enqueue(&self, event: &QueuedEvent) -> Result<u64, AgentError> {
        let bytes = serde_json::to_vec(event)?;
        let transaction = self
            .db
            .begin_write()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        let seq = {
            let table = transaction
                .open_table(EVENTS)
                .map_err(|error| AgentError::Storage(error.to_string()))?;
            let last = table
                .last()
                .map_err(|error| AgentError::Storage(error.to_string()))?;
            last.map_or(1, |(key, _)| key.value().saturating_add(1))
        };
        {
            let mut table = transaction
                .open_table(EVENTS)
                .map_err(|error| AgentError::Storage(error.to_string()))?;
            table
                .insert(&seq, bytes.as_slice())
                .map_err(|error| AgentError::Storage(error.to_string()))?;
        }
        transaction
            .commit()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        Ok(seq)
    }

    /// Returns up to `max` of the oldest queued events, in order.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Storage`] when the table cannot be read or a
    /// record cannot be decoded.
    pub fn peek(&self, max: usize) -> Result<Vec<StoredEvent>, AgentError> {
        if max == 0 {
            return Ok(Vec::new());
        }
        let read = self
            .db
            .begin_read()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        let table = read
            .open_table(EVENTS)
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        let mut events = Vec::new();
        let mut range = table
            .iter()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        while events.len() < max {
            let Some(entry) = range.next() else { break };
            let (key, value) = entry.map_err(|error| AgentError::Storage(error.to_string()))?;
            let event = decode(key.value(), value.value())?;
            events.push(StoredEvent {
                seq: key.value(),
                event,
            });
        }
        Ok(events)
    }

    /// Deletes every record up to and including `seq`.
    ///
    /// Delivery is at-least-once: the caller acknowledges what the server
    /// confirmed, and a crash before the acknowledgement replays the batch,
    /// which the server deduplicates by event id.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Storage`] when the delete or commit fails.
    pub fn acknowledge_through(&self, seq: u64) -> Result<usize, AgentError> {
        let transaction = self
            .db
            .begin_write()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        let removed = {
            let mut table = transaction
                .open_table(EVENTS)
                .map_err(|error| AgentError::Storage(error.to_string()))?;
            let keys = {
                let range = table
                    .range(..=seq)
                    .map_err(|error| AgentError::Storage(error.to_string()))?;
                let mut keys = Vec::new();
                for entry in range {
                    let (key, _) = entry.map_err(|error| AgentError::Storage(error.to_string()))?;
                    keys.push(key.value());
                }
                keys
            };
            let mut count = 0_usize;
            for key in keys {
                table
                    .remove(&key)
                    .map_err(|error| AgentError::Storage(error.to_string()))?;
                count += 1;
            }
            count
        };
        transaction
            .commit()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        Ok(removed)
    }

    /// Applies the age and capacity policy.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Storage`] when the scan or transaction fails.
    pub fn enforce_limits(&self, now: OffsetDateTime) -> Result<EvictionReport, AgentError> {
        let transaction = self
            .db
            .begin_write()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        let report = {
            let mut table = transaction
                .open_table(EVENTS)
                .map_err(|error| AgentError::Storage(error.to_string()))?;
            let total = usize::try_from(
                table
                    .len()
                    .map_err(|error| AgentError::Storage(error.to_string()))?,
            )
            .unwrap_or(usize::MAX);

            let mut remove = Vec::new();
            let mut report = EvictionReport::default();
            let mut remaining = total;
            let mut protected = 0_usize;

            {
                let range = table
                    .iter()
                    .map_err(|error| AgentError::Storage(error.to_string()))?;
                for entry in range {
                    let (key, value) =
                        entry.map_err(|error| AgentError::Storage(error.to_string()))?;
                    let seq = key.value();
                    let event = match decode(seq, value.value()) {
                        Ok(event) => event,
                        Err(_) => {
                            remove.push(seq);
                            report.corrupt += 1;
                            remaining = remaining.saturating_sub(1);
                            continue;
                        }
                    };

                    let too_old = age_exceeded(&event, now, self.limits.max_age);
                    let too_many = remaining > self.limits.max_events;
                    if too_old || too_many {
                        if is_security_event(event.kind) {
                            protected += 1;
                        } else {
                            remove.push(seq);
                            report.evicted += 1;
                            remaining = remaining.saturating_sub(1);
                        }
                    }
                }
            }

            for seq in remove {
                table
                    .remove(&seq)
                    .map_err(|error| AgentError::Storage(error.to_string()))?;
            }

            report.protected = protected;
            report.overflowed = remaining > self.limits.max_events;
            report
        };
        transaction
            .commit()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        Ok(report)
    }

    /// Compacts the database file unconditionally.
    ///
    /// `redb` 2.6.4 compaction requires exclusive access to the database, hence
    /// `&mut self`; the runtime calls it between transport polls when no read
    /// or write transaction is open. It moves pages towards the start of the
    /// file and truncates trailing free space.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Storage`] when the file size cannot be read or
    /// `redb` cannot compact the file.
    pub fn compact(&mut self) -> Result<CompactionReport, AgentError> {
        let before_bytes = self.file_bytes()?;
        let compacted = self
            .db
            .compact()
            .map_err(|error| AgentError::Storage(format!("cannot compact outbox: {error}")))?;
        let after_bytes = self.file_bytes()?;
        Ok(CompactionReport {
            before_bytes,
            after_bytes,
            compacted,
        })
    }

    /// Compacts the file when it is large and mostly free space.
    ///
    /// Returns `None` when the file is below 4 MiB or `redb` reports no more
    /// than twice the stored payload plus 512 KiB of fragmented or free space.
    /// The floor and slack absorb `redb`'s metadata and geometric growth, so a
    /// queue near its cap is not rewritten repeatedly while space is still
    /// returned after a burst drains.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Storage`] when the file size, the storage stats
    /// or the compaction cannot be read or completed.
    pub fn compact_if_needed(&mut self) -> Result<Option<CompactionReport>, AgentError> {
        let before_bytes = self.file_bytes()?;
        if before_bytes < COMPACT_MIN_FILE_BYTES {
            return Ok(None);
        }
        let (stored_bytes, fragmented_bytes) = self.storage_usage()?;
        let healthy_bytes = stored_bytes
            .saturating_mul(2)
            .saturating_add(COMPACT_SLACK_BYTES);
        if fragmented_bytes <= healthy_bytes {
            return Ok(None);
        }
        self.compact().map(Some)
    }

    fn file_bytes(&self) -> Result<u64, AgentError> {
        fs::metadata(&self.path)
            .map(|metadata| metadata.len())
            .map_err(AgentError::from)
    }

    fn storage_usage(&self) -> Result<(u64, u64), AgentError> {
        let transaction = self
            .db
            .begin_write()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        let stats = transaction
            .stats()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        let usage = (stats.stored_bytes(), stats.fragmented_bytes());
        transaction
            .abort()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        Ok(usage)
    }

    /// Forgets every record. Used by the durability probe and tests.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Storage`] when the clear or commit fails.
    pub fn clear(&self) -> Result<(), AgentError> {
        let transaction = self
            .db
            .begin_write()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        {
            let mut table = transaction
                .open_table(EVENTS)
                .map_err(|error| AgentError::Storage(error.to_string()))?;
            table
                .retain(|_, _| false)
                .map_err(|error| AgentError::Storage(error.to_string()))?;
        }
        transaction
            .commit()
            .map_err(|error| AgentError::Storage(error.to_string()))?;
        Ok(())
    }
}

fn decode(seq: u64, bytes: &[u8]) -> Result<QueuedEvent, AgentError> {
    serde_json::from_slice(bytes).map_err(|error| {
        AgentError::Storage(format!("queued event {seq} cannot be decoded: {error}"))
    })
}

fn age_exceeded(event: &QueuedEvent, now: OffsetDateTime, max_age: Duration) -> bool {
    timestamp::elapsed(now, event.enqueued_at) > max_age
}

#[cfg(test)]
mod tests {
    use super::*;
    use krida_core::device::{DeviceCategory, IdentityTier};
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "krida-outbox-{}-{}-{id}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or_default()
            ));
            fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }

        fn db(&self) -> PathBuf {
            self.0.join("outbox.redb")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn device() -> DeviceSnapshot {
        DeviceSnapshot {
            key: "serial:TEST".to_owned(),
            tier: IdentityTier::Serial,
            category: DeviceCategory::Storage,
            name: "Test reader".to_owned(),
            vendor_id: 0x1234,
            product_id: 0x5678,
            port: None,
        }
    }

    fn event(kind: EventKind) -> QueuedEvent {
        QueuedEvent::now(kind, Some(device()), timestamp::now())
    }

    fn limits() -> OutboxLimits {
        OutboxLimits::new(10, Duration::from_secs(86_400))
    }

    #[test]
    fn an_empty_outbox_reports_nothing_and_writes_a_file() {
        let temp = TempDir::new();
        let outbox = Outbox::open(&temp.db(), limits()).expect("open");
        assert_eq!(outbox.len().expect("len"), 0);
        assert!(outbox.is_empty().expect("empty"));
        assert!(outbox.peek(10).expect("peek").is_empty());
        assert!(temp.db().exists());
    }

    #[test]
    fn events_come_back_in_the_order_they_were_written() {
        let temp = TempDir::new();
        let outbox = Outbox::open(&temp.db(), limits()).expect("open");
        let first = event(EventKind::AgentStarted);
        let second = event(EventKind::DeviceConnected);
        let first_seq = outbox.enqueue(&first).expect("enqueue");
        let second_seq = outbox.enqueue(&second).expect("enqueue");
        assert!(second_seq > first_seq);

        let peeked = outbox.peek(10).expect("peek");
        assert_eq!(peeked.len(), 2);
        assert_eq!(peeked[0].event, first);
        assert_eq!(peeked[1].event, second);
        assert_eq!(peeked[0].seq, first_seq);
    }

    #[test]
    fn acknowledge_removes_only_what_was_delivered() {
        let temp = TempDir::new();
        let outbox = Outbox::open(&temp.db(), limits()).expect("open");
        for kind in [
            EventKind::AgentStarted,
            EventKind::DeviceConnected,
            EventKind::DeviceDisconnected,
        ] {
            outbox.enqueue(&event(kind)).expect("enqueue");
        }
        let peeked = outbox.peek(2).expect("peek");
        let removed = outbox
            .acknowledge_through(peeked[1].seq)
            .expect("acknowledge");
        assert_eq!(removed, 2);
        let rest = outbox.peek(10).expect("peek");
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].event.kind, EventKind::DeviceDisconnected);
    }

    #[test]
    fn the_capacity_policy_never_evicts_a_security_event() {
        let temp = TempDir::new();
        let outbox = Outbox::open(
            &temp.db(),
            OutboxLimits::new(3, Duration::from_secs(86_400)),
        )
        .expect("open");
        outbox
            .enqueue(&event(EventKind::DeviceDisconnected))
            .expect("security");
        for _ in 0..4 {
            outbox
                .enqueue(&event(EventKind::DeviceConnected))
                .expect("telemetry");
        }

        let report = outbox.enforce_limits(timestamp::now()).expect("enforce");
        assert!(report.evicted >= 2, "report: {report:?}");
        assert_eq!(outbox.len().expect("len"), 3);
        let remaining = outbox.peek(10).expect("peek");
        let security = remaining
            .iter()
            .filter(|stored| stored.event.kind == EventKind::DeviceDisconnected)
            .count();
        let telemetry = remaining
            .iter()
            .filter(|stored| stored.event.kind == EventKind::DeviceConnected)
            .count();
        assert_eq!(security, 1, "the security event must survive");
        assert_eq!(telemetry, 2, "telemetry was evicted down to the cap");
    }

    #[test]
    fn a_queue_of_only_security_events_over_the_cap_reports_an_overflow() {
        let temp = TempDir::new();
        let outbox = Outbox::open(
            &temp.db(),
            OutboxLimits::new(2, Duration::from_secs(86_400)),
        )
        .expect("open");
        for _ in 0..3 {
            outbox
                .enqueue(&event(EventKind::DeviceDisconnected))
                .expect("security");
        }
        let report = outbox.enforce_limits(timestamp::now()).expect("enforce");
        assert_eq!(report.evicted, 0);
        assert_eq!(report.protected, 3);
        assert!(report.overflowed);
        assert_eq!(outbox.len().expect("len"), 3);
    }

    #[test]
    fn an_aged_low_value_event_is_purged_and_an_aged_security_event_is_not() {
        let temp = TempDir::new();
        let outbox = Outbox::open(&temp.db(), OutboxLimits::new(100, Duration::from_secs(60)))
            .expect("open");

        let mut old_telemetry = event(EventKind::AgentStarted);
        old_telemetry.enqueued_at = timestamp::now() - time::Duration::hours(2);
        let mut old_security = event(EventKind::DeviceDisconnected);
        old_security.enqueued_at = timestamp::now() - time::Duration::hours(2);
        outbox.enqueue(&old_telemetry).expect("telemetry");
        outbox.enqueue(&old_security).expect("security");

        let report = outbox.enforce_limits(timestamp::now()).expect("enforce");
        assert_eq!(report.evicted, 1);
        assert_eq!(report.protected, 1);
        let remaining = outbox.peek(10).expect("peek");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].event.kind, EventKind::DeviceDisconnected);
    }

    #[test]
    fn queued_events_survive_reopening_the_file() {
        let temp = TempDir::new();
        let event = event(EventKind::UnknownDevice);
        {
            let outbox = Outbox::open(&temp.db(), limits()).expect("open");
            outbox.enqueue(&event).expect("enqueue");
        }
        let reopened = Outbox::open(&temp.db(), limits()).expect("reopen");
        let peeked = reopened.peek(10).expect("peek");
        assert_eq!(peeked.len(), 1);
        assert_eq!(peeked[0].event, event);
    }

    #[test]
    fn a_security_event_is_recognised_by_kind() {
        assert!(is_security_event(EventKind::DeviceDisconnected));
        assert!(is_security_event(EventKind::UnknownDevice));
        assert!(!is_security_event(EventKind::DeviceConnected));
        assert!(!is_security_event(EventKind::AgentStarted));
        assert!(!is_security_event(EventKind::AgentStopped));
        assert!(!is_security_event(EventKind::AgentResync));
    }

    #[test]
    fn compaction_reclaims_space_after_acknowledgement_and_keeps_remaining_events() {
        let temp = TempDir::new();
        let mut outbox = Outbox::open(
            &temp.db(),
            OutboxLimits::new(1000, Duration::from_secs(86_400)),
        )
        .expect("open");
        let mut large = event(EventKind::DeviceConnected);
        large.device.as_mut().expect("device").name = "x".repeat(48_000);
        let mut last_seq = 0;
        for _ in 0..32 {
            last_seq = outbox.enqueue(&large).expect("enqueue");
        }
        let before_bytes = fs::metadata(temp.db()).expect("metadata").len();
        assert!(
            before_bytes >= 1_048_576,
            "file stayed small: {before_bytes}"
        );

        // Compaction is skipped while nearly all of the file is live data.
        assert!(
            outbox.compact_if_needed().expect("check").is_none(),
            "a mostly live file must not be rewritten"
        );

        outbox
            .acknowledge_through(last_seq - 1)
            .expect("acknowledge");
        let report = outbox
            .compact_if_needed()
            .expect("check")
            .expect("sparse file must be compacted");
        assert!(report.compacted, "redb must perform a pass");
        assert_eq!(report.before_bytes, before_bytes);
        assert!(
            report.after_bytes < before_bytes / 2,
            "expected compaction to reclaim space: before={before_bytes} after={}",
            report.after_bytes
        );
        assert!(
            report.after_bytes < 4 * 1024 * 1024,
            "a sparse outbox must shrink back near its floor: after={}",
            report.after_bytes
        );

        let remaining = outbox.peek(10).expect("peek");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].seq, last_seq);
        assert_eq!(remaining[0].event, large);

        let next_seq = outbox
            .enqueue(&event(EventKind::AgentStopped))
            .expect("enqueue after compaction");
        assert_eq!(next_seq, last_seq + 1);
        drop(outbox);

        let reopened = Outbox::open(&temp.db(), limits()).expect("reopen");
        let events = reopened.peek(10).expect("peek");
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].seq, last_seq);
        assert_eq!(events[1].seq, next_seq);
        assert_eq!(events[1].event.kind, EventKind::AgentStopped);
    }

    #[test]
    fn compaction_does_nothing_for_a_small_outbox() {
        let temp = TempDir::new();
        let mut outbox = Outbox::open(&temp.db(), limits()).expect("open");
        outbox
            .enqueue(&event(EventKind::AgentStarted))
            .expect("enqueue");
        assert!(
            outbox.compact_if_needed().expect("check").is_none(),
            "a tiny file must not be compacted"
        );
        assert_eq!(outbox.len().expect("len"), 1);
    }

    /// Measurement, not a correctness test.
    ///
    /// Records write rate and on-disk cost per event, which is what the
    /// capacity plan (50 000 events) is based on. Run it explicitly:
    ///
    /// `cargo test -p krida-agent --release outbox_write_throughput -- --ignored --nocapture`
    #[test]
    #[ignore = "measurement; run explicitly in release"]
    #[allow(clippy::cast_precision_loss)]
    fn outbox_write_throughput() {
        use std::io::Write as _;
        use std::time::Instant;

        let temp = TempDir::new();
        let outbox = Outbox::open(
            &temp.db(),
            OutboxLimits::new(1_000_000, Duration::from_secs(86_400)),
        )
        .expect("open");

        const COUNT: u64 = 10_000;
        let mut stdout = std::io::stdout();
        let started = Instant::now();
        for _ in 0..COUNT {
            outbox
                .enqueue(&event(EventKind::DeviceConnected))
                .expect("enqueue");
        }
        let elapsed = started.elapsed();
        let size = fs::metadata(temp.db()).expect("metadata").len();
        let rate = COUNT as f64 / elapsed.as_secs_f64();
        let _ = writeln!(
            stdout,
            "events={COUNT} elapsed_ms={} rate_events_per_s={rate:.0} file_bytes={size} bytes_per_event={:.1}",
            elapsed.as_millis(),
            size as f64 / COUNT as f64
        );
    }
}
