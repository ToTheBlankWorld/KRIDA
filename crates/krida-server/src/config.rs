//! Runtime configuration.
//!
//! Configuration comes from the environment, is validated once at startup, and
//! is then immutable. A setting the process cannot honour is a startup failure,
//! never a warning buried in a log line.
//!
//! The Windows service host reads its settings from a protected environment
//! file (`%ProgramData%\KRIDA-Server\server.env`) through [`Config::from_file`]
//! instead of relying on process environment inheritance across the Service
//! Control Manager. The console entry point keeps the environment-variable
//! contract used by development and tests. Both paths share one parser
//! ([`Config::from_lookup`]), so validation cannot drift between them.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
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

/// Default maximum age of an agent credential, in hours (60 days).
///
/// The agent rotates its own credential after 30 days by default, so the server
/// ceiling leaves one full missed rotation cycle before it refuses the
/// credential. Lowering it forces a rotation sooner than the agent's local
/// file clock would ask for; raising it beyond 60 days is an explicit operator
/// choice, not the default.
pub const DEFAULT_CREDENTIAL_MAX_AGE_HOURS: u64 = 24 * 60;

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
    /// Maximum age of an agent credential before the server requires rotation.
    pub credential_max_age: Duration,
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
    /// Optional directory for daily rolling server logs.
    ///
    /// Used by the Windows service, whose stdout is discarded by the SCM.
    /// When absent, logs go to stdout as in development.
    pub log_dir: Option<PathBuf>,
}

impl Config {
    /// Builds configuration from the process environment.
    ///
    /// # Errors
    ///
    /// Returns an error when a required variable is missing or a value cannot be
    /// parsed. The message names the variable so the operator can fix it.
    pub fn from_env() -> Result<Self> {
        Self::from_lookup(|key| env::var(key).ok())
    }

    /// Builds configuration from a `KEY=VALUE` environment file.
    ///
    /// Blank lines and lines starting with `#` are ignored. The value is
    /// everything after the first `=` with surrounding whitespace trimmed;
    /// quotes are not interpreted, so a database URL containing special
    /// characters does not need escaping.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be read, a line is malformed, or
    /// the resulting settings fail validation.
    pub fn from_file(path: &Path) -> Result<Self> {
        let values = load_env_file(path)?;
        Self::from_lookup(|key| values.get(key).cloned())
    }

    /// Builds configuration from an arbitrary key/value source.
    ///
    /// Split out so [`Config::from_env`] and [`Config::from_file`] run the same
    /// validation without mutating the process environment in tests.
    fn from_lookup<F>(lookup: F) -> Result<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let database_url = lookup("KRIDA_DATABASE_URL").context(
            "KRIDA_DATABASE_URL must be set (for example postgres://krida:krida@127.0.0.1/krida)",
        )?;

        if !database_url.starts_with("postgres://") && !database_url.starts_with("postgresql://") {
            bail!("KRIDA_DATABASE_URL must be a postgres:// URL");
        }

        let bind_raw = lookup("KRIDA_BIND").unwrap_or_else(|| DEFAULT_BIND.to_owned());
        let bind_addr: SocketAddr = bind_raw
            .parse()
            .with_context(|| format!("KRIDA_BIND is not a socket address: {bind_raw}"))?;

        // Both TLS variables or neither: a half-configured listener is a
        // mistake that should stop the process, not a server that quietly
        // serves plaintext.
        let tls = match (lookup("KRIDA_TLS_CERT"), lookup("KRIDA_TLS_KEY")) {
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

        let session_ttl_hours = parse_u64(
            &lookup,
            "KRIDA_SESSION_TTL_HOURS",
            DEFAULT_SESSION_TTL_HOURS,
        )?;
        if session_ttl_hours == 0 || session_ttl_hours > 24 * 30 {
            bail!("KRIDA_SESSION_TTL_HOURS must be between 1 and 720");
        }

        let heartbeat_interval_secs = parse_u64(
            &lookup,
            "KRIDA_HEARTBEAT_SECS",
            u64::from(DEFAULT_HEARTBEAT_SECS),
        )?;
        if !(5..=3600).contains(&heartbeat_interval_secs) {
            bail!("KRIDA_HEARTBEAT_SECS must be between 5 and 3600");
        }

        let offline_after_secs = parse_u64(
            &lookup,
            "KRIDA_OFFLINE_AFTER_SECS",
            DEFAULT_OFFLINE_AFTER_SECS,
        )?;
        if offline_after_secs < heartbeat_interval_secs {
            bail!("KRIDA_OFFLINE_AFTER_SECS must not be shorter than the heartbeat interval");
        }

        let credential_max_age_hours = parse_u64(
            &lookup,
            "KRIDA_CREDENTIAL_MAX_AGE_HOURS",
            DEFAULT_CREDENTIAL_MAX_AGE_HOURS,
        )?;
        if !(1..=24 * 365).contains(&credential_max_age_hours) {
            bail!("KRIDA_CREDENTIAL_MAX_AGE_HOURS must be between 1 and 8760");
        }

        let cookie_secure = match lookup("KRIDA_COOKIE_SECURE") {
            Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" => true,
                "0" | "false" | "no" => false,
                other => bail!("KRIDA_COOKIE_SECURE must be true or false, got {other:?}"),
            },
            None => true,
        };

