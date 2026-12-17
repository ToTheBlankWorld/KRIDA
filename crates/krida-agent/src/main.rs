//! The KRIDA agent executable.
//!
//! Four entry points, one per audience:
//!
//! - no arguments — the Windows service entry point. This is what the SCM
//!   launches, and Windows requires the dispatcher to be registered on the
//!   main thread, so nothing else may run first.
//! - `console` — the same runtime, attached to a console, for development and
//!   for the lifecycle probe.
//! - `install` / `uninstall` — registration with the SCM. Requires elevation.
//! - `start` / `stop` / `status` — remote control of the registration.
//!
//! Diagnostics go to the console and to the log file the runtime writes; the
//! process never prints to a handle it has not checked, because a service has
//! no console and a failed write would abort the process.

use std::io::Write as _;
use std::process::ExitCode;
use std::sync::Arc;

use krida_agent::platform::service_host;
use krida_agent::service::{self, Control, SERVICE_NAME};
use krida_core::timestamp;

const USAGE: &str = "\
usage: krida-agent [command]

  (no command)            run as a Windows service (invoked by the SCM)
  console [--data-dir D]  run attached to the console until Ctrl+C
  install                 register the service (requires elevation)
  uninstall               stop and remove the service (requires elevation)
  start                   start the installed service
  stop                    stop the service
  status                  print the service state
  probe [--data-dir D]    print local state without changing it
  simulate [options]      run N synthetic agents against a server (load tests)
";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let command = arguments.first().map(String::as_str);

    let outcome = match command {
        None => return service_mode(),
        Some("console") => console_mode(&arguments[1..]),
        Some("install") => install(),
        Some("uninstall") => report(service_host::uninstall()),
        Some("start") => report(service_host::start()),
        Some("stop") => report(service_host::stop()),
        Some("status") => status(),
        Some("probe") => probe(&arguments[1..]),
        Some("simulate") => simulate(&arguments[1..]),
        Some("help" | "--help" | "-h") => {
            print(USAGE);
            Ok(())
        }
        Some(other) => {
            eprintln(&format!("unknown command: {other}"));
            print(USAGE);
            return ExitCode::from(2);
        }
    };

    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln(&format!("error: {error}"));
            ExitCode::FAILURE
        }
    }
}

/// Hands the process to the Service Control Manager.
fn service_mode() -> ExitCode {
    // No logging yet: the service host installs it once the configuration is
    // readable, and reports a failure where an operator can find it otherwise.
    match service_host::run_dispatcher() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln(&format!("error: {error}"));
            ExitCode::FAILURE
        }
    }
}

/// Runs the agent in the foreground.
fn console_mode(arguments: &[String]) -> Result<(), krida_agent::error::AgentError> {
    let data_dir = match arguments {
        [] => None,
        [flag, directory] if flag == "--data-dir" => Some(std::path::PathBuf::from(directory)),
        _ => {
            return Err(krida_agent::error::AgentError::Service(
                "usage: krida-agent console [--data-dir <directory>]".to_owned(),
            ));
        }
    };

    print("starting the agent in console mode; Ctrl+C stops it");
    let control = Arc::new(Control::new());
    service_host::install_stop_on_ctrl_c(Arc::clone(&control))?;
    let mut runtime = service::prepare(data_dir.as_deref(), true)?;
    let summary = service::drive(&mut runtime, &control, service::tick_interval())?;
    print(&format!(
        "stopped after {} ticks: {} events queued, {} dropped, {} undelivered",
        summary.counters.ticks,
        summary.counters.enqueued,
        summary.counters.dropped,
        summary.outbox_depth
    ));
    Ok(())
}

/// Registers the service.
fn install() -> Result<(), krida_agent::error::AgentError> {
    if !service_host::is_elevated() {
        return Err(krida_agent::error::AgentError::Service(
            "installation requires an elevated process".to_owned(),
        ));
    }

    let data_dir = krida_agent::config::default_data_dir();
    let executable = std::env::current_exe().map_err(|error| {
        krida_agent::error::AgentError::Service(format!(
            "cannot resolve the executable path: {error}"
        ))
    })?;
    service_host::install(&executable, &data_dir)?;
    print(&format!(
        "installed {SERVICE_NAME} with data directory {}",
        data_dir.display()
    ));
    Ok(())
}

/// Prints the SCM state.
fn status() -> Result<(), krida_agent::error::AgentError> {
    let state = service_host::state()?;
    print(&format!("{}: {state}", SERVICE_NAME));
    Ok(())
}

