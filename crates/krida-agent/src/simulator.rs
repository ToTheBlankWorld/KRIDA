//! Multi-agent load simulator.
//!
//! The simulator runs the real agent runtime — the same [`Runtime`], the same
//! outbox, the same TLS transport and the same enrolment path — with the mock
//! device source in place of SetupAPI. Each simulated PC gets its own data
//! directory, its own credential, its own machine name and (by default) its own
//! loopback source address, so the server treats it like any other PC on the
//! venue LAN.
//!
//! It proves the pipeline and the server under concurrency. It is not evidence
//! about the Windows device driver: the mock source reproduces the shape of
//! SetupAPI output, not its behaviour.
//!
//! [`Runtime`]: crate::service::Runtime

use std::collections::BTreeSet;
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use krida_core::inventory::{DeviceProperties, DeviceRecord, PROP_BUS_DESC};
use krida_core::timestamp;
use serde::{Deserialize, Serialize};

use crate::config::{AgentConfig, PresenceConfig, ServerConfig};
use crate::error::AgentError;
use crate::latency::{LatencyHistogram, LatencySummary};
use crate::platform::mock::MockDeviceSource;
use crate::service::{Runtime, TickReport};

/// Maximum number of simulated agents one process will start.
///
/// A bound exists so a typo (`--agents 1000`) fails before creating a thousand
/// redb files rather than after.
pub const MAX_AGENTS: usize = 250;

/// What the simulator was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Number of simulated PCs.
    pub agents: usize,
    /// Server base URL, for example `https://127.0.0.1:8443`.
    pub server_url: String,
    /// Venue CA the agents pin.
    pub ca_cert: PathBuf,
    /// File holding one single-use enrolment token per line.
    pub tokens_file: PathBuf,
    /// Root directory; each agent gets `sim-NNN` beneath it.
    pub data_root: PathBuf,
    /// How long the run lasts.
    pub duration: Duration,
    /// Runtime tick interval.
    pub tick: Duration,
    /// How often each agent toggles one of its mock devices. Zero disables
    /// event generation, leaving only heartbeats.
    pub toggle: Duration,
    /// Number of mock devices present on each simulated PC.
    pub devices: usize,
    /// First loopback address; agent `i` binds `base + i`. `None` leaves the
    /// source address to the operating system.
    pub local_address_base: Option<Ipv4Addr>,
    /// Machine-name prefix.
    pub machine_prefix: String,
    /// Delay added per agent before its first tick.
    pub stagger: Duration,
    /// Remove existing `sim-NNN` directories under the root first.
    pub reset: bool,
    /// Where to write the JSON summary, when wanted.
    pub summary_file: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            agents: 1,
            server_url: String::new(),
            ca_cert: PathBuf::new(),
            tokens_file: PathBuf::new(),
            data_root: PathBuf::new(),
            duration: Duration::from_secs(30),
            tick: Duration::from_millis(250),
            toggle: Duration::from_secs(2),
            devices: 4,
            local_address_base: None,
            machine_prefix: "SIM".to_owned(),
            stagger: Duration::ZERO,
            reset: false,
            summary_file: None,
        }
    }
}