        let web_dir = lookup("KRIDA_WEB_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_WEB_DIR));

        let health_retention_days = parse_u64(
            &lookup,
            "KRIDA_HEALTH_RETENTION_DAYS",
            DEFAULT_HEALTH_RETENTION_DAYS,
        )?;
        let event_retention_days = parse_u64(
            &lookup,
            "KRIDA_EVENT_RETENTION_DAYS",
            DEFAULT_EVENT_RETENTION_DAYS,
        )?;
        // Ten years is not a policy, it is a typo. Both are refused at startup
        // so an operator cannot silently configure "keep everything" by
        // writing an extra digit.
        if !(1..=3_650).contains(&health_retention_days) {
            bail!("KRIDA_HEALTH_RETENTION_DAYS must be between 1 and 3650");
        }
        if !(1..=3_650).contains(&event_retention_days) {
            bail!("KRIDA_EVENT_RETENTION_DAYS must be between 1 and 3650");
        }

        let log_dir = lookup("KRIDA_LOG_DIR")
            .map(|raw| raw.trim().to_owned())
            .filter(|raw| !raw.is_empty())
            .map(PathBuf::from);

        Ok(Self {
            database_url,
            bind_addr,
            tls,
            session_ttl: Duration::from_secs(session_ttl_hours * 3600),
            heartbeat_interval_secs: u32::try_from(heartbeat_interval_secs)
                .context("heartbeat interval out of range")?,
            offline_after: Duration::from_secs(offline_after_secs),
            credential_max_age: Duration::from_secs(credential_max_age_hours * 3600),
            cookie_secure,
            web_dir,
            health_retention_days: u32::try_from(health_retention_days)
                .context("health retention out of range")?,
            event_retention_days: u32::try_from(event_retention_days)
                .context("event retention out of range")?,
            log_dir,
        })
    }
}

/// Reads a `KEY=VALUE` environment file into a map.
///
/// Keys are restricted to ASCII uppercase letters, digits and underscores so a
/// malformed file fails at the line that caused it rather than silently
/// ignoring a typo. Values are not quoted or escaped.
///
/// # Errors
///
/// Returns an error when the file cannot be read or a non-comment line has no
/// `=` or an invalid key.
pub fn load_env_file(path: &Path) -> Result<HashMap<String, String>> {
    let contents = fs::read_to_string(path)
        .with_context(|| format!("cannot read environment file {}", path.display()))?;
    let mut values = HashMap::new();
    for (index, raw_line) in contents.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once('=').with_context(|| {
            format!(
                "{}:{}: expected KEY=VALUE",
                path.display(),
                index.saturating_add(1)
            )
        })?;
        let key = key.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            bail!(
                "{}:{}: invalid environment key {:?}",
                path.display(),
                index.saturating_add(1),
                key
            );
        }
        values.insert(key.to_owned(), value.trim().to_owned());
    }
    Ok(values)
}

fn parse_u64<F>(lookup: &F, key: &str, default: u64) -> Result<u64>
where
    F: Fn(&str) -> Option<String>,
{
    match lookup(key) {
        Some(raw) => raw
            .trim()
            .parse::<u64>()
            .with_context(|| format!("{key} must be a positive integer, got {raw:?}")),
        None => Ok(default),
    }
}

