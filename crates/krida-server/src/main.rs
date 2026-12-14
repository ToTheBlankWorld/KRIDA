//! KRIDA server entrypoint.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, bail};
use tracing_subscriber::EnvFilter;

use krida_server::{AppState, Config, build_router, db, engine};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // `init` runs before logging, the database and the listener, because it is
    // the first command an operator runs on a new server and must work when
    // none of the other pieces are configured yet.
    if std::env::args().nth(1).as_deref() == Some("init") {
        return init_venue();
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,krida_server=info")),
        )
        .with_target(false)
        .init();

    let config = Config::from_env()?;
    tracing::info!(addr = %config.bind_addr, tls = config.tls.is_some(), "starting KRIDA server");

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
            tokio::spawn(async move {
                shutdown_signal().await;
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
                .with_graceful_shutdown(shutdown_signal())
                .await
                .context("server error")?;
        }
    }

    Ok(())
}

/// Generates the venue CA and server certificate, prints the fingerprint, stops.
///
/// A CLI has to report its result somewhere the operator can see, so this
/// function is the one place in the server allowed to write to standard output.
#[allow(clippy::print_stdout)]
fn init_venue() -> anyhow::Result<()> {
    let directory = std::env::args()
        .nth(2)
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

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }

    tracing::info!("shutdown signal received");
}
