//! Runtime configuration.
//!
//! Configuration comes from the environment, is validated once at startup, and
//! is then immutable. A setting the process cannot honour is a startup failure,
//! never a warning buried in a log line.

use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};

/// Default bind address: loopback only.
///
/// The server holds the fleet's inventory; it must not be reachable from the
/// network until an operator deliberately says so.
pub const DEFAULT_BIND: &str = "127.0.0.1:8080";

/// Default dashboard session lifetime, in hours.
pub const DEFAULT_SESSION_TTL_HOURS: u64 = 12;

/// Default interval at which agents report liveness, in seconds.
pub const DEFAULT_HEARTBEAT_SECS: u32 = 15;

/// Default grace period before a silent PC is treated as offline, in seconds.
///
/// Three missed heartbeats: long enough that a single dropped packet does not
/// raise an alert, short enough that a stolen machine is noticed quickly.
pub const DEFAULT_OFFLINE_AFTER_SECS: u64 = 45;

/// Default time host health samples are kept, in days.
///
/// An agent samples once a minute, so 90 days is about 130 000 rows per PC. A
/// venue of 100 machines therefore holds roughly 13 million rows, which is
/// small for PostgreSQL and enough for a term-over-term comparison.
pub const DEFAULT_HEALTH_RETENTION_DAYS: u64 = 90;

/// Default time the event log is kept, in days.
///
/// One year: the product's own timeline talks about a term, and an owner asked
/// "who was on PC-07 last March" needs the answer. The purge is a sweep, not a
/// cascade, and the retention is reported on the history screen so an empty
/// table is never mistaken for "nothing happened".
pub const DEFAULT_EVENT_RETENTION_DAYS: u64 = 365;

/// Default directory containing the built dashboard.
///
/// Relative to the process working directory, which is how the Windows service
/// and the development server are both started. A deployment that puts the build
/// elsewhere sets `KRIDA_WEB_DIR`.
pub const DEFAULT_WEB_DIR: &str = "web/dist";

/// Certificate and key the listener should present, from
/// `KRIDA_TLS_CERT` and `KRIDA_TLS_KEY`.
#[derive(Debug, Clone)]
pub struct TlsPaths {
    /// PEM certificate chain, leaf first.
    pub cert_path: PathBuf,
    /// PEM private key for the leaf certificate.
    pub key_path: PathBuf,
}

/// Validated server configuration.
#[derive(Debug, Clone)]
pub struct Config {
    /// PostgreSQL connection string.
    pub database_url: String,
    /// Address the HTTP listener binds to.
    pub bind_addr: SocketAddr,
    /// TLS material, when the listener should terminate TLS itself.
    pub tls: Option<TlsPaths>,
    /// How long a dashboard session stays valid.
    pub session_ttl: Duration,
    /// Heartbeat interval advertised to agents.
    pub heartbeat_interval_secs: u32,
    /// Silence after which a PC is considered offline.
    pub offline_after: Duration,
    /// Whether the session cookie carries the Secure attribute.
    ///
    /// Defaults to true. A LAN deployment over plain HTTP must set
    /// KRIDA_COOKIE_SECURE=false, and the server logs that decision loudly at
    /// startup because it means the session cookie can cross the wire in clear.
    pub cookie_secure: bool,
    /// Directory containing the built dashboard (`index.html` and `assets/`).
    pub web_dir: PathBuf,
    /// Days of host health samples the server keeps.
    pub health_retention_days: u32,
    /// Days of event history the server keeps.
    pub event_retention_days: u32,
}