impl Options {
    /// Parses the `simulate` command line.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] when a flag is unknown, lacks a value or
    /// carries a value outside its accepted range.
    pub fn parse(arguments: &[String]) -> Result<Self, AgentError> {
        let mut options = Self::default();
        let mut index = 0;
        while index < arguments.len() {
            let flag = arguments[index].as_str();
            let value = arguments
                .get(index + 1)
                .ok_or_else(|| AgentError::Config(format!("simulate: {flag} needs a value")))?;
            index += 2;
            match flag {
                "--agents" => options.agents = parse_number(flag, value)?,
                "--server" => options.server_url = value.clone(),
                "--ca" => options.ca_cert = PathBuf::from(value),
                "--tokens-file" => options.tokens_file = PathBuf::from(value),
                "--data-root" => options.data_root = PathBuf::from(value),
                "--duration-secs" => {
                    let seconds: u64 = parse_number(flag, value)?;
                    if seconds == 0 {
                        return Err(AgentError::Config(
                            "simulate: --duration-secs must be at least 1".to_owned(),
                        ));
                    }
                    options.duration = Duration::from_secs(seconds);
                }
                "--tick-ms" => {
                    let millis: u64 = parse_number(flag, value)?;
                    if millis == 0 {
                        return Err(AgentError::Config(
                            "simulate: --tick-ms must be at least 1".to_owned(),
                        ));
                    }
                    options.tick = Duration::from_millis(millis);
                }
                "--toggle-ms" => {
                    let millis: u64 = parse_number(flag, value)?;
                    options.toggle = Duration::from_millis(millis);
                }
                "--devices" => options.devices = parse_number(flag, value)?,
                "--local-address-base" => {
                    let address: Ipv4Addr = value.parse().map_err(|_| {
                        AgentError::Config(format!(
                            "simulate: --local-address-base must be an IPv4 address, got {value:?}"
                        ))
                    })?;
                    options.local_address_base = Some(address);
                }
                "--machine-prefix" => options.machine_prefix = value.clone(),
                "--stagger-ms" => {
                    let millis: u64 = parse_number(flag, value)?;
                    options.stagger = Duration::from_millis(millis);
                }
                "--reset" => {
                    if value != "true" && value != "false" {
                        return Err(AgentError::Config(
                            "simulate: --reset takes true or false".to_owned(),
                        ));
                    }
                    options.reset = value == "true";
                }
                "--summary-file" => options.summary_file = Some(PathBuf::from(value)),
                other => {
                    return Err(AgentError::Config(format!(
                        "simulate: unknown flag {other}"
                    )));
                }
            }
        }
        options.validate()?;
        Ok(options)
    }

    /// Checks the option set before any file or socket is touched.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] naming the first invalid value.
    pub fn validate(&self) -> Result<(), AgentError> {
        if self.agents == 0 || self.agents > MAX_AGENTS {
            return Err(AgentError::Config(format!(
                "simulate: --agents must be between 1 and {MAX_AGENTS}"
            )));
        }
        if self.server_url.trim().is_empty() {
            return Err(AgentError::Config(
                "simulate: --server is required".to_owned(),
            ));
        }
        if self.data_root.as_os_str().is_empty() || !self.data_root.is_absolute() {
            return Err(AgentError::Config(
                "simulate: --data-root must be an absolute directory".to_owned(),
            ));
        }
        if self.devices == 0 || self.devices > 32 {
            return Err(AgentError::Config(
                "simulate: --devices must be between 1 and 32".to_owned(),
            ));
        }
        let prefix_len = self.machine_prefix.chars().count();
        if prefix_len == 0 || prefix_len > 60 || self.machine_prefix.contains(['\n', '\r']) {
            return Err(AgentError::Config(
                "simulate: --machine-prefix must be 1 to 60 printable characters".to_owned(),
            ));
        }
        if let Some(base) = self.local_address_base {
            if !base.is_loopback() {
                return Err(AgentError::Config(
                    "simulate: --local-address-base must be a loopback address".to_owned(),
                ));
            }
            let last = usize::from(base.octets()[3]);
            if last + self.agents - 1 > 254 {
                return Err(AgentError::Config(
                    "simulate: --agents would overflow the last octet of the loopback base"
                        .to_owned(),
                ));
            }
        }
        if self.ca_cert.as_os_str().is_empty() || !self.ca_cert.is_file() {
            return Err(AgentError::Config(format!(
                "simulate: --ca must point at the venue CA certificate, got {}",
                self.ca_cert.display()
            )));
        }
        if self.tokens_file.as_os_str().is_empty() || !self.tokens_file.is_file() {
            return Err(AgentError::Config(format!(
                "simulate: --tokens-file must exist, got {}",
                self.tokens_file.display()
            )));
        }
        Ok(())
    }

