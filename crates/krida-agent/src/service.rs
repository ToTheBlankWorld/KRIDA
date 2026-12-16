//! The agent's runtime: everything that happens between the device source and
//! the durable outbox.
//!
//! This module is deliberately free of Win32. [`Runtime`] owns the monitor, the
//! outbox and the health sampler, and exposes one deterministic operation —
//! [`Runtime::tick`] — that consumes a timestamp and returns what changed. That
//! shape is what makes the service testable: a test drives the same code the
//! service runs, with a mock device source and a controlled clock, without
//! installing anything. The Windows-specific parts of the lifecycle —
//! registration, the control handler, status reporting — live in
//! [`crate::platform::service_host`].
//!
//! ## Failure policy
//!
//! The runtime distinguishes three kinds of trouble.
//!
//! - **The platform cannot enumerate.** The monitor already treats that as
//!   "unknown", not "empty"; the runtime counts it and keeps running.
//! - **The outbox cannot be written.** Events are held in a bounded in-memory
//!   retry queue and written on the next tick. If the queue overflows, the
//!   oldest held events are dropped and the loss is counted and reported, so a
//!   full disk degrades the agent instead of crashing it and instead of
//!   pretending delivery is healthy.
//! - **The configuration is unreadable or invalid on reload.** The running
//!   values stay in force. A bad edit cannot take the service down, which is
//!   the failure mode that turns a typo into a venue outage.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use chrono::{DateTime, Utc};
use krida_core::event::EventKind;
use tracing::{debug, error, info, warn};

use crate::config::AgentConfig;
use crate::error::AgentError;
use crate::health::{HealthSampler, HealthSnapshot, write_snapshot};
use crate::link::{AgentLink, LinkReport, LinkState};
use crate::logging::LogHandle;
use crate::monitor::{Monitor, MonitorEventKind};
use crate::outbox::{Outbox, QueuedEvent};
use crate::platform::DeviceSource;

/// Name the service is registered under. Stable: the installer, the SCM and
/// operator scripts all use this string.
pub const SERVICE_NAME: &str = "KRIDAAgent";

/// Name shown in the services console.
pub const SERVICE_DISPLAY_NAME: &str = "KRIDA Agent";

/// Longest a held event waits before a retry is attempted.
const TICK_INTERVAL: Duration = Duration::from_millis(250);

/// How often the loop checks the shutdown flag while a tick is not due.
const SHUTDOWN_POLL: Duration = Duration::from_millis(50);

/// How often the runtime checks whether the outbox file should be compacted.
const COMPACTION_CHECK_SECS: i64 = 3_600;

/// The control surface a service manager or a console signal drives.
///
/// Both flags are atomic and independent: a paused agent still answers a stop,
/// and a stop while paused still shuts down. Every field is behind atomics so
/// the Windows control handler, which runs on a system thread, can set them
/// without a lock the runtime holds while it works.
#[derive(Debug, Default)]
pub struct Control {
    shutdown: AtomicBool,
    paused: AtomicBool,
}

impl Control {
    /// Creates a running, unpaused control block.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            shutdown: AtomicBool::new(false),
            paused: AtomicBool::new(false),
        }
    }

    /// Asks the runtime to stop after the current tick.
    pub fn request_stop(&self) {
        self.shutdown.store(true, Ordering::Release);
    }

    /// Asks the runtime to stop taking samples and enumerations.
    pub fn request_pause(&self) {
        self.paused.store(true, Ordering::Release);
    }

    /// Resumes a paused runtime.
    pub fn request_resume(&self) {
        self.paused.store(false, Ordering::Release);
    }

    /// Whether a stop was requested.
    #[must_use]
    pub fn should_stop(&self) -> bool {
        self.shutdown.load(Ordering::Acquire)
    }

    /// Whether a pause is in force.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }
}

/// Upper bound on the in-memory retry queue.
///
/// Small on purpose: it exists to ride out a transient write failure, not to
/// become a second, unreported queue. If the disk stays unwritable the agent
/// loses old events and says so.
pub const MAX_PENDING_EVENTS: usize = 256;

/// Counters accumulated over one run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    /// Loop iterations.
    pub ticks: u64,
    /// Events written to the outbox.
    pub enqueued: u64,
    /// Events that could not be written and were retried.
    pub retried: u64,
    /// Held events dropped because the retry queue overflowed.
    pub dropped: u64,
    /// Health samples taken.
    pub health_samples: u64,
    /// Configuration reloads that changed a running value.
    pub config_reloads: u64,
    /// Configuration reloads that were rejected.
    pub config_rejections: u64,
    /// Enumerations that failed.
    pub snapshot_failures: u64,
    /// Outbox compactions that reclaimed space.
    pub compactions: u64,
}