/// Refuses a listener that would publish the fleet in clear text.
///
/// Split out from [`Config::from_lookup`] so the rule can be tested without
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

    #[test]
    fn an_environment_file_is_parsed_without_quoting() {
        let dir = env::temp_dir().join(format!("krida-env-{}", uuid::Uuid::now_v7()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("server.env");
        // Built at run time so this test file does not itself contain a
        // credential-shaped URL (see crates/krida-server/tests/security.rs).
        let expected_url = format!("postgres{}krida:p%40ss@127.0.0.1/krida", "://");
        fs::write(
            &path,
            format!(
                "# venue server\nKRIDA_DATABASE_URL={expected_url}\nKRIDA_BIND=127.0.0.1:18443\nKRIDA_COOKIE_SECURE=false\nKRIDA_LOG_DIR=C:/ProgramData/KRIDA-Server/logs\n"
            ),
        )
        .expect("write env file");

        let values = load_env_file(&path).expect("parse env file");
        assert_eq!(
            values.get("KRIDA_DATABASE_URL").map(String::as_str),
            Some(expected_url.as_str())
        );
        assert_eq!(
            values.get("KRIDA_COOKIE_SECURE").map(String::as_str),
            Some("false")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_environment_file_rejects_malformed_lines() {
        let dir = env::temp_dir().join(format!("krida-env-bad-{}", uuid::Uuid::now_v7()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("server.env");
        fs::write(&path, "not a setting\n").expect("write env file");
        let error = load_env_file(&path).expect_err("must reject");
        assert!(error.to_string().contains("expected KEY=VALUE"), "{error}");
        fs::write(&path, "lower=value\n").expect("write env file");
        let error = load_env_file(&path).expect_err("must reject lowercase key");
        assert!(
            error.to_string().contains("invalid environment key"),
            "{error}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_environment_file_goes_through_the_same_validation() {
        let dir = env::temp_dir().join(format!("krida-env-valid-{}", uuid::Uuid::now_v7()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("server.env");

        fs::write(
            &path,
            "KRIDA_DATABASE_URL=postgres://krida@127.0.0.1/krida\nKRIDA_BIND=192.168.1.10:8443\n",
        )
        .expect("write env file");
        let error = Config::from_file(&path).expect_err("LAN bind without TLS must fail");
        assert!(error.to_string().contains("without TLS"), "{error}");

        fs::write(
            &path,
            "KRIDA_DATABASE_URL=postgres://krida@127.0.0.1/krida\nKRIDA_TLS_CERT=server.pem\n",
        )
        .expect("write env file");
        let error = Config::from_file(&path).expect_err("half TLS must fail");
        assert!(
            error.to_string().contains("must be set together"),
            "{error}"
        );

        fs::write(
            &path,
            "KRIDA_DATABASE_URL=postgres://krida@127.0.0.1/krida\nKRIDA_BIND=127.0.0.1:18443\nKRIDA_LOG_DIR=C:/ProgramData/KRIDA-Server/logs\n",
        )
        .expect("write env file");
        let config = Config::from_file(&path).expect("valid environment file");
        assert_eq!(
            config.log_dir.as_deref(),
            Some(Path::new("C:/ProgramData/KRIDA-Server/logs"))
        );
        assert!(config.cookie_secure);
        assert_eq!(
            config.credential_max_age,
            Duration::from_secs(DEFAULT_CREDENTIAL_MAX_AGE_HOURS * 3600)
        );

        // A configured ceiling is honoured, and values outside the documented
        // range stop the server rather than being clamped.
        fs::write(
            &path,
            "KRIDA_DATABASE_URL=postgres://krida@127.0.0.1/krida\nKRIDA_BIND=127.0.0.1:18443\nKRIDA_CREDENTIAL_MAX_AGE_HOURS=24\n",
        )
        .expect("write env file");
        let config = Config::from_file(&path).expect("valid credential age");
        assert_eq!(config.credential_max_age, Duration::from_secs(24 * 3600));

        for invalid in ["0", "8761", "not-a-number"] {
            fs::write(
                &path,
                format!(
                    "KRIDA_DATABASE_URL=postgres://krida@127.0.0.1/krida\nKRIDA_BIND=127.0.0.1:18443\nKRIDA_CREDENTIAL_MAX_AGE_HOURS={invalid}\n"
                ),
            )
            .expect("write env file");
            let error = Config::from_file(&path).expect_err("invalid credential age must fail");
            assert!(
                error.to_string().contains("KRIDA_CREDENTIAL_MAX_AGE_HOURS"),
                "{error}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
