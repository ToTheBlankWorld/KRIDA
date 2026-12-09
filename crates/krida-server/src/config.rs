//! Runtime configuration.
//!
//! Configuration comes from the environment, is validated once at startup, and
//! is then immutable. A setting the process cannot honour is a startup failure,
//! never a warning buried in a log line.

use std::env;
use std::net::SocketAddr;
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

/// Validated server configuration.
#[derive(Debug, Clone)]
pub struct Config {
    /// PostgreSQL connection string.
    pub database_url: String,
    /// Address the HTTP listener binds to.
    pub bind_addr: SocketAddr,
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

        Ok(Self {
            database_url,
            bind_addr,
            session_ttl: Duration::from_secs(session_ttl_hours * 3600),
            heartbeat_interval_secs: u32::try_from(heartbeat_interval_secs)
                .context("heartbeat interval out of range")?,
            offline_after: Duration::from_secs(offline_after_secs),
            cookie_secure,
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
}