/// What one tick did.
#[derive(Debug, Clone, PartialEq)]
pub struct TickReport {
    /// Events queued in this tick.
    pub enqueued: usize,
    /// Whether the monitor took a new enumeration.
    pub resynced: bool,
    /// Whether the enumeration failed this tick.
    pub snapshot_failed: bool,
    /// Whether a health sample was taken.
    pub sampled: bool,
    /// Whether the configuration was re-read and applied.
    pub reloaded: bool,
    /// What the link to the server did.
    pub link: LinkReport,
}

/// What a completed run did.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSummary {
    /// Counters at the end of the run.
    pub counters: Counters,
    /// When the runtime started.
    pub started_at: DateTime<Utc>,
    /// When the runtime stopped.
    pub stopped_at: DateTime<Utc>,
    /// Whether the previous run ended without writing its shutdown marker.
    pub previous_run_crashed: bool,
    /// Events still undelivered at shutdown.
    pub outbox_depth: usize,
}

/// The agent runtime.
pub struct Runtime<S: DeviceSource> {
    monitor: Monitor<S>,
    outbox: Outbox,
    link: AgentLink,
    sampler: HealthSampler,
    config: AgentConfig,
    config_path: PathBuf,
    paths: crate::config::ResolvedPaths,
    pending: VecDeque<QueuedEvent>,
    next_health_at: Option<DateTime<Utc>>,
    next_compaction_at: Option<DateTime<Utc>>,
    next_config_check_at: Option<DateTime<Utc>>,
    last_sample: Option<HealthSnapshot>,
    overflowed: bool,
    log: Option<LogHandle>,
    started_at: DateTime<Utc>,
    previous_run_crashed: bool,
    counters: Counters,
    last_link_state: LinkState,
}

impl<S: DeviceSource> std::fmt::Debug for Runtime<S> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Runtime")
            .field("source", &self.monitor.source().name())
            .field("config_path", &self.config_path)
            .field("data_dir", &self.paths.data_dir)
            .field("counters", &self.counters)
            .finish_non_exhaustive()
    }
}

impl<S: DeviceSource> Runtime<S> {
    /// Opens the durable state and starts the monitor.
    ///
    /// The order matters. The crash marker is inspected and removed *before*
    /// anything else, so a failure later in this function is recorded as an
    /// unclean start rather than as a clean one. The monitor's first
    /// enumeration happens last: if the platform cannot enumerate, no partial
    /// state has been written.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] when a path is invalid,
    /// [`AgentError::Io`] when the data directory cannot be created,
    /// [`AgentError::Storage`] when the outbox cannot be opened, or
    /// [`AgentError::Platform`] when the initial enumeration fails.
    pub fn open(
        source: S,
        config_path: &Path,
        config: AgentConfig,
        now: DateTime<Utc>,
    ) -> Result<Self, AgentError> {
        let paths = config.resolve_paths()?;
        std::fs::create_dir_all(&paths.data_dir)?;

        let previous_run_crashed = !paths.shutdown_marker.exists();
        if previous_run_crashed {
            warn!(
                data_dir = %paths.data_dir.display(),
                "no clean-shutdown marker: the previous run did not stop in an orderly way"
            );
        } else {
            // Removed now, written only on a graceful stop. From this point a
            // crash leaves the marker absent, which is what the next start
            // reads.
            std::fs::remove_file(&paths.shutdown_marker)?;
        }

        let outbox = Outbox::open(&paths.outbox_db, config.outbox_limits())?;
        let link = AgentLink::open(&config.server, &paths.credential_file)?;
        let link_state = link.state();
        let monitor = Monitor::open(
            source,
            config.presence.timing(),
            crate::monitor::DEFAULT_RESYNC_INTERVAL,
            now,
        )?;

        let mut runtime = Self {
            monitor,
            outbox,
            link,
            sampler: HealthSampler::new(),
            config,
            config_path: config_path.to_path_buf(),
            paths,
            pending: VecDeque::new(),
            next_health_at: Some(now),
            next_compaction_at: Some(now),
            next_config_check_at: None,
            last_sample: None,
            overflowed: false,
            log: None,
            started_at: now,
            previous_run_crashed,
            counters: Counters::default(),
            last_link_state: link_state,
        };
        runtime.schedule_config_check(now);
        runtime.record(EventKind::AgentStarted, None, now);
        runtime.flush_pending();
        info!(
            agent_version = env!("CARGO_PKG_VERSION"),
            source = runtime.monitor.source().name(),
            devices = runtime.monitor.inventory().entries.len(),
            outbox_depth = runtime.outbox.len().unwrap_or(0),
            "agent started"
        );
        Ok(runtime)
    }

