//! KRIDA server entrypoint.
//!
//! Commands:
//!
//! - no arguments — run in the foreground (console/development)
//! - `init [directory]` — generate the venue CA and server certificate
//! - `rotate-server [directory]` — issue a new server certificate under the existing venue CA
//! - `rotate-ca [directory]` — replace the venue CA with a cross-signed overlap
//! - `retire-ca [directory]` — finish a CA rollover and remove old-root trust
//! - `service install|uninstall|start|stop|status` — Windows service control
//! - `service run` — service entry point invoked by the Service Control Manager
//!
//! In service mode the configuration is read from
//! `%ProgramData%\KRIDA-Server\server.env` by
//! [`service_host`](service_host) so a password never has to sit in the
//! machine-wide environment shared with interactive users.

mod service_host;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, bail};
use tracing_subscriber::EnvFilter;

use krida_server::{AppState, Config, build_router, db, engine};

/// Directory the Windows service reads `server.env` from.
pub const SERVICE_DATA_DIR_NAME: &str = "KRIDA-Server";

#[allow(clippy::print_stderr)]
fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match arguments.first().map(String::as_str) {
        None => run_console(),
        Some("init") => init_venue(arguments.get(1)),
        Some("rotate-server") => rotate_venue_server(arguments.get(1)),
        Some("rotate-ca") => rotate_venue_ca(arguments.get(1)),
        Some("retire-ca") => retire_venue_ca(arguments.get(1)),
        Some("service") => handle_service(&arguments[1..]),
        Some(other) => Err(anyhow::anyhow!("unknown command: {other}")),
    };

    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // A service has no console; when logging is installed this line is
            // also recorded, and when configuration failed before logging the
            // service wrapper records it in startup-error.log.
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the server in the foreground with configuration from the environment.
fn run_console() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    let _log_guard = init_logging(&config)?;
    tracing::info!(
        addr = %config.bind_addr,
        tls = config.tls.is_some(),
        "starting KRIDA server"
    );

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    runtime.block_on(async move {
        tokio::spawn(async move {
            let _ = tokio::signal::ctrl_c().await;
            let _ = shutdown_tx.send(true);
        });
        run_server(config, shutdown_rx).await
    })
}

/// Handles the `service` subcommand family.
///
/// This is a CLI entry point; printing the reported state is its output.
#[allow(clippy::print_stdout)]
fn handle_service(arguments: &[String]) -> anyhow::Result<()> {
    match arguments.first().map(String::as_str) {
        Some("install") => service_host::install(),
        Some("uninstall") => service_host::uninstall(),
        Some("start") => service_host::start(),
        Some("stop") => service_host::stop(),
        Some("status") => {
            let state = service_host::state()?;
            println!("{}: {state}", service_host::SERVICE_NAME);
            Ok(())
        }
        Some("run") => service_host::run_service(),
        _ => bail!("usage: krida-server service install|uninstall|start|stop|status|run"),
    }
}

/// Initializes logging, optionally to daily files when `KRIDA_LOG_DIR` is set.
///
/// The returned guard must stay alive for the process lifetime; dropping it
/// stops the background appender thread.
fn init_logging(
    config: &Config,
) -> anyhow::Result<Option<tracing_appender::non_blocking::WorkerGuard>> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,krida_server=info"));
    if let Some(directory) = &config.log_dir {
        std::fs::create_dir_all(directory)
            .with_context(|| format!("cannot create log directory {}", directory.display()))?;
        let appender = tracing_appender::rolling::daily(directory, "krida-server.log");
        let (writer, guard) = tracing_appender::non_blocking(appender);
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .with_ansi(false)
            .with_writer(writer)
            .init();
        Ok(Some(guard))
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .init();
        Ok(None)
    }
}

