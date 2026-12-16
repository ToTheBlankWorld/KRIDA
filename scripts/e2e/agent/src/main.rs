//! Deterministic single-PC agent for the Stage 14 acceptance harness.
//!
//! This binary runs the real agent runtime (`Runtime<MockDeviceSource>`) with
//! the same outbox, TLS transport, enrolment and alert pipeline the shipped
//! agent uses, but with three scripted serial-bearing peripherals (mouse,
//! keyboard, headset) and a loopback control channel. Each PC is its own
//! process, so the acceptance script can stop one machine without touching the
//! others.
//!
//! It is a test harness, not a product feature. The mock source proves the
//! pipeline from device decision to dashboard; it is never evidence about a
//! SetupAPI notification or physical USB removal. Those remain Windows
//! hardware checks and are reported as not tested where no physical hardware
//! existed (see `docs/PROJECT_STATUS.md`).
//!
//! Control protocol (one line, one JSON reply):
//!
//! - `unplug mouse|keyboard|headset`
//! - `plug mouse|keyboard|headset`
//! - `state`
//! - `shutdown` (graceful runtime shutdown, then exit)
//!
//! The harness writes `harness-started.json` once the runtime is open and
//! `harness-summary.json` after a graceful shutdown.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use krida_core::timestamp;
use krida_agent::config::{
    AgentConfig, CONFIG_FILE_NAME, LoggingConfig, PresenceConfig, ServerConfig,
};
use krida_agent::platform::mock::MockDeviceSource;
use krida_agent::service::Runtime;
use krida_core::inventory::{DeviceProperties, DeviceRecord, PROP_BUS_DESC, PROP_SERIAL};

/// Per-peripheral definition for one simulated PC.
struct DeviceSpec {
    name: &'static str,
    class: &'static str,
    description: &'static str,
    slot: &'static str,
    serial_suffix: &'static str,
}

const DEVICE_SPECS: [DeviceSpec; 3] = [
    DeviceSpec {
        name: "mouse",
        class: "Mouse",
        description: "G Pro X Superlight",
        slot: "MOUSE",
        serial_suffix: "MOUSE",
    },
    DeviceSpec {
        name: "keyboard",
        class: "Keyboard",
        description: "G915 TKL",
        slot: "KEYBOARD",
        serial_suffix: "KEYBOARD",
    },
    DeviceSpec {
        name: "headset",
        class: "HIDClass",
        description: "KRIDA Gaming Headset",
        slot: "HEADSET",
        serial_suffix: "HEADSET",
    },
];

/// Builds one mock peripheral whose stable identity is `serial:<prefix>-<slot>`.
///
/// The serial property is deliberate: devices without one resolve to a
/// topology key, which the asset register refuses to prefill because it cannot
/// follow the device across ports.
fn mock_device(prefix: &str, spec: &DeviceSpec) -> DeviceRecord {
    let (vid, pid) = match spec.name {
        "mouse" => ("046D", "C077"),
        "keyboard" => ("046D", "C31C"),
        _ => ("1038", "12AD"),
    };
    let mut record = DeviceRecord::with_class(
        format!("USB\\VID_{vid}&PID_{pid}\\{prefix}-{}", spec.slot),
        spec.class,
        "USB",
        true,
    );
    let mut properties = DeviceProperties::default();
    properties.insert(PROP_BUS_DESC, [spec.description]);
    properties.insert(PROP_SERIAL, [format!("{prefix}-{}", spec.serial_suffix)]);
    record.properties = properties;
    record
}

struct Options {
    data_dir: PathBuf,
    server: Option<String>,
    ca: Option<PathBuf>,
    token: Option<String>,
    machine_name: Option<String>,
    serial_prefix: Option<String>,
    control_port: u16,
    tick_ms: u64,
    heartbeat_secs: Option<u64>,
}