    /// Address agent `index` binds, when a base was given.
    #[must_use]
    pub fn address_for(&self, index: usize) -> Option<Ipv4Addr> {
        let base = self.local_address_base?;
        let octets = base.octets();
        let offset = u32::try_from(index).ok()?;
        let last = u32::from(octets[3]).checked_add(offset)?;
        if last > 254 {
            return None;
        }
        Some(Ipv4Addr::new(
            octets[0],
            octets[1],
            octets[2],
            u8::try_from(last).ok()?,
        ))
    }

    /// Machine name for agent `index`.
    #[must_use]
    pub fn machine_name(&self, index: usize) -> String {
        format!("{}-{index:03}", self.machine_prefix)
    }
}

fn parse_number<T: std::str::FromStr>(flag: &str, value: &str) -> Result<T, AgentError> {
    value.parse().map_err(|_| {
        AgentError::Config(format!("simulate: {flag} expects a number, got {value:?}"))
    })
}

/// One agent's contribution to the run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSummary {
    /// Zero-based agent index.
    pub index: usize,
    /// Name reported to the fleet.
    pub machine_name: String,
    /// PC identifier assigned by the server, once enrolled.
    pub pc_id: Option<String>,
    /// Loopback source address, when one was bound.
    pub local_address: Option<String>,
    /// Runtime ticks.
    pub ticks: u64,
    /// Events queued in the outbox.
    pub enqueued: u64,
    /// Events dropped from the retry queue.
    pub dropped: u64,
    /// Health samples written.
    pub health_samples: u64,
    /// Heartbeats the server accepted.
    pub heartbeats: u64,
    /// Event batches the server accepted.
    pub batches: u64,
    /// Events acknowledged by the server, including duplicates.
    pub events_delivered: u64,
    /// Events the server had already stored.
    pub duplicates: u64,
    /// Calls that failed and were scheduled for retry.
    pub failures: u64,
    /// Successful credential rotations.
    pub rotations: u64,
    /// Events left in the outbox at shutdown.
    pub outbox_depth: usize,
    /// Final link state label.
    pub link_state: String,
    /// Distribution of accepted batch round trips for this agent.
    #[serde(default)]
    pub batch_latency: LatencySummary,
    /// Error that stopped this agent, if any.
    pub error: Option<String>,
}

/// Totals across every simulated agent.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Totals {
    /// Ticks across all agents.
    pub ticks: u64,
    /// Events queued across all agents.
    pub enqueued: u64,
    /// Events dropped across all agents.
    pub dropped: u64,
    /// Health samples written across all agents.
    pub health_samples: u64,
    /// Heartbeats accepted.
    pub heartbeats: u64,
    /// Batches accepted.
    pub batches: u64,
    /// Events acknowledged.
    pub events_delivered: u64,
    /// Events already stored.
    pub duplicates: u64,
    /// Failed calls.
    pub failures: u64,
    /// Rotations.
    pub rotations: u64,
    /// Events left in outboxes.
    pub outbox_depth: u64,
    /// Distribution of accepted batch round trips merged across every agent.
    #[serde(default)]
    pub batch_latency: LatencySummary,
}

/// What one simulation run did.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Summary {
    /// Agents requested.
    pub agents: usize,
    /// Wall-clock duration of the run, milliseconds.
    pub elapsed_ms: u64,
    /// Tick interval configured, milliseconds.
    pub tick_ms: u64,
    /// Device-toggle interval configured, milliseconds.
    pub toggle_ms: u64,
    /// When the run started, RFC 3339.
    pub started_at: String,
    /// When the run ended, RFC 3339.
    pub ended_at: String,
    /// Aggregate counters.
    pub totals: Totals,
    /// Per-agent results, in index order.
    pub per_agent: Vec<AgentSummary>,
}

impl Summary {
    /// How many agents ended with an error.
    #[must_use]
    pub fn errors(&self) -> usize {
        self.per_agent
            .iter()
            .filter(|agent| agent.error.is_some())
            .count()
    }
}