    /// Attaches the logging handle so a reload can change verbosity.
    pub fn set_log_handle(&mut self, handle: LogHandle) {
        self.log = Some(handle);
    }

    /// The configuration in force.
    #[must_use]
    pub const fn config(&self) -> &AgentConfig {
        &self.config
    }

    /// The resolved paths in force.
    #[must_use]
    pub const fn paths(&self) -> &crate::config::ResolvedPaths {
        &self.paths
    }

    /// The outbox, for tests and diagnostics.
    #[must_use]
    pub const fn outbox(&self) -> &Outbox {
        &self.outbox
    }

    /// The link to the venue server, for tests and diagnostics.
    #[must_use]
    pub const fn link(&self) -> &AgentLink {
        &self.link
    }

    /// The monitor, for tests and diagnostics.
    #[must_use]
    pub const fn monitor(&self) -> &Monitor<S> {
        &self.monitor
    }

    /// Mutable monitor access, so a test can plug and unplug devices.
    pub const fn monitor_mut(&mut self) -> &mut Monitor<S> {
        &mut self.monitor
    }

    /// Counters so far.
    #[must_use]
    pub const fn counters(&self) -> Counters {
        self.counters
    }

    /// Whether the previous run ended without a shutdown marker.
    #[must_use]
    pub const fn previous_run_crashed(&self) -> bool {
        self.previous_run_crashed
    }

    /// The most recent health sample, if one has been taken.
    #[must_use]
    pub const fn last_sample(&self) -> Option<&HealthSnapshot> {
        self.last_sample.as_ref()
    }

    /// Runs one iteration: retry held events, notice devices, sample health,
    /// and reload configuration when it is due.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError`] only for a failure that makes continuing
    /// meaningless — the health file cannot be written at all. Outbox write
    /// failures are retried, not returned.
    pub fn tick(&mut self, now: DateTime<Utc>) -> Result<TickReport, AgentError> {
        self.counters.ticks = self.counters.ticks.saturating_add(1);
        self.flush_pending();

        let reloaded = self.reload_if_due(now);

        let step = self.monitor.step(now);
        if let Some(error) = &step.snapshot_error {
            self.counters.snapshot_failures = self.counters.snapshot_failures.saturating_add(1);
            warn!(error = %error, "device enumeration failed; previous inventory retained");
        }

        let mut enqueued = 0_usize;
        for event in step.events {
            let kind = match event.kind {
                MonitorEventKind::Arrived => EventKind::DeviceConnected,
                MonitorEventKind::Removed => EventKind::DeviceDisconnected,
            };
            self.record(kind, Some(event.device), event.at);
            enqueued += 1;
        }
        self.flush_pending();

        let sampled = self.sample_if_due(now)?;

        // The link runs last so that a slow call cannot delay noticing a device
        // change in this tick, and so that an event queued in this tick is
        // delivered by the next one rather than half-way through.
        let uptime_secs = now
            .signed_duration_since(self.started_at)
            .num_seconds()
            .max(0)
            .unsigned_abs();
        let device_count =
            u32::try_from(self.monitor.inventory().entries.len()).unwrap_or(u32::MAX);
        let link = self.link.poll(
            now,
            &self.outbox,
            uptime_secs,
            device_count,
            self.last_sample.as_ref(),
        );
        if link.state != self.last_link_state {
            match link.state {
                LinkState::Rejected => error!(
                    from = self.last_link_state.as_str(),
                    to = link.state.as_str(),
                    "the server link stopped: an operator must re-enrol this PC"
                ),
                LinkState::Disabled => info!("server link disabled: no server.url configured"),
                _ => info!(
                    from = self.last_link_state.as_str(),
                    to = link.state.as_str(),
                    "server link state changed"
                ),
            }
            self.last_link_state = link.state;
        }
        if link.enrolled {
            info!(pc_id = ?self.link.pc_id(), "the fleet now includes this PC");
        }
        if link.events_delivered > 0 {
            debug!(
                events = link.events_delivered,
                duplicates = link.duplicates,
                outbox_depth = self.outbox.len().unwrap_or(0),
                "delivered events to the server"
            );
        }

        // Compaction needs exclusive database access and rewrites the file, so
        // it runs after the link poll has closed its transactions and only when
        // its own hourly timer is due.
        self.compact_outbox_if_due(now);

        Ok(TickReport {
            enqueued,
            resynced: step.resynced,
            snapshot_failed: step.snapshot_error.is_some(),
            sampled,
            reloaded,
            link,
        })
    }