fn parse_args() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let mut options = Options {
        data_dir: PathBuf::new(),
        server: None,
        ca: None,
        token: None,
        machine_name: None,
        serial_prefix: None,
        control_port: 0,
        tick_ms: 200,
        heartbeat_secs: None,
    };
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--data-dir" => options.data_dir = PathBuf::from(value),
            "--server" => options.server = Some(value),
            "--ca" => options.ca = Some(PathBuf::from(value)),
            "--token" => options.token = Some(value),
            "--machine-name" => options.machine_name = Some(value),
            "--serial-prefix" => options.serial_prefix = Some(value),
            "--control-port" => {
                options.control_port = value
                    .parse()
                    .map_err(|_| format!("--control-port expects a port, got {value:?}"))?;
            }
            "--tick-ms" => {
                options.tick_ms = value
                    .parse()
                    .map_err(|_| format!("--tick-ms expects a number, got {value:?}"))?;
            }
            "--heartbeat-secs" => {
                options.heartbeat_secs =
                    Some(value.parse().map_err(|_| {
                        format!("--heartbeat-secs expects a number, got {value:?}")
                    })?);
            }
            other => return Err(format!("unknown flag {other}")),
        }
    }
    if options.data_dir.as_os_str().is_empty() || !options.data_dir.is_absolute() {
        return Err("--data-dir must be an absolute directory".to_owned());
    }
    if options.tick_ms == 0 {
        return Err("--tick-ms must be at least 1".to_owned());
    }
    Ok(options)
}

/// Loads the existing agent configuration or creates it on first start.
///
/// A restart after an abrupt stop must not need the operator token again, so
/// an existing `agent.toml` is loaded as-is. The acceptance script removes the
/// whole evidence directory between runs.
fn load_or_create_config(options: &Options) -> Result<(PathBuf, AgentConfig), String> {
    fs::create_dir_all(&options.data_dir).map_err(|error| error.to_string())?;
    let config_path = options.data_dir.join(CONFIG_FILE_NAME);
    if config_path.is_file() {
        let config = AgentConfig::load(&config_path).map_err(|error| error.to_string())?;
        return Ok((config_path, config));
    }

    let server = options
        .server
        .clone()
        .ok_or_else(|| "--server is required on first start".to_owned())?;
    let ca = options
        .ca
        .clone()
        .ok_or_else(|| "--ca is required on first start".to_owned())?;
    let token = options
        .token
        .clone()
        .ok_or_else(|| "--token is required on first start".to_owned())?;
    let machine_name = options
        .machine_name
        .clone()
        .ok_or_else(|| "--machine-name is required on first start".to_owned())?;
    let heartbeat_secs = options.heartbeat_secs.unwrap_or(5);

    let config = AgentConfig {
        data_dir: options.data_dir.clone(),
        // Fast settle times so the acceptance run finishes in minutes rather
        // than tens of minutes. Production defaults are unchanged.
        presence: PresenceConfig {
            arrival_settle_ms: 150,
            removal_settle_ms: 150,
            silent_disappearance_grace_ms: 1_000,
        },
        logging: LoggingConfig {
            level: krida_agent::config::LogLevel::Debug,
            ..LoggingConfig::default()
        },
        server: ServerConfig {
            url: server,
            ca_cert: Some(ca),
            enrollment_token: Some(token),
            machine_name: Some(machine_name),
            heartbeat_secs,
            request_timeout_secs: 2.min(heartbeat_secs.saturating_sub(1).max(1)),
            batch_size: 50,
            retry_base_secs: 1,
            retry_max_secs: 4,
            rotate_after_hours: 720,
            ..ServerConfig::default()
        },
        ..AgentConfig::default()
    };
    config
        .save(&config_path)
        .map_err(|error| error.to_string())?;
    Ok((config_path, config))
}

/// Writes a JSON value atomically to `path`; harness diagnostics only.
fn write_json(path: &Path, value: &serde_json::Value) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        let _ = fs::write(path, text);
    }
}