fn read_tokens(path: &Path, agents: usize) -> Result<Vec<String>, AgentError> {
    let text = fs::read_to_string(path).map_err(|error| {
        AgentError::Config(format!(
            "cannot read tokens file {}: {error}",
            path.display()
        ))
    })?;
    let tokens: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if tokens.len() < agents {
        return Err(AgentError::Config(format!(
            "tokens file {} has {} tokens but {agents} agents were requested",
            path.display(),
            tokens.len()
        )));
    }
    let tokens: Vec<String> = tokens.into_iter().take(agents).collect();
    let mut seen = BTreeSet::new();
    for token in &tokens {
        if !seen.insert(token.clone()) {
            return Err(AgentError::Config(format!(
                "tokens file {} repeats a token; enrolment tokens are single-use",
                path.display()
            )));
        }
    }
    Ok(tokens)
}

/// One mock device slot on a simulated PC.
fn mock_device(agent: usize, slot: usize) -> DeviceRecord {
    let (vid, pid, class, name) = match slot % 4 {
        0 => ("046D", "C077", "Mouse", "G Pro X Superlight"),
        1 => ("046D", "C31C", "Keyboard", "G915 TKL"),
        2 => ("1038", "12AD", "AudioEndpoint", "Arctis Nova Pro"),
        _ => ("054C", "0CE6", "HIDClass", "DualSense Controller"),
    };
    let mut record = DeviceRecord::with_class(
        format!("USB\\VID_{vid}&PID_{pid}\\SIM-{agent:03}-{slot:02}"),
        class,
        "USB",
        true,
    );
    let mut properties = DeviceProperties::default();
    properties.insert(PROP_BUS_DESC, [name]);
    record.properties = properties;
    record
}

/// Runs every simulated agent and returns the combined result.
///
/// # Errors
///
/// Returns [`AgentError`] when the option set is invalid, the tokens file is
/// unusable or the data root cannot be prepared. A single agent's runtime error
/// is recorded in [`AgentSummary::error`] and does not stop the others.
pub fn run(options: &Options) -> Result<Summary, AgentError> {
    options.validate()?;
    let tokens = read_tokens(&options.tokens_file, options.agents)?;

    fs::create_dir_all(&options.data_root)?;
    if options.reset {
        for index in 0..options.agents {
            let directory = options.data_root.join(format!("sim-{index:03}"));
            if directory.exists() {
                fs::remove_dir_all(&directory)?;
            }
        }
    }
    for index in 0..options.agents {
        let directory = options.data_root.join(format!("sim-{index:03}"));
        if directory.exists() {
            return Err(AgentError::Config(format!(
                "simulation directory {} already exists; pass --reset or use a fresh --data-root",
                directory.display()
            )));
        }
    }

    let stop = Arc::new(AtomicBool::new(false));
    let started_wall = timestamp::now();
    let started = Instant::now();
    let options_ref = Arc::new(options.clone());

    // The watchdog closes the stop flag at the deadline so an agent blocked in
    // a slow call still exits after its current tick, and the run cannot
    // outlive its requested duration by more than one tick.
    let watchdog = {
        let stop = Arc::clone(&stop);
        let duration = options.duration;
        thread::spawn(move || {
            let deadline = Instant::now() + duration;
            while Instant::now() < deadline && !stop.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(50));
            }
            stop.store(true, Ordering::Release);
        })
    };

    let mut handles = Vec::with_capacity(options.agents);
    for (index, token) in tokens.into_iter().enumerate() {
        let options = Arc::clone(&options_ref);
        let stop = Arc::clone(&stop);
        handles.push(thread::spawn(move || {
            run_agent(index, &options, token, &stop)
        }));
    }

    let mut per_agent = Vec::with_capacity(options.agents);
    let mut batch_latency = LatencyHistogram::default();
    let mut join_failure: Option<String> = None;
    for handle in handles {
        match handle.join() {
            Ok((summary, histogram)) => {
                batch_latency.merge(&histogram);
                per_agent.push(summary);
            }
            Err(_) => {
                join_failure.get_or_insert_with(|| "a simulated agent panicked".to_owned());
            }
        }
    }
    // Workers have joined; stop the watchdog instead of waiting out the clock.
    stop.store(true, Ordering::Release);
    let _ = watchdog.join();
    per_agent.sort_by_key(|agent| agent.index);

    if let Some(message) = join_failure {
        return Err(AgentError::Runtime(message));
    }

    let mut totals = Totals::default();
    for agent in &per_agent {
        totals.ticks += agent.ticks;
        totals.enqueued += agent.enqueued;
        totals.dropped += agent.dropped;
        totals.health_samples += agent.health_samples;
        totals.heartbeats += agent.heartbeats;
        totals.batches += agent.batches;
        totals.events_delivered += agent.events_delivered;
        totals.duplicates += agent.duplicates;
        totals.failures += agent.failures;
        totals.rotations += agent.rotations;
        totals.outbox_depth += agent.outbox_depth as u64;
    }
    totals.batch_latency = batch_latency.summary();

    let summary = Summary {
        agents: options.agents,
        elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        tick_ms: u64::try_from(options.tick.as_millis()).unwrap_or(u64::MAX),
        toggle_ms: u64::try_from(options.toggle.as_millis()).unwrap_or(u64::MAX),
        started_at: timestamp::format(started_wall),
        ended_at: timestamp::format(timestamp::now()),
        totals,
        per_agent,
    };

    if let Some(path) = &options.summary_file
        && let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    if let Some(path) = &options.summary_file {
        let encoded = serde_json::to_string_pretty(&summary)
            .map_err(|error| AgentError::Runtime(format!("cannot encode summary: {error}")))?;
        fs::write(path, encoded)?;
    }

    Ok(summary)
}