/// Prints the agent's local state without mutating it.
///
/// This is the command an operator runs when the dashboard says nothing is
/// happening: it answers "is there a configuration, did the last run end
/// cleanly, how many events are queued and what was the last thing the agent
/// saw" without opening the database for writing when the service holds it.
fn probe(arguments: &[String]) -> Result<(), krida_agent::error::AgentError> {
    let data_dir = match arguments {
        [] => None,
        [flag, directory] if flag == "--data-dir" => Some(std::path::PathBuf::from(directory)),
        _ => {
            return Err(krida_agent::error::AgentError::Service(
                "usage: krida-agent probe [--data-dir <directory>]".to_owned(),
            ));
        }
    };

    let (config_path, config) = service::load_config(data_dir.as_deref())?;
    let paths = config.resolve_paths()?;
    print(&format!("config: {}", config_path.display()));
    print(&format!("data_dir: {}", paths.data_dir.display()));
    print(&format!(
        "clean_shutdown_marker: {}",
        paths.shutdown_marker.exists()
    ));
    print(&format!("server_url: {}", config.server.url));
    match krida_agent::credential::Credential::load(&paths.credential_file) {
        Ok(Some(credential)) => print(&format!("enrolment: enrolled pc_id={}", credential.pc_id)),
        Ok(None) => print(&format!(
            "enrolment: not enrolled (token {})",
            if config
                .server
                .enrollment_token
                .as_ref()
                .is_some_and(|token| !token.trim().is_empty())
            {
                "present"
            } else {
                "absent"
            }
        )),
        Err(error) => print(&format!("enrolment_unavailable: {error}")),
    }

    if paths.outbox_db.exists() {
        match krida_agent::outbox::Outbox::open(&paths.outbox_db, config.outbox_limits()) {
            Ok(outbox) => {
                let depth = outbox.len()?;
                print(&format!("outbox_events: {depth}"));
                for stored in outbox.peek(5)? {
                    print(&format!(
                        "  seq={} kind={} occurred_at={} device={}",
                        stored.seq,
                        stored.event.kind.code(),
                        timestamp::format(stored.event.occurred_at),
                        stored
                            .event
                            .device
                            .as_ref()
                            .map_or("-", |device| device.key.as_str())
                    ));
                }
                if depth > 5 {
                    print(&format!("  ... {} more", depth - 5));
                }
            }
            Err(error) => {
                // The usual cause is the running service holding the file.
                print(&format!("outbox_unavailable: {error}"));
            }
        }
    } else {
        print("outbox_events: absent");
    }

    match krida_agent::health::read_snapshot(&paths.health_file) {
        Ok(Some(snapshot)) => {
            print(&format!(
                "health: sampled_at={} cpu={:.1}% memory_used={} of {} devices={} outbox_depth={} overflow={} uptime_secs={}",
                timestamp::format(snapshot.sampled_at),
                snapshot.cpu_percent,
                snapshot.memory_used_bytes,
                snapshot.memory_total_bytes,
                snapshot.device_count,
                snapshot.outbox_depth,
                snapshot.outbox_overflow,
                snapshot.uptime_secs
            ));
        }
        Ok(None) => print("health: absent"),
        Err(error) => print(&format!("health_unavailable: {error}")),
    }
    Ok(())
}

/// Runs the multi-agent load simulator.
fn simulate(arguments: &[String]) -> Result<(), krida_agent::error::AgentError> {
    let options = krida_agent::simulator::Options::parse(arguments)?;
    let summary = krida_agent::simulator::run(&options)?;
    let totals = &summary.totals;
    let latency = &totals.batch_latency;
    print(&format!(
        "simulation: agents={} elapsed_ms={} ticks={} enqueued={} delivered={} duplicates={} batches={} heartbeats={} failures={} dropped={} outbox_depth={} errors={} batch_p50_ms={:.3} batch_p95_ms={:.3} batch_p99_ms={:.3} batch_max_ms={:.3}",
        summary.agents,
        summary.elapsed_ms,
        totals.ticks,
        totals.enqueued,
        totals.events_delivered,
        totals.duplicates,
        totals.batches,
        totals.heartbeats,
        totals.failures,
        totals.dropped,
        totals.outbox_depth,
        summary.errors(),
        latency.p50_ms,
        latency.p95_ms,
        latency.p99_ms,
        latency.max_ms
    ));
    for agent in &summary.per_agent {
        if let Some(error) = &agent.error {
            print(&format!(
                "  agent {} ({}): error: {error}",
                agent.index, agent.machine_name
            ));
        }
    }
    if summary.errors() > 0 {
        return Err(krida_agent::error::AgentError::Runtime(format!(
            "{} simulated agent(s) reported an error",
            summary.errors()
        )));
    }
    Ok(())
}

fn report(
    outcome: Result<(), krida_agent::error::AgentError>,
) -> Result<(), krida_agent::error::AgentError> {
    outcome.map(|()| print("ok"))
}

/// Writes a line to stdout when there is a stdout to write to.
fn print(message: &str) {
    let mut stdout = std::io::stdout();
    // A service process has no console; a closed stdout is not an error worth
    // failing a command over.
    let _ = writeln!(stdout, "{message}");
}

/// Writes a line to stderr, best effort.
fn eprintln(message: &str) {
    let mut stderr = std::io::stderr();
    let _ = writeln!(stderr, "{message}");
}