struct Harness {
    runtime: Runtime<MockDeviceSource>,
    records: Vec<(String, DeviceRecord, bool)>,
    ticks: u64,
    enqueued: u64,
    dropped: u64,
    summary_path: PathBuf,
}

impl Harness {
    fn state_json(&self) -> serde_json::Value {
        let counters = self.runtime.link().counters();
        let outbox_depth = self.runtime.outbox().len().unwrap_or(usize::MAX);
        serde_json::json!({
            "ok": true,
            "ticks": self.ticks,
            "enqueued": self.enqueued,
            "dropped": self.dropped,
            "health_samples": self.runtime.counters().health_samples,
            "outbox_depth": outbox_depth,
            "link_state": self.runtime.link().state().as_str(),
            "pc_id": self.runtime.link().pc_id().map(|id| id.to_string()),
            "heartbeats": counters.heartbeats,
            "batches": counters.batches,
            "events_delivered": counters.events,
            "failures": counters.failures,
            "rotations": counters.rotations,
            "plugged": self
                .records
                .iter()
                .map(|(name, _, plugged)| serde_json::json!({ "device": name, "plugged": plugged }))
                .collect::<Vec<_>>(),
        })
    }

    fn set_plugged(&mut self, name: &str, plug: bool) -> Result<serde_json::Value, String> {
        let Some(index) = self.records.iter().position(|(slot, _, _)| slot == name) else {
            return Err(format!(
                "unknown device {name:?}; expected mouse, keyboard or headset"
            ));
        };
        let (_, record, already) = &self.records[index];
        if *already == plug {
            return Err(format!(
                "{name} is already {}",
                if plug { "plugged" } else { "unplugged" }
            ));
        }
        let record = record.clone();
        if plug {
            self.runtime.monitor_mut().source_mut().plug(record.clone());
        } else {
            self.runtime
                .monitor_mut()
                .source_mut()
                .unplug(&record.instance_id);
        }
        self.records[index].2 = plug;
        let serial = record.properties.first(PROP_SERIAL).map(str::to_owned);
        Ok(serde_json::json!({
            "ok": true,
            "device": name,
            "action": if plug { "plug" } else { "unplug" },
            "instance_id": record.instance_id,
            "stable_key": serial.map(|serial| format!("serial:{serial}")),
            "at": timestamp::format(timestamp::now()),
        }))
    }

    fn tick(&mut self) {
        match self.runtime.tick(timestamp::now()) {
            Ok(report) => {
                self.ticks += 1;
                self.enqueued += u64::try_from(report.enqueued).unwrap_or(u64::MAX);
            }
            Err(error) => {
                eprintln!("harness runtime tick failed: {error}");
            }
        }
    }

    fn shutdown(mut self) -> serde_json::Value {
        let outcome = self.runtime.shutdown(timestamp::now());
        let value = match outcome {
            Ok(summary) => serde_json::json!({
                "ok": true,
                "stopped_at": timestamp::format(summary.stopped_at),
                "previous_run_crashed": summary.previous_run_crashed,
                "ticks": summary.counters.ticks,
                "enqueued": summary.counters.enqueued,
                "dropped": summary.counters.dropped,
                "health_samples": summary.counters.health_samples,
                "outbox_depth": summary.outbox_depth,
                "link_state": self.runtime.link().state().as_str(),
                "pc_id": self.runtime.link().pc_id().map(|id| id.to_string()),
            }),
            Err(error) => serde_json::json!({ "ok": false, "error": error.to_string() }),
        };
        write_json(&self.summary_path, &value);
        value
    }
}

fn reply(stream: &mut TcpStream, value: &serde_json::Value) {
    let mut line = serde_json::to_string(value).unwrap_or_else(|_| "{\"ok\":false}".to_owned());
    line.push('\n');
    let _ = stream.write_all(line.as_bytes());
    let _ = stream.flush();
}

/// Reads a single control command line; returns `None` for an empty connection.
fn read_command(stream: &TcpStream) -> Option<String> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim().to_owned()),
    }
}