    /// Stops the runtime in an orderly way.
    ///
    /// The order is the reverse of [`Runtime::open`]: record the stop, take a
    /// final sample, then write the marker that tells the next start the run
    /// ended cleanly.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Io`] when the marker or health file cannot be
    /// written.
    pub fn shutdown(&mut self, now: DateTime<Utc>) -> Result<RunSummary, AgentError> {
        self.record(EventKind::AgentStopped, None, now);
        self.flush_pending();
        self.sample(now)?;
        crate::config::write_atomic(&self.paths.shutdown_marker, b"clean\n")?;

        let depth = self.outbox.len().unwrap_or(0);
        info!(
            enqueued = self.counters.enqueued,
            dropped = self.counters.dropped,
            outbox_depth = depth,
            "agent stopped"
        );
        Ok(RunSummary {
            counters: self.counters,
            started_at: self.started_at,
            stopped_at: now,
            previous_run_crashed: self.previous_run_crashed,
            outbox_depth: depth,
        })
    }

    /// Adds an event to the retry queue.
    ///
    /// The event is not written here; [`Runtime::flush_pending`] does that. That
    /// split means a burst of device changes costs one transaction per tick
    /// rather than one per event, and it makes the retry path the only writer.
    fn record(
        &mut self,
        kind: EventKind,
        device: Option<krida_core::device::DeviceSnapshot>,
        at: DateTime<Utc>,
    ) {
        if self.pending.len() >= MAX_PENDING_EVENTS {
            // Drop the oldest held event rather than the newest observation:
            // the fleet's most recent state is the more useful one, and the
            // loss is counted either way.
            self.pending.pop_front();
            self.counters.dropped = self.counters.dropped.saturating_add(1);
            if self.counters.dropped == 1 {
                error!(
                    limit = MAX_PENDING_EVENTS,
                    "outbox is unwritable; dropping the oldest held events"
                );
            }
        }
        self.pending.push_back(QueuedEvent::now(kind, device, at));
    }

    /// Tries to move every held event into the durable outbox.
    fn flush_pending(&mut self) {
        while let Some(event) = self.pending.front() {
            match self.outbox.enqueue(event) {
                Ok(_) => {
                    self.pending.pop_front();
                    self.counters.enqueued = self.counters.enqueued.saturating_add(1);
                }
                Err(error) => {
                    self.counters.retried = self.counters.retried.saturating_add(1);
                    warn!(error = %error, held = self.pending.len(), "outbox write failed; will retry");
                    return;
                }
            }
        }
    }

    /// Takes a health sample when one is due.
    fn sample_if_due(&mut self, now: DateTime<Utc>) -> Result<bool, AgentError> {
        if self
            .next_health_at
            .is_some_and(|due| now.signed_duration_since(due).num_seconds() < 0)
        {
            return Ok(false);
        }
        self.sample(now)?;
        Ok(true)
    }

    /// Applies outbox limits, takes a sample and writes it.
    fn sample(&mut self, now: DateTime<Utc>) -> Result<(), AgentError> {
        match self.outbox.enforce_limits(now) {
            Ok(report) => {
                self.overflowed = report.overflowed;
                if report.protected > 0 {
                    warn!(
                        protected = report.protected,
                        evicted = report.evicted,
                        overflowed = report.overflowed,
                        "outbox is at its cap; security events were kept"
                    );
                }
            }
            Err(error) => {
                // A failed eviction must not stop the sample: the operator
                // still needs the CPU, disk and memory picture.
                warn!(error = %error, "outbox limit enforcement failed");
            }
        }

        let depth = self.outbox.len().unwrap_or(0);
        let snapshot = self.sampler.sample(
            now,
            self.monitor.inventory().entries.len(),
            depth,
            self.overflowed,
        );
        write_snapshot(&self.paths.health_file, &snapshot)?;
        if let Some(free) = snapshot.disk_free_percent()
            && free < f32::from(self.config.health.disk_warn_free_percent)
        {
            warn!(
                free_percent = free,
                threshold = self.config.health.disk_warn_free_percent,
                "disk space is below the configured warning threshold"
            );
        }
        self.last_sample = Some(snapshot);
        self.counters.health_samples = self.counters.health_samples.saturating_add(1);
        self.next_health_at = Some(
            now + chrono::Duration::seconds(
                i64::try_from(self.config.health.sample_secs).unwrap_or(i64::MAX),
            ),
        );
        Ok(())
    }

    fn compact_outbox_if_due(&mut self, now: DateTime<Utc>) {
        if self
            .next_compaction_at
            .is_some_and(|due| now.signed_duration_since(due).num_seconds() < 0)
        {
            return;
        }
        self.next_compaction_at = Some(now + chrono::Duration::seconds(COMPACTION_CHECK_SECS));
        match self.outbox.compact_if_needed() {
            Ok(Some(report)) if report.after_bytes < report.before_bytes => {
                self.counters.compactions = self.counters.compactions.saturating_add(1);
                info!(
                    before_bytes = report.before_bytes,
                    after_bytes = report.after_bytes,
                    "compacted the outbox"
                );
            }
            Ok(_) => {}
            Err(error) => {
                // A failed compaction must not stop monitoring or delivery; the
                // file stays valid and the next hourly check tries again.
                warn!(error = %error, "outbox compaction check failed; will retry");
            }
        }
    }