impl Config {
    /// Builds configuration from the process environment.
    ///
    /// # Errors
    ///
    /// Returns an error when a required variable is missing or a value cannot be
    /// parsed. The message names the variable so the operator can fix it.
    pub fn from_env() -> Result<Self> {
        let database_url = env::var("KRIDA_DATABASE_URL").context(
            "KRIDA_DATABASE_URL must be set (for example postgres://krida:krida@127.0.0.1/krida)",
        )?;

        if !database_url.starts_with("postgres://") && !database_url.starts_with("postgresql://") {
            bail!("KRIDA_DATABASE_URL must be a postgres:// URL");
        }

        let bind_raw = env::var("KRIDA_BIND").unwrap_or_else(|_| DEFAULT_BIND.to_owned());
        let bind_addr: SocketAddr = bind_raw
            .parse()
            .with_context(|| format!("KRIDA_BIND is not a socket address: {bind_raw}"))?;

        // Both TLS variables or neither: a half-configured listener is a
        // mistake that should stop the process, not a server that quietly
        // serves plaintext.
        let tls = match (env::var_os("KRIDA_TLS_CERT"), env::var_os("KRIDA_TLS_KEY")) {
            (Some(cert), Some(key)) => Some(TlsPaths {
                cert_path: PathBuf::from(cert),
                key_path: PathBuf::from(key),
            }),
            (None, None) => None,
            _ => bail!("KRIDA_TLS_CERT and KRIDA_TLS_KEY must be set together"),
        };

        // Refuse to publish the fleet's inventory in clear text. Loopback is
        // exempt because a developer's own machine is not a network.
        ensure_listener_is_safe(bind_addr, tls.is_some())?;

        let session_ttl_hours = parse_u64("KRIDA_SESSION_TTL_HOURS", DEFAULT_SESSION_TTL_HOURS)?;
        if session_ttl_hours == 0 || session_ttl_hours > 24 * 30 {
            bail!("KRIDA_SESSION_TTL_HOURS must be between 1 and 720");
        }

        let heartbeat_interval_secs =
            parse_u64("KRIDA_HEARTBEAT_SECS", u64::from(DEFAULT_HEARTBEAT_SECS))?;
        if !(5..=3600).contains(&heartbeat_interval_secs) {
            bail!("KRIDA_HEARTBEAT_SECS must be between 5 and 3600");
        }

        let offline_after_secs = parse_u64("KRIDA_OFFLINE_AFTER_SECS", DEFAULT_OFFLINE_AFTER_SECS)?;
        if offline_after_secs < heartbeat_interval_secs {
            bail!("KRIDA_OFFLINE_AFTER_SECS must not be shorter than the heartbeat interval");
        }

        let cookie_secure = match env::var("KRIDA_COOKIE_SECURE") {
            Ok(raw) => match raw.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" => true,
                "0" | "false" | "no" => false,
                other => bail!("KRIDA_COOKIE_SECURE must be true or false, got {other:?}"),
            },
            Err(_) => true,
        };

        let web_dir = env::var_os("KRIDA_WEB_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_WEB_DIR));

        let health_retention_days =
            parse_u64("KRIDA_HEALTH_RETENTION_DAYS", DEFAULT_HEALTH_RETENTION_DAYS)?;
        let event_retention_days =
            parse_u64("KRIDA_EVENT_RETENTION_DAYS", DEFAULT_EVENT_RETENTION_DAYS)?;
        // Ten years is not a policy, it is a typo. Both are refused at startup
        // so an operator cannot silently configure "keep everything" by
        // writing an extra digit.
        if !(1..=3_650).contains(&health_retention_days) {
            bail!("KRIDA_HEALTH_RETENTION_DAYS must be between 1 and 3650");
        }
        if !(1..=3_650).contains(&event_retention_days) {
            bail!("KRIDA_EVENT_RETENTION_DAYS must be between 1 and 3650");
        }

        Ok(Self {
            database_url,
            bind_addr,
            tls,
            session_ttl: Duration::from_secs(session_ttl_hours * 3600),
            heartbeat_interval_secs: u32::try_from(heartbeat_interval_secs)
                .context("heartbeat interval out of range")?,
            offline_after: Duration::from_secs(offline_after_secs),
            cookie_secure,
            web_dir,
            health_retention_days: u32::try_from(health_retention_days)
                .context("health retention out of range")?,
            event_retention_days: u32::try_from(event_retention_days)
                .context("event retention out of range")?,
        })
    }
}

fn parse_u64(key: &str, default: u64) -> Result<u64> {
    match env::var(key) {
        Ok(raw) => raw
            .trim()
            .parse::<u64>()
            .with_context(|| format!("{key} must be a positive integer, got {raw:?}")),
        Err(_) => Ok(default),
    }
}

/// Refuses a listener that would publish the fleet in clear text.
///
/// Split out from [`Config::from_env`] so the rule can be tested without
/// mutating the process environment, which tests share.
fn ensure_listener_is_safe(bind_addr: SocketAddr, tls: bool) -> Result<()> {
    if !tls && !bind_addr.ip().is_loopback() {
        bail!(
            "refusing to listen on {bind_addr} without TLS: run `krida-server init`, then set \
             KRIDA_TLS_CERT and KRIDA_TLS_KEY, or bind 127.0.0.1"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bind_is_loopback() {
        let addr: SocketAddr = DEFAULT_BIND.parse().expect("valid default");
        assert!(
            addr.ip().is_loopback(),
            "the default bind must not be routable"
        );
    }

    #[test]
    fn offline_grace_covers_three_heartbeats() {
        assert!(DEFAULT_OFFLINE_AFTER_SECS >= u64::from(DEFAULT_HEARTBEAT_SECS) * 3);
    }

    #[test]
    fn a_lan_listener_without_tls_is_refused() {
        let lan: SocketAddr = "192.168.1.10:8443".parse().expect("addr");
        let error = ensure_listener_is_safe(lan, false).expect_err("must refuse");
        assert!(error.to_string().contains("without TLS"), "{error}");
        assert!(ensure_listener_is_safe(lan, true).is_ok());
    }

    #[test]
    fn loopback_may_run_without_tls() {
        let loopback: SocketAddr = "127.0.0.1:8080".parse().expect("addr");
        assert!(ensure_listener_is_safe(loopback, false).is_ok());
    }
}