fn main() {
    let options = match parse_args() {
        Ok(options) => options,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(2);
        }
    };
    let (config_path, config) = match load_or_create_config(&options) {
        Ok(pair) => pair,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(2);
        }
    };
    let paths = match config.resolve_paths() {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(2);
        }
    };
    let log = match krida_agent::logging::init(&config.logging, &paths, true) {
        Ok(log) => log,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(2);
        }
    };

    let serial_prefix = match options.serial_prefix.clone() {
        Some(prefix) if !prefix.is_empty() => prefix,
        _ => {
            eprintln!("error: --serial-prefix is required");
            std::process::exit(2);
        }
    };

    let devices: Vec<DeviceRecord> = DEVICE_SPECS
        .iter()
        .map(|spec| mock_device(&serial_prefix, spec))
        .collect();
    let source = MockDeviceSource::with_devices(devices.clone());
    let mut runtime = match Runtime::open(source, &config_path, config, timestamp::now()) {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    };
    runtime.set_log_handle(log);

    let listener = match TcpListener::bind(("127.0.0.1", options.control_port)) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("error: cannot bind control listener: {error}");
            std::process::exit(1);
        }
    };
    let _ = listener.set_nonblocking(true);
    let control_port = listener
        .local_addr()
        .map(|address| address.port())
        .unwrap_or(options.control_port);
    let started_path = paths.data_dir.join("harness-started.json");
    write_json(
        &started_path,
        &serde_json::json!({
            "pid": std::process::id(),
            "control_port": control_port,
            "data_dir": paths.data_dir,
            "config_path": config_path,
            "serial_prefix": serial_prefix,
            "started_at": timestamp::format(timestamp::now()),
            "devices": DEVICE_SPECS.iter().map(|spec| serde_json::json!({
                "name": spec.name,
                "category_hint": spec.class,
                "serial": format!("{serial_prefix}-{}", spec.serial_suffix),
            })).collect::<Vec<_>>(),
        }),
    );

    let records = DEVICE_SPECS
        .iter()
        .zip(devices)
        .map(|(spec, record)| (spec.name.to_owned(), record, true))
        .collect();
    let mut harness = Harness {
        runtime,
        records,
        ticks: 0,
        enqueued: 0,
        dropped: 0,
        summary_path: paths.data_dir.join("harness-summary.json"),
    };

    let tick_interval = Duration::from_millis(options.tick_ms);
    let mut next_tick = Instant::now();
    let mut should_stop = false;
    while !should_stop {
        loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let command = read_command(&stream).unwrap_or_default();
                    let response = if command == "shutdown" || command == "quit" {
                        should_stop = true;
                        serde_json::json!({ "ok": true, "action": "shutdown" })
                    } else if command == "state" {
                        harness.state_json()
                    } else if let Some(device) = command.strip_prefix("unplug ") {
                        match harness.set_plugged(device.trim(), false) {
                            Ok(value) => value,
                            Err(error) => serde_json::json!({ "ok": false, "error": error }),
                        }
                    } else if let Some(device) = command.strip_prefix("plug ") {
                        match harness.set_plugged(device.trim(), true) {
                            Ok(value) => value,
                            Err(error) => serde_json::json!({ "ok": false, "error": error }),
                        }
                    } else {
                        serde_json::json!({ "ok": false, "error": format!("unknown command {command:?}") })
                    };
                    reply(&mut stream, &response);
                    if should_stop {
                        break;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        if should_stop {
            break;
        }

        let now = Instant::now();
        if now >= next_tick {
            harness.tick();
            next_tick = now + tick_interval;
        }

        let remaining = next_tick.saturating_duration_since(Instant::now());
        if !remaining.is_zero() {
            std::thread::sleep(remaining.min(Duration::from_millis(20)));
        }
    }

    let summary = harness.shutdown();
    if summary.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        eprintln!("harness shutdown failed: {summary}");
        std::process::exit(1);
    }
}