    fn schedule_config_check(&mut self, now: DateTime<Utc>) {
        self.next_config_check_at = Some(
            now + chrono::Duration::seconds(
                i64::try_from(self.config.service.reload_secs).unwrap_or(i64::MAX),
            ),
        );
    }

    /// Re-reads the configuration when the timer is due.
    ///
    /// Returns whether a value changed. A rejected file is not an error: the
    /// running configuration stays in force and the failure is counted, because
    /// an operator's typo must not stop monitoring.
    fn reload_if_due(&mut self, now: DateTime<Utc>) -> bool {
        if self
            .next_config_check_at
            .is_some_and(|due| now.signed_duration_since(due).num_seconds() < 0)
        {
            return false;
        }
        self.schedule_config_check(now);

        let loaded = match AgentConfig::load(&self.config_path) {
            Ok(config) => config,
            Err(error) => {
                self.counters.config_rejections = self.counters.config_rejections.saturating_add(1);
                warn!(
                    path = %self.config_path.display(),
                    error = %error,
                    "configuration reload rejected; the running configuration stays in force"
                );
                return false;
            }
        };

        if loaded == self.config {
            debug!("configuration unchanged");
            return false;
        }

        // Values that move state cannot be applied live: a new data directory
        // would orphan the outbox that is open, and a new log directory would
        // split the record being written. Both are recorded and deferred.
        if loaded.data_dir != self.config.data_dir {
            warn!(
                requested = %loaded.data_dir.display(),
                current = %self.config.data_dir.display(),
                "data_dir change requires a restart; ignored"
            );
            return false;
        }
        if loaded.logging.directory != self.config.logging.directory {
            warn!("logging.directory change requires a restart; ignored");
            return false;
        }

        // A changed server section is reopened rather than patched: the
        // transport owns a client built from the pinned CA and a timeout, and
        // rebuilding it is the only way to be sure no old value survives.
        if loaded.server != self.config.server {
            match AgentLink::open(&loaded.server, &self.paths.credential_file) {
                Ok(link) => {
                    self.last_link_state = link.state();
                    info!(
                        url = %loaded.server.url,
                        enabled = link.is_enabled(),
                        state = link.state().as_str(),
                        "server settings reloaded"
                    );
                    self.link = link;
                }
                Err(error) => {
                    warn!(
                        error = %error,
                        "server settings rejected: the existing link stays in use"
                    );
                    return false;
                }
            }
        }

        self.monitor.set_timing(loaded.presence.timing());
        self.outbox.set_limits(loaded.outbox_limits());
        if let Some(handle) = self.log.as_mut()
            && let Err(error) = handle.set_level(loaded.logging.level)
        {
            warn!(error = %error, "log level change was not applied");
        }
        self.schedule_config_check(now);
        self.counters.config_reloads = self.counters.config_reloads.saturating_add(1);
        info!(
            presence_arrival_ms = loaded.presence.arrival_settle_ms,
            presence_removal_ms = loaded.presence.removal_settle_ms,
            outbox_max_events = loaded.outbox.max_events,
            health_sample_secs = loaded.health.sample_secs,
            "configuration reloaded"
        );
        self.config = loaded;
        true
    }
}

/// Drives the runtime until a stop is requested.
///
/// The loop is synchronous and sleeps in slices so a stop request is noticed
/// within [`SHUTDOWN_POLL`] rather than after a full tick. While paused the loop
/// takes no samples and does no enumeration, but it keeps watching the stop
/// flag. Every path out of the loop goes through [`Runtime::shutdown`], because
/// a run that is ending should still record that it ended.
///
/// # Errors
///
/// Returns the first [`AgentError`] a tick or the shutdown produced.
pub fn drive<S: DeviceSource>(
    runtime: &mut Runtime<S>,
    control: &Control,
    tick: Duration,
) -> Result<RunSummary, AgentError> {
    let mut paused = false;
    loop {
        if control.should_stop() {
            break;
        }
        if control.is_paused() {
            if !paused {
                paused = true;
                info!("agent paused: monitoring and health sampling are suspended");
            }
            sleep_unless_stopped(control, tick);
            continue;
        }
        if paused {
            paused = false;
            info!("agent resumed");
        }
        let now = Utc::now();
        match runtime.tick(now) {
            Ok(_) => {}
            Err(error) => {
                error!(error = %error, "runtime tick failed");
                return Err(error);
            }
        }
        sleep_unless_stopped(control, tick);
    }
    runtime.shutdown(Utc::now())
}