/// Runs the HTTP/TLS listener until `shutdown` flips to true.
async fn run_server(
    config: Config,
    shutdown: tokio::sync::watch::Receiver<bool>,
) -> anyhow::Result<()> {
    let pool = db::connect(&config.database_url).await?;
    db::ping(&pool).await?;
    tracing::info!("database ready");

    if !config.cookie_secure {
        tracing::warn!(
            "KRIDA_COOKIE_SECURE=false: session cookies may cross the network in clear text"
        );
    }

    let state = AppState::new(pool, config);
    engine::spawn(state.clone());

    let bind_addr = state.config.bind_addr;
    let tls = state.config.tls.clone();
    let app = build_router(state).into_make_service_with_connect_info::<SocketAddr>();

    match tls {
        Some(tls) => {
            let rustls =
                axum_server::tls_rustls::RustlsConfig::from_pem_file(&tls.cert_path, &tls.key_path)
                    .await
                    .with_context(|| {
                        format!(
                            "cannot load TLS material from {} and {}",
                            tls.cert_path.display(),
                            tls.key_path.display()
                        )
                    })?;

            let handle = axum_server::Handle::new();
            let graceful = handle.clone();
            let shutdown_for_task = async move { wait_for_shutdown(shutdown).await };
            tokio::spawn(async move {
                shutdown_for_task.await;
                // Give in-flight requests time to finish; a heartbeat that is
                // cut off mid-write is a dropped heartbeat for no reason.
                graceful.graceful_shutdown(Some(Duration::from_secs(10)));
            });

            tracing::info!(addr = %bind_addr, "listening with TLS");
            axum_server::bind_rustls(bind_addr, rustls)
                .handle(handle)
                .serve(app)
                .await
                .context("TLS server error")?;
        }
        None => {
            if !bind_addr.ip().is_loopback() {
                // Config refuses this, but the check is repeated where the
                // socket is actually created: a future refactor must not be
                // able to open a plaintext LAN listener by accident.
                bail!("refusing to serve plaintext on {bind_addr}");
            }

            let listener = tokio::net::TcpListener::bind(bind_addr)
                .await
                .with_context(|| format!("could not bind {bind_addr}"))?;

            tracing::info!(addr = %bind_addr, "listening on loopback without TLS");
            axum::serve(listener, app)
                .with_graceful_shutdown(wait_for_shutdown(shutdown))
                .await
                .context("server error")?;
        }
    }

    Ok(())
}

/// Completes when the shutdown watch flips to true.
async fn wait_for_shutdown(shutdown: tokio::sync::watch::Receiver<bool>) {
    let mut shutdown = shutdown;
    if *shutdown.borrow() {
        return;
    }
    while shutdown.changed().await.is_ok() {
        if *shutdown.borrow() {
            tracing::info!("shutdown signal received");
            return;
        }
    }
}