fn run_agent(
    index: usize,
    options: &Options,
    token: String,
    stop: &AtomicBool,
) -> (AgentSummary, LatencyHistogram) {
    let machine_name = options.machine_name(index);
    let local_address = options.address_for(index);
    let mut summary = AgentSummary {
        index,
        machine_name: machine_name.clone(),
        pc_id: None,
        local_address: local_address.map(|address| address.to_string()),
        ticks: 0,
        enqueued: 0,
        dropped: 0,
        health_samples: 0,
        heartbeats: 0,
        batches: 0,
        events_delivered: 0,
        duplicates: 0,
        failures: 0,
        rotations: 0,
        outbox_depth: 0,
        link_state: "unstarted".to_owned(),
        batch_latency: LatencySummary::default(),
        error: None,
    };

    let directory = options.data_root.join(format!("sim-{index:03}"));
    if let Err(error) =
        prepare_agent_directory(options, &directory, &token, &machine_name, local_address)
    {
        summary.error = Some(error.to_string());
        return (summary, LatencyHistogram::default());
    }
    let config_path = directory.join(crate::config::CONFIG_FILE_NAME);
    let config = match AgentConfig::load(&config_path) {
        Ok(config) => config,
        Err(error) => {
            summary.error = Some(error.to_string());
            return (summary, LatencyHistogram::default());
        }
    };

    let devices: Vec<DeviceRecord> = (0..options.devices)
        .map(|slot| mock_device(index, slot))
        .collect();
    let source = MockDeviceSource::with_devices(devices.clone());
    let mut runtime = match Runtime::open(source, &config_path, config, timestamp::now()) {
        Ok(runtime) => runtime,
        Err(error) => {
            summary.error = Some(error.to_string());
            return (summary, LatencyHistogram::default());
        }
    };
    if let Some(address) = runtime.link().pc_id() {
        summary.pc_id = Some(address.to_string());
    }

    if !options.stagger.is_zero() {
        let delay = options
            .stagger
            .saturating_mul(u32::try_from(index).unwrap_or(u32::MAX));
        sleep_interruptible(stop, delay);
    }

    let started = Instant::now();
    let toggle_ms = u64::try_from(options.toggle.as_millis()).unwrap_or(0);
    // Spread toggles across the interval so agents do not all hit the server on
    // the same tick by construction.
    let phase_ms = if toggle_ms == 0 {
        0
    } else {
        (index as u64 * 37) % toggle_ms
    };
    let mut next_toggle = if toggle_ms == 0 {
        None
    } else {
        Some(started + Duration::from_millis(phase_ms))
    };
    let mut next_tick = Instant::now();
    let mut plugged = vec![true; devices.len()];
    let mut next_slot = index % devices.len();
    let mut delivered_duplicates = 0_u64;

    while !stop.load(Ordering::Acquire) && started.elapsed() < options.duration {
        let now_instant = Instant::now();
        if let Some(due) = next_toggle
            && now_instant >= due
        {
            let slot = next_slot % devices.len();
            next_slot = (next_slot + 1) % devices.len();
            let instance_id = devices[slot].instance_id.clone();
            if plugged[slot] {
                runtime.monitor_mut().source_mut().unplug(&instance_id);
                plugged[slot] = false;
            } else {
                runtime
                    .monitor_mut()
                    .source_mut()
                    .plug(devices[slot].clone());
                plugged[slot] = true;
            }
            next_toggle = Some(due + options.toggle);
        }

        match runtime.tick(timestamp::now()) {
            Ok(report) => absorb_tick(&mut summary, &report, &mut delivered_duplicates),
            Err(error) => {
                summary.error = Some(error.to_string());
                break;
            }
        }

        next_tick += options.tick;
        let after = Instant::now();
        if next_tick > after {
            sleep_interruptible(stop, next_tick - after);
        } else {
            next_tick = after;
        }
    }

    summary.link_state = runtime.link().state().as_str().to_owned();
    if let Some(pc_id) = runtime.link().pc_id() {
        summary.pc_id = Some(pc_id.to_string());
    }
    let counters = runtime.link().counters();
    summary.heartbeats = counters.heartbeats;
    summary.batches = counters.batches;
    summary.events_delivered = counters.events;
    summary.failures = counters.failures;
    summary.rotations = counters.rotations;
    summary.duplicates = delivered_duplicates;
    let histogram = runtime.link().batch_latency_histogram();
    summary.batch_latency = histogram.summary();

    match runtime.shutdown(timestamp::now()) {
        Ok(run) => {
            summary.ticks = run.counters.ticks;
            summary.enqueued = run.counters.enqueued;
            summary.dropped = run.counters.dropped;
            summary.health_samples = run.counters.health_samples;
            summary.outbox_depth = run.outbox_depth;
        }
        Err(error) => {
            if summary.error.is_none() {
                summary.error = Some(error.to_string());
            }
        }
    }
    (summary, histogram)
}