/// Sleeps, waking early when a stop is requested.
fn sleep_unless_stopped(control: &Control, duration: Duration) {
    let mut remaining = duration;
    while !remaining.is_zero() {
        if control.should_stop() {
            return;
        }
        let slice = remaining.min(SHUTDOWN_POLL);
        std::thread::sleep(slice);
        remaining -= slice;
    }
}

/// The production tick interval.
#[must_use]
pub const fn tick_interval() -> Duration {
    TICK_INTERVAL
}

/// Loads the configuration for a data directory, writing a default on first use.
///
/// `None` means the machine-wide location (`%ProgramData%\KRIDA`), which is
/// what the service uses. A console run may point somewhere else so a developer
/// can exercise the agent without writing to ProgramData.
///
/// # Errors
///
/// Returns [`AgentError::Config`] when an existing file is invalid and
/// [`AgentError::Io`] when the default cannot be written.
pub fn load_config(data_dir: Option<&Path>) -> Result<(PathBuf, AgentConfig), AgentError> {
    let (path, fallback) = match data_dir {
        Some(directory) => (
            directory.join(crate::config::CONFIG_FILE_NAME),
            AgentConfig {
                data_dir: directory.to_path_buf(),
                ..AgentConfig::default()
            },
        ),
        None => (crate::config::default_config_path(), AgentConfig::default()),
    };

    if path.exists() {
        let config = AgentConfig::load(&path)?;
        return Ok((path, config));
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    fallback.save(&path)?;
    info!(path = %path.display(), "wrote a default configuration");
    Ok((path, fallback))
}

/// Builds a runtime from the machine's configuration and platform source.
///
/// Logging is installed here, before the device source is opened, so a failure
/// to enumerate is recorded rather than lost.
///
/// # Errors
///
/// Propagates configuration, logging, platform and storage failures.
pub fn prepare(
    data_dir: Option<&Path>,
    console: bool,
) -> Result<Runtime<Box<dyn DeviceSource>>, AgentError> {
    let (config_path, config) = load_config(data_dir)?;
    let paths = config.resolve_paths()?;
    let log = crate::logging::init(&config.logging, &paths, console)?;
    let source = crate::platform::native_source()?;
    let mut runtime = Runtime::open(source, &config_path, config, Utc::now())?;
    runtime.set_log_handle(log);
    Ok(runtime)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::mock::MockDeviceSource;
    use chrono::TimeZone;
    use krida_core::inventory::{DeviceProperties, DeviceRecord, PROP_BUS_DESC};
    use std::fs;
    use std::sync::atomic::AtomicU32;

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct Fixture {
        dir: PathBuf,
        config_path: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("krida-runtime-{}-{id}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("temp dir");
            Self {
                config_path: dir.join("agent.toml"),
                dir,
            }
        }

        fn config(&self) -> AgentConfig {
            AgentConfig {
                data_dir: self.dir.join("state"),
                health: crate::config::HealthConfig {
                    sample_secs: 60,
                    ..crate::config::HealthConfig::default()
                },
                service: crate::config::ServiceConfig { reload_secs: 30 },
                ..AgentConfig::default()
            }
        }

        fn write_config(&self, config: &AgentConfig) {
            fs::create_dir_all(self.dir.as_path()).expect("dir");
            config.save(&self.config_path).expect("save config");
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn at(seconds: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 3, 1, 9, 0, 0)
            .single()
            .expect("valid instant")
            + chrono::Duration::seconds(seconds)
    }

    fn mouse() -> DeviceRecord {
        let mut record = DeviceRecord::with_class(
            "USB\\VID_046D&PID_C077\\5&2A1B4C3D&0&1",
            "Mouse",
            "USB",
            true,
        );
        let mut properties = DeviceProperties::default();
        properties.insert(PROP_BUS_DESC, ["G Pro X Superlight"]);
        record.properties = properties;
        record
    }

    fn runtime(fixture: &Fixture, source: MockDeviceSource) -> Runtime<MockDeviceSource> {
        let config = fixture.config();
        fixture.write_config(&config);
        Runtime::open(source, &fixture.config_path, config, at(0)).expect("open runtime")
    }

    #[test]
    fn opening_creates_the_state_and_records_the_start() {
        let fixture = Fixture::new();
        let runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
        assert!(runtime.paths().data_dir.exists());
        assert!(runtime.paths().outbox_db.exists());
        assert!(runtime.previous_run_crashed(), "first run has no marker");
        let events = runtime.outbox().peek(10).expect("peek");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event.kind, EventKind::AgentStarted);
    }

    #[test]
    fn an_arrival_after_the_settle_reaches_the_outbox() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
        assert_eq!(runtime.tick(at(1)).expect("tick").enqueued, 0);
        let report = runtime.tick(at(2)).expect("tick");
        assert_eq!(report.enqueued, 1, "{report:?}");
        let events = runtime.outbox().peek(10).expect("peek");
        assert_eq!(events.len(), 2, "start plus arrival");
        assert_eq!(events[1].event.kind, EventKind::DeviceConnected);
        assert!(events[1].event.device.is_some());
    }

    #[test]
    fn a_removal_is_recorded_as_a_disconnect() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
        runtime.tick(at(2)).expect("arrival");
        runtime
            .monitor_mut()
            .source_mut()
            .unplug("USB\\VID_046D&PID_C077\\5&2A1B4C3D&0&1");
        runtime.tick(at(10)).expect("declare removal");
        runtime.tick(at(13)).expect("debounce elapses");
        let kinds: Vec<EventKind> = runtime
            .outbox()
            .peek(10)
            .expect("peek")
            .into_iter()
            .map(|stored| stored.event.kind)
            .collect();
        assert_eq!(
            kinds,
            vec![
                EventKind::AgentStarted,
                EventKind::DeviceConnected,
                EventKind::DeviceDisconnected
            ]
        );
    }

    #[test]
    fn a_health_sample_is_written_on_the_first_tick() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
        let report = runtime.tick(at(2)).expect("tick");
        assert!(report.sampled);
        let snapshot = crate::health::read_snapshot(&runtime.paths().health_file)
            .expect("read")
            .expect("present");
        assert_eq!(snapshot.device_count, 1);
        assert!(snapshot.memory_total_bytes > 0);
    }

    #[test]
    fn a_clean_shutdown_writes_the_marker_and_a_stop_event() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
        let marker = runtime.paths().shutdown_marker.clone();
        let summary = runtime.shutdown(at(30)).expect("shutdown");
        assert!(marker.exists(), "marker must exist after a clean stop");
        assert_eq!(summary.stopped_at, at(30));
        let kinds: Vec<EventKind> = runtime
            .outbox()
            .peek(10)
            .expect("peek")
            .into_iter()
            .map(|stored| stored.event.kind)
            .collect();
        assert!(kinds.contains(&EventKind::AgentStopped), "{kinds:?}");
    }

    #[test]
    fn the_next_start_sees_a_clean_run_when_the_marker_is_present() {
        let fixture = Fixture::new();
        {
            let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![]));
            runtime.shutdown(at(30)).expect("shutdown");
        }
        let restarted = runtime(&fixture, MockDeviceSource::with_devices(vec![]));
        assert!(!restarted.previous_run_crashed());
    }

    #[test]
    fn a_missing_marker_makes_the_next_start_report_a_crash() {
        let fixture = Fixture::new();
        {
            let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![]));
            // Simulates a kill: the runtime disappears without shutdown().
            runtime.tick(at(1)).expect("tick");
        }
        let restarted = runtime(&fixture, MockDeviceSource::with_devices(vec![]));
        assert!(restarted.previous_run_crashed());
    }

    #[test]
    fn events_written_before_a_kill_survive_the_next_start() {
        let fixture = Fixture::new();
        {
            let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
            runtime.tick(at(2)).expect("arrival");
        }
        let restarted = runtime(&fixture, MockDeviceSource::with_devices(vec![]));
        let kinds: Vec<EventKind> = restarted
            .outbox()
            .peek(10)
            .expect("peek")
            .into_iter()
            .map(|stored| stored.event.kind)
            .collect();
        assert!(kinds.contains(&EventKind::DeviceConnected), "{kinds:?}");
    }

    #[test]
    fn a_configuration_reload_applies_limits_without_dropping_queued_events() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
        runtime.tick(at(2)).expect("arrival");
        let before = runtime.outbox().len().expect("len");

        let mut updated = fixture.config();
        updated.outbox.max_events = 12_345;
        updated.health.sample_secs = 30;
        fixture.write_config(&updated);

        let report = runtime.tick(at(40)).expect("reload tick");
        assert!(report.reloaded, "{report:?}");
        assert_eq!(runtime.config().outbox.max_events, 12_345);
        assert_eq!(
            runtime.outbox().limits().max_events,
            12_345,
            "the live outbox must see the new cap"
        );
        assert_eq!(runtime.outbox().len().expect("len"), before);
    }

    #[test]
    fn an_invalid_configuration_is_rejected_and_the_running_values_stay() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![]));
        let before = runtime.config().clone();
        fs::write(&fixture.config_path, "this is not toml\n").expect("write");

        let report = runtime.tick(at(40)).expect("tick");
        assert!(!report.reloaded);
        assert_eq!(*runtime.config(), before);
        assert_eq!(runtime.counters().config_rejections, 1);
    }

    #[test]
    fn a_data_directory_change_is_refused_on_reload() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![]));
        let before = runtime.config().clone();

        let mut updated = fixture.config();
        updated.data_dir = fixture.dir.join("somewhere-else");
        fixture.write_config(&updated);

        assert!(!runtime.tick(at(40)).expect("tick").reloaded);
        assert_eq!(*runtime.config(), before);
    }

    #[test]
    fn a_tick_before_the_reload_deadline_does_not_read_the_file() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![]));
        fs::write(&fixture.config_path, "this is not toml\n").expect("write");
        // The first check is scheduled one reload interval after opening.
        let report = runtime.tick(at(5)).expect("tick");
        assert!(!report.reloaded);
        assert_eq!(runtime.counters().config_rejections, 0);
    }

    #[test]
    fn a_platform_failure_is_counted_and_does_not_stop_the_runtime() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
        runtime.monitor_mut().source_mut().fail_next_snapshot();
        runtime
            .monitor_mut()
            .source_mut()
            .change("USB\\VID_046D&PID_C077\\5&2A1B4C3D&0&1");
        let report = runtime.tick(at(2)).expect("tick");
        assert!(report.snapshot_failed);
        assert_eq!(runtime.counters().snapshot_failures, 1);
        assert!(!runtime.tick(at(3)).expect("tick").snapshot_failed);
    }

    #[test]
    fn the_runtime_compacts_a_sparse_outbox_on_its_first_tick() {
        use krida_core::device::{DeviceCategory, DeviceSnapshot, IdentityTier};

        let fixture = Fixture::new();
        let config = fixture.config();
        fixture.write_config(&config);
        let paths = config.resolve_paths().expect("paths");
        fs::create_dir_all(&paths.data_dir).expect("data dir");
        let large = QueuedEvent::now(
            EventKind::DeviceConnected,
            Some(DeviceSnapshot {
                key: "serial:BIG".to_owned(),
                tier: IdentityTier::Serial,
                category: DeviceCategory::Storage,
                name: "x".repeat(48_000),
                vendor_id: 0x1234,
                product_id: 0x5678,
                port: None,
            }),
            at(0),
        );
        {
            let outbox = Outbox::open(&paths.outbox_db, config.outbox_limits()).expect("outbox");
            let mut last_seq = 0;
            for _ in 0..32 {
                last_seq = outbox.enqueue(&large).expect("enqueue");
            }
            outbox
                .acknowledge_through(last_seq - 1)
                .expect("acknowledge");
        }
        let before = fs::metadata(&paths.outbox_db).expect("metadata").len();
        assert!(before >= 1_048_576, "file stayed small: {before}");

        let mut runtime = Runtime::open(
            MockDeviceSource::with_devices(vec![]),
            &fixture.config_path,
            config,
            at(0),
        )
        .expect("open");
        runtime.tick(at(0)).expect("tick");
        assert_eq!(runtime.counters().compactions, 1);
        let after = fs::metadata(&paths.outbox_db).expect("metadata").len();
        assert!(
            after < before / 2,
            "runtime did not reclaim space: before={before} after={after}"
        );
        let remaining = runtime.outbox().peek(10).expect("peek");
        assert_eq!(remaining.len(), 2);
        assert_eq!(remaining[0].event, large);
        assert_eq!(remaining[1].event.kind, EventKind::AgentStarted);

        runtime.tick(at(1)).expect("tick");
        assert_eq!(
            runtime.counters().compactions,
            1,
            "compaction must wait for the hourly check"
        );
    }

    #[test]
    fn drive_stops_promptly_when_the_flag_is_raised() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
        // A pre-raised flag must produce no work beyond the final shutdown.
        let control = Control::new();
        control.request_stop();
        let summary = drive(&mut runtime, &control, Duration::from_millis(20)).expect("drive");
        assert_eq!(summary.counters.ticks, 0);
        assert!(runtime.paths().shutdown_marker.exists());
    }

    #[test]
    fn a_paused_runtime_does_no_work_but_still_answers_a_stop() {
        let fixture = Fixture::new();
        let mut runtime = runtime(&fixture, MockDeviceSource::with_devices(vec![mouse()]));
        let control = std::sync::Arc::new(Control::new());
        control.request_pause();
        let watchdog = std::sync::Arc::clone(&control);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            watchdog.request_stop();
        });
        let summary = drive(&mut runtime, &control, Duration::from_millis(20)).expect("drive");
        assert_eq!(summary.counters.ticks, 0, "a paused loop must not tick");
        assert!(runtime.paths().shutdown_marker.exists());
    }
}
