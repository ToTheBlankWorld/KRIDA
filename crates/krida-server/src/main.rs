//! KRIDA server entrypoint.

use anyhow::Context;
use tracing_subscriber::EnvFilter;

use krida_server::{AppState, Config, build_router, db, engine};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,krida_server=info")),
        )
        .with_target(false)
        .init();

    let config = Config::from_env()?;
    tracing::info!(addr = %config.bind_addr, "starting KRIDA server");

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
    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("could not bind {bind_addr}"))?;

    tracing::info!(addr = %bind_addr, "listening");

    axum::serve(
        listener,
        build_router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .context("server error")?;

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