fn prepare_agent_directory(
    options: &Options,
    directory: &Path,
    token: &str,
    machine_name: &str,
    local_address: Option<Ipv4Addr>,
) -> Result<(), AgentError> {
    fs::create_dir_all(directory)?;
    let config = AgentConfig {
        data_dir: directory.to_path_buf(),
        // Fast settle times so a 30-second load run still produces device
        // events; production defaults are unchanged.
        presence: PresenceConfig {
            arrival_settle_ms: 150,
            removal_settle_ms: 150,
            silent_disappearance_grace_ms: 1_000,
        },
        server: ServerConfig {
            url: options.server_url.clone(),
            ca_cert: Some(options.ca_cert.clone()),
            enrollment_token: Some(token.to_owned()),
            machine_name: Some(machine_name.to_owned()),
            local_address: local_address.map(|address| address.to_string()),
            ..ServerConfig::default()
        },
        ..AgentConfig::default()
    };
    config.save(&directory.join(crate::config::CONFIG_FILE_NAME))?;
    Ok(())
}

fn absorb_tick(summary: &mut AgentSummary, report: &TickReport, duplicates: &mut u64) {
    summary.ticks = summary.ticks.saturating_add(1);
    summary.enqueued = summary
        .enqueued
        .saturating_add(u64::try_from(report.enqueued).unwrap_or(u64::MAX));
    *duplicates =
        duplicates.saturating_add(u64::try_from(report.link.duplicates).unwrap_or(u64::MAX));
}