/// Generates the venue CA and server certificate, prints the fingerprint, stops.
///
/// A CLI has to report its result somewhere the operator can see, so this
/// function is the one place in the server allowed to write to standard output.
#[allow(clippy::print_stdout)]
fn init_venue(directory_argument: Option<&String>) -> anyhow::Result<()> {
    let directory = directory_argument
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("KRIDA_PKI_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("pki"));

    let names: Vec<String> = match std::env::var("KRIDA_TLS_NAMES") {
        Ok(raw) => raw
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        Err(_) => vec!["localhost".to_owned()],
    };

    let material = krida_server::pki::generate(&directory, &names)?;

    println!("venue PKI written to {}", material.directory.display());
    println!("  CA certificate : {}", material.ca_path.display());
    println!("  server cert    : {}", material.server_cert_path.display());
    println!("  server key     : {}", material.server_key_path.display());
    println!("  CA fingerprint : {}", material.ca_fingerprint);
    println!();
    println!("Copy the CA certificate to every gaming PC and set on the server:");
    println!("  KRIDA_TLS_CERT={}", material.server_cert_path.display());
    println!("  KRIDA_TLS_KEY={}", material.server_key_path.display());
    println!("Names in the certificate: {}", names.join(", "));
    Ok(())
}

/// Issues a new server certificate signed by the existing venue CA.
///
/// The CA is never rewritten, so enrolled agents keep trusting the server while
/// an expiring leaf is renewed or new SAN names are added.
#[allow(clippy::print_stdout)]
fn rotate_venue_server(directory_argument: Option<&String>) -> anyhow::Result<()> {
    let directory = directory_argument
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("KRIDA_PKI_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("pki"));

    let names: Vec<String> = match std::env::var("KRIDA_TLS_NAMES") {
        Ok(raw) => raw
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        Err(_) => vec!["localhost".to_owned()],
    };

    let material = krida_server::pki::rotate_server(&directory, &names)?;

    println!("venue CA kept at {}", material.ca_path.display());
    println!("  server cert    : {}", material.server_cert_path.display());
    println!("  server key     : {}", material.server_key_path.display());
    println!("  CA fingerprint : {}", material.ca_fingerprint);
    println!("Names in the certificate: {}", names.join(", "));
    println!("Restart the KRIDA server so it loads the new certificate.");
    Ok(())
}

/// Replaces the venue CA with a new root cross-signed by the old one.
///
/// The new root is distributed as `venue-ca.pem`; the old root keeps trusting
/// the server through the cross-signed certificate until `retire-ca` runs.
#[allow(clippy::print_stdout)]
fn rotate_venue_ca(directory_argument: Option<&String>) -> anyhow::Result<()> {
    let directory = directory_argument
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("KRIDA_PKI_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("pki"));

    let names: Vec<String> = match std::env::var("KRIDA_TLS_NAMES") {
        Ok(raw) => raw
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        Err(_) => vec!["localhost".to_owned()],
    };

    let rotation = krida_server::pki::rotate_ca(&directory, &names)?;

    println!("venue CA rotated in {}", rotation.directory.display());
    println!("  new CA cert         : {}", rotation.ca_path.display());
    println!("  rollover cert       : {}", rotation.cross_path.display());
    println!(
        "  server cert         : {}",
        rotation.server_cert_path.display()
    );
    println!(
        "  server key          : {}",
        rotation.server_key_path.display()
    );
    println!("  old CA fingerprint  : {}", rotation.old_ca_fingerprint);
    println!("  new CA fingerprint  : {}", rotation.new_ca_fingerprint);
    println!("Names in the certificate: {}", names.join(", "));
    println!();
    println!(
        "The server now presents the new leaf followed by the cross-signed CA; agents pinned to either root trust it."
    );
    println!(
        "Distribute the new CA certificate to every gaming PC and owner trust store, replacing the old venue-ca.pem."
    );
    println!(
        "Re-grant LocalService read access to server.pem and server.key (or re-run install-server.ps1), then restart the KRIDA server."
    );
    println!(
        "Run `krida-server retire-ca` once every agent and browser trusts the new CA; agents still pinned to the old root will stop being trusted."
    );
    Ok(())
}

/// Ends a CA rollover by removing the cross-signed certificate and old-root trust.
#[allow(clippy::print_stdout)]
fn retire_venue_ca(directory_argument: Option<&String>) -> anyhow::Result<()> {
    let directory = directory_argument
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("KRIDA_PKI_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("pki"));

    let retirement = krida_server::pki::retire_ca(&directory)?;

    println!(
        "venue CA rollover retired in {}",
        retirement.directory.display()
    );
    println!("  CA certificate      : {}", retirement.ca_path.display());
    println!(
        "  removed rollover cert: {}",
        retirement.removed_cross_path.display()
    );
    println!("  CA fingerprint      : {}", retirement.ca_fingerprint);
    println!();
    println!(
        "server.pem now presents the leaf only; restart the KRIDA server so old-root trust ends, then agents still pinned to the old root fail the handshake until given the new venue-ca.pem."
    );
    println!(
        "Re-grant LocalService read access to server.pem if it was rewritten (or re-run install-server.ps1)."
    );
    Ok(())
}

/// Writes a startup failure where a service operator can find it.
///
/// The service configuration may fail before logging is installed; this is the
/// fallback record in the service data directory.
#[cfg(windows)]
pub(crate) fn record_service_failure(message: &str) {
    use std::io::Write as _;

    // Inside `logs`, not the data root: LocalService has modify access to the
    // log directory and read-only traversal of the data directory, so a
    // failure before logging starts can still be recorded.
    let directory = service_host::data_dir().join("logs");
    let path = directory.join("startup-error.log");
    let line = format!(
        "{} krida-server failed: {message}\n",
        krida_core::timestamp::format(krida_core::timestamp::now())
    );
    let _ = std::fs::create_dir_all(&directory);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}