fn sleep_interruptible(stop: &AtomicBool, duration: Duration) {
    let mut remaining = duration;
    while !remaining.is_zero() && !stop.load(Ordering::Acquire) {
        let slice = remaining.min(Duration::from_millis(50));
        thread::sleep(slice);
        remaining -= slice;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_options() -> Options {
        Options::default()
    }

    #[test]
    fn addresses_are_allocated_one_per_agent() {
        let mut options = base_options();
        options.local_address_base = Some(Ipv4Addr::new(127, 0, 0, 1));
        assert_eq!(options.address_for(0), Some(Ipv4Addr::new(127, 0, 0, 1)));
        assert_eq!(options.address_for(99), Some(Ipv4Addr::new(127, 0, 0, 100)));
        assert_eq!(
            options.address_for(253),
            Some(Ipv4Addr::new(127, 0, 0, 254))
        );
        assert_eq!(
            options.address_for(254),
            None,
            "the last octet must not reach .255"
        );
    }

    #[test]
    fn a_non_loopback_base_is_refused() {
        let mut options = base_options();
        options.server_url = "https://127.0.0.1:8443".to_owned();
        options.data_root = std::env::temp_dir();
        options.local_address_base = Some(Ipv4Addr::new(192, 168, 1, 10));
        let error = options
            .validate()
            .expect_err("a routable source address must not be accepted");
        assert!(error.to_string().contains("loopback"));
    }

    #[test]
    fn overflowing_the_loopback_range_is_refused() {
        let mut options = base_options();
        options.server_url = "https://127.0.0.1:8443".to_owned();
        options.data_root = std::env::temp_dir();
        options.agents = 10;
        options.local_address_base = Some(Ipv4Addr::new(127, 0, 0, 250));
        let error = options
            .validate()
            .expect_err("the last octet must not wrap into the next range");
        assert!(error.to_string().contains("overflow"));
    }

    #[test]
    fn agent_count_is_bounded() {
        let mut options = base_options();
        options.agents = MAX_AGENTS + 1;
        assert!(options.validate().is_err());
        options.agents = 0;
        assert!(options.validate().is_err());
    }

    fn tokens_file(name: &str, contents: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "krida-sim-tokens-{}-{name}.txt",
            std::process::id()
        ));
        fs::write(&path, contents).expect("write tokens");
        path
    }

    #[test]
    fn tokens_are_trimmed_and_truncated_to_the_agent_count() {
        let path = tokens_file("trim", "\n  token-a  \n\ntoken-b\ntoken-c\n");
        let tokens = read_tokens(&path, 2).expect("two tokens");
        let _ = fs::remove_file(&path);
        assert_eq!(tokens, vec!["token-a".to_owned(), "token-b".to_owned()]);
    }

    #[test]
    fn too_few_tokens_are_refused() {
        let path = tokens_file("short", "token-a\n");
        let error = read_tokens(&path, 2).expect_err("must refuse");
        let _ = fs::remove_file(&path);
        assert!(error.to_string().contains("has 1 tokens but 2 agents"));
    }

    #[test]
    fn a_repeated_token_is_refused() {
        let path = tokens_file("duplicate", "token-a\ntoken-a\n");
        let error = read_tokens(&path, 2).expect_err("must refuse");
        let _ = fs::remove_file(&path);
        assert!(error.to_string().contains("repeats a token"));
    }

    #[test]
    fn parse_rejects_an_unknown_flag_before_touching_files() {
        let arguments = vec![
            "--server".to_owned(),
            "https://127.0.0.1:8443".to_owned(),
            "--wat".to_owned(),
            "1".to_owned(),
        ];
        let error = Options::parse(&arguments).expect_err("must refuse");
        assert!(error.to_string().contains("unknown flag --wat"));
    }

    #[test]
    fn machine_names_are_numbered_and_prefixed() {
        let mut options = base_options();
        options.machine_prefix = "LAB".to_owned();
        assert_eq!(options.machine_name(0), "LAB-000");
        assert_eq!(options.machine_name(250), "LAB-250");
    }
}
